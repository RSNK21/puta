//! Assembles record arrays into a [`PmDocument`].

use crate::bytes::{ByteOrder, Rd, TwipRect};
use crate::header::{Header, PmVersion};
use crate::model::*;
use crate::records::document::{self, RawColumns, RawPage, RawSettings};
use crate::records::shape::{self, kind, RawShape, RawXform};
use crate::records::{resources, rt, schema_for, text as trec, Schema};
use crate::table::{all_elements, bytes_of, elements, RecordTable};
use crate::text::{char_slice, decode, decode_name};
use std::collections::HashMap;

struct Ctx<'a> {
    p: &'a [u8],
    bo: ByteOrder,
    enc: TextEncoding,
    s: Schema,
    t: &'a RecordTable,
    xforms: HashMap<u32, RawXform>,
    warnings: Vec<String>,
}

impl<'a> Ctx<'a> {
    fn rd(&self, b: &'a [u8]) -> Rd<'a> {
        Rd::new(b, self.bo)
    }
    fn elems(&self, seq: u32, ty: u8, size: usize) -> Vec<&'a [u8]> {
        elements(self.p, self.t, seq, ty, size, false)
    }
    fn all(&self, ty: u8, size: usize) -> Vec<&'a [u8]> {
        all_elements(self.p, self.t, ty, size)
    }
    fn name(&self, raw: &[u8]) -> String {
        decode_name(raw, self.enc)
    }
}

pub fn encoding_for(bo: ByteOrder) -> TextEncoding {
    match bo {
        ByteOrder::Little => TextEncoding::Windows1252,
        ByteOrder::Big => TextEncoding::MacRoman,
    }
}

pub fn assemble(
    p: &[u8],
    h: &Header,
    version: PmVersion,
    container: Container,
    t: &RecordTable,
) -> PmDocument {
    let s = schema_for(version);
    let mut c = Ctx {
        p,
        bo: h.byte_order,
        enc: encoding_for(h.byte_order),
        s,
        t,
        xforms: HashMap::new(),
        warnings: h.notes.clone(),
    };
    c.warnings.extend(t.warnings.iter().cloned());
    if h.byte_order == ByteOrder::Big {
        c.warnings.push(
            "Mac (big-endian) layout follows libpagemaker/oletoy and is untested on a real file"
                .into(),
        );
    }
    if version != PmVersion::Pm65 {
        c.warnings.push(format!(
            "{}: record layouts are not verified against a sample; shapes {:?}, pages {:?}",
            version.label(),
            c.s.shape_detail,
            c.s.page_detail
        ));
    }

    let fonts: Vec<Font> = c
        .all(rt::FONTS, c.s.font)
        .into_iter()
        .map(|b| {
            let raw = resources::font_name(c.rd(b));
            Font {
                name: c.name(&raw),
                raw_name: raw,
            }
        })
        .collect();
    let colours: Vec<Colour> = c
        .all(rt::COLOURS, c.s.colour)
        .into_iter()
        .map(|b| {
            let rc = resources::colour(c.rd(b), &c.s);
            Colour {
                name: c.name(&rc.name),
                model: rc.model,
                rgb: rc.rgb,
                cmyk: rc.cmyk,
                process: rc.process,
                overprint: rc.overprint,
                raw: b.to_vec(),
            }
        })
        .collect();
    let styles: Vec<Style> = c
        .all(rt::STYLES, c.s.style)
        .into_iter()
        .map(|b| {
            let (id, name) = trec::style(c.rd(b), &c.s);
            Style {
                id,
                name: c.name(&name),
                raw: b.to_vec(),
            }
        })
        .collect();
    let layers: Vec<Layer> = c
        .all(rt::LAYERS, c.s.layer)
        .into_iter()
        .map(|b| {
            let (id, name) = document::layer(c.rd(b));
            Layer {
                id,
                name: c.name(&name),
            }
        })
        .collect();
    let links: Vec<Link> = c
        .all(rt::LINK, c.s.link)
        .into_iter()
        .map(|b| {
            let (id, raw) = resources::link(c.rd(b));
            Link {
                id,
                path: c.name(&raw),
                raw_path: raw,
            }
        })
        .collect();
    for b in c.all(rt::XFORM, c.s.xform) {
        let x = shape::xform(c.rd(b));
        c.xforms.insert(x.id, x);
    }

    let settings = t
        .seqs_of_type(rt::SETTINGS)
        .first()
        .and_then(|&seq| {
            elements(p, t, seq, rt::SETTINGS, c.s.settings, true)
                .first()
                .copied()
        })
        .map(|b| document::settings(c.rd(b), &c.s))
        .filter(|st| st.left_box.width() > 0 && st.left_box.height() > 0);
    if settings.is_none() {
        c.warnings
            .push("no usable document settings; page geometry is relative to (0,0)".into());
    }
    let page_setup = settings.as_ref().map(page_setup);

    let stories = build_stories(&mut c, &fonts, &styles);

    let mut images = Vec::new();
    let mut pages = Vec::new();
    let page_elems = t
        .seqs_of_type(rt::PAGE)
        .first()
        .map(|&seq| c.elems(seq, rt::PAGE, c.s.page))
        .unwrap_or_default();
    let start_page = settings.as_ref().map_or(1, |st| st.start_page.max(1));
    for (index, b) in page_elems.into_iter().enumerate() {
        let body = document::page_body(c.rd(b), &c.s);
        let number = u32::from(start_page) + index as u32;
        let side = if body.columns.is_some() {
            if body.side == 1 {
                PageSide::Left
            } else {
                PageSide::Right
            }
        } else if number.is_multiple_of(2) {
            PageSide::Left
        } else {
            PageSide::Right
        };
        let (shapes, groups, box_) = place_shapes(
            &mut c,
            &body,
            side,
            settings.as_ref(),
            &stories,
            &links,
            &mut images,
        );
        pages.push(Page {
            index,
            number,
            side,
            columns: body
                .columns
                .as_ref()
                .map(|cols| columns(&cols[side_ix(side)], box_)),
            margins: body.margins.map(|m| margins(m[side_ix(side)], box_)),
            shapes,
            groups,
        });
    }

    let mut masters = Vec::new();
    for b in c.all(rt::MASTERS, c.s.master) {
        let m = document::master(c.rd(b), &c.s);
        let side = if m.body.side == 1 {
            PageSide::Left
        } else {
            PageSide::Right
        };
        let (shapes, _, box_) = place_shapes(
            &mut c,
            &m.body,
            side,
            settings.as_ref(),
            &stories,
            &links,
            &mut images,
        );
        masters.push(MasterPage {
            id: m.id,
            name: c.name(&m.name),
            columns: m
                .body
                .columns
                .as_ref()
                .map(|cols| columns(&cols[side_ix(side)], box_)),
            margins: m.body.margins.map(|mm| margins(mm[side_ix(side)], box_)),
            shapes,
        });
    }

    let mut stories = stories;
    let all_shapes = pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .chain(masters.iter().flat_map(|m| m.shapes.iter()));
    for sh in all_shapes {
        if let ShapeKind::TextFrame { story: Some(i), .. } = sh.kind {
            if let Some(st) = stories.get_mut(i) {
                st.shape_ids.push(sh.id);
            }
        }
    }

    PmDocument {
        version,
        byte_order: h.byte_order,
        container,
        page_setup,
        pages,
        masters,
        layers,
        stories,
        images,
        fonts,
        colours,
        styles,
        links,
        text_only: false,
        warnings: c.warnings,
    }
}

fn side_ix(s: PageSide) -> usize {
    match s {
        PageSide::Left => 0,
        PageSide::Right => 1,
    }
}

fn page_setup(st: &RawSettings) -> PageSetup {
    let arr = |r: TwipRect| [r.left, r.top, r.right, r.bottom];
    PageSetup {
        width: twips(st.left_box.width()),
        height: twips(st.left_box.height()),
        page_count: st.page_count,
        start_page: st.start_page,
        current_page: st.current_page,
        numbering: match st.numbering {
            0 => PageNumbering::Arabic,
            1 => PageNumbering::UpperRoman,
            2 => PageNumbering::LowerRoman,
            3 => PageNumbering::UpperAlpha,
            4 => PageNumbering::LowerAlpha,
            o => PageNumbering::Other(o),
        },
        unit: match st.unit {
            0 => MeasurementUnit::Picas,
            1 => MeasurementUnit::Inches,
            2 => MeasurementUnit::DecimalInches,
            3 => MeasurementUnit::Millimetres,
            4 => MeasurementUnit::Ciceros,
            o => MeasurementUnit::Other(o),
        },
        output_resolution_dpi: st.resolution,
        left_page_margins: st.left_margin_box.map(|m| margins(m, st.left_box)),
        right_page_margins: st.right_margin_box.map(|m| margins(m, st.right_box)),
        options: st.options,
        left_page_box_twips: arr(st.left_box),
        right_page_box_twips: arr(st.right_box),
    }
}

fn margins(m: TwipRect, page: TwipRect) -> Margins {
    Margins {
        left: twips(m.left - page.left),
        top: twips(m.top - page.top),
        right: twips(page.right - m.right),
        bottom: twips(page.bottom - m.bottom),
    }
}

fn columns(c: &RawColumns, page: TwipRect) -> Columns {
    Columns {
        count: c.count,
        gutter: twips(c.gutter),
        edges: c
            .edges
            .iter()
            .map(|&(a, b)| (twips(a - page.left), twips(b - page.left)))
            .collect(),
    }
}

fn build_stories(c: &mut Ctx, fonts: &[Font], styles: &[Style]) -> Vec<Story> {
    let mut stories = Vec::new();
    let mut used_text = Vec::new();
    for b in c.all(rt::TEXT_BLOCK, c.s.text_block) {
        let tb = trec::text_block(c.rd(b));
        let raw = bytes_of(c.p, c.t, u32::from(tb.text_seq), &[rt::TEXT]);
        used_text.push(u32::from(tb.text_seq));
        let text = decode(&raw, c.enc);
        let n = raw.len();

        let mut char_runs = Vec::new();
        let mut pos = 0usize;
        for e in c.elems(u32::from(tb.chars_seq), rt::CHAR_RUNS, c.s.char_run) {
            let mut run = trec::char_run(c.rd(e), &c.s, pos);
            run.len = run.len.min(n.saturating_sub(pos));
            run.raw = raw[pos..pos + run.len].to_vec();
            run.text = char_slice(&text, pos, run.len);
            match fonts.get(usize::from(run.font_index)) {
                Some(f) => run.font_name = f.name.clone(),
                None if !fonts.is_empty() => c.warnings.push(format!(
                    "story {}: font index {} out of range",
                    tb.id, run.font_index
                )),
                None => {}
            }
            pos += run.len;
            char_runs.push(run);
        }
        let mut para_runs = Vec::new();
        let mut pos = 0usize;
        for e in c.elems(u32::from(tb.paras_seq), rt::PARA_RUNS, c.s.para_run) {
            let mut run = trec::para_run(c.rd(e), &c.s, pos);
            run.len = run.len.min(n.saturating_sub(pos));
            run.style_name = run
                .style_id
                .and_then(|id| styles.iter().find(|s| s.id == id))
                .map(|s| s.name.clone());
            pos += run.len;
            para_runs.push(run);
        }
        let frames = c
            .elems(u32::from(tb.frames_seq), rt::FRAMES, c.s.frame)
            .into_iter()
            .map(|e| trec::frame(c.rd(e), &c.s))
            .collect();
        let lines = c
            .elems(u32::from(tb.lines_seq), rt::LINES, c.s.line)
            .into_iter()
            .map(|e| trec::line(c.rd(e), &c.s))
            .collect();
        let tab_records = c
            .elems(u32::from(tb.tabs_seq), rt::TABS, c.s.tab)
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();
        stories.push(Story {
            id: tb.id,
            text,
            raw,
            encoding: c.enc,
            char_runs,
            para_runs,
            frames,
            lines,
            shape_ids: Vec::new(),
            tab_records,
        });
    }
    // Text arrays no text block points at (e.g. unknown PM4 block layout).
    for seq in c.t.seqs_of_type(rt::TEXT) {
        if used_text.contains(&seq) {
            continue;
        }
        let raw = bytes_of(c.p, c.t, seq, &[rt::TEXT]);
        c.warnings.push(format!(
            "story text in sequence {seq} has no text block; recovered without formatting"
        ));
        stories.push(Story {
            id: 0,
            text: decode(&raw, c.enc),
            raw,
            encoding: c.enc,
            char_runs: Vec::new(),
            para_runs: Vec::new(),
            frames: Vec::new(),
            lines: Vec::new(),
            shape_ids: Vec::new(),
            tab_records: Vec::new(),
        });
    }
    stories
}

struct Origin {
    x: i32,
    y: i32,
}

impl Origin {
    fn pt(&self, (x, y): (i32, i32)) -> Point {
        Point {
            x: twips(x - self.x),
            y: twips(y - self.y),
        }
    }
    fn rect(&self, r: TwipRect) -> Rect {
        Rect {
            left: twips(r.left - self.x),
            top: twips(r.top - self.y),
            right: twips(r.right - self.x),
            bottom: twips(r.bottom - self.y),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_shapes(
    c: &mut Ctx,
    body: &RawPage,
    side: PageSide,
    settings: Option<&RawSettings>,
    stories: &[Story],
    links: &[Link],
    images: &mut Vec<Image>,
) -> (Vec<Shape>, Vec<Vec<usize>>, TwipRect) {
    let page_box = settings
        .map(|st| match side {
            PageSide::Left => st.left_box,
            PageSide::Right => st.right_box,
        })
        .unwrap_or_default();
    let o = Origin {
        x: page_box.left,
        y: page_box.top,
    };
    let mut shapes = Vec::new();
    let mut groups = Vec::new();
    let mut open: Vec<Vec<usize>> = Vec::new();
    for e in c.elems(u32::from(body.shapes_seq), rt::SHAPES, c.s.shape) {
        let raw = shape::shape(c.rd(e), &c.s);
        let sh = convert_shape(c, raw, &o, stories, links, images);
        let idx = shapes.len();
        match sh.kind {
            ShapeKind::GroupStart => open.push(Vec::new()),
            ShapeKind::GroupEnd => {
                if let Some(g) = open.pop() {
                    groups.push(g);
                }
            }
            _ => {
                if let Some(g) = open.last_mut() {
                    g.push(idx);
                }
            }
        }
        shapes.push(sh);
    }
    groups.extend(open);
    (shapes, groups, page_box)
}

fn transform(x: &RawXform, o: &Origin) -> Transform {
    let rotation = f64::from(x.rotation) / 1000.0;
    let (s, cs) = rotation.to_radians().sin_cos();
    // Pivot = centre + R·(frame top-left relative to centre).
    let (fx, fy) = (f64::from(x.frame.left), f64::from(x.frame.top));
    let rx = fx * cs + fy * s;
    let ry = -fx * s + fy * cs;
    let pivot = o.pt(x.pivot);
    Transform {
        rotation,
        skew: f64::from(x.skew) / 1000.0,
        centre: Point {
            x: pivot.x - rx / 20.0,
            y: pivot.y - ry / 20.0,
        },
        width: twips(x.frame.width()),
        height: twips(x.frame.height()),
        pivot,
    }
}

fn convert_shape(
    c: &mut Ctx,
    r: RawShape,
    o: &Origin,
    stories: &[Story],
    links: &[Link],
    images: &mut Vec<Image>,
) -> Shape {
    let bounds = o.rect(r.bbox);
    let transform = r
        .xform_id
        .and_then(|id| c.xforms.get(&id))
        .map(|x| transform(x, o));
    let kind = match r.kind {
        kind::TEXT_FRAME => match r.text {
            Some((story_id, frame_id)) => {
                let story = stories.iter().position(|s| s.id == story_id);
                let chars = story.and_then(|si| {
                    let mut start = 0usize;
                    for f in &stories[si].frames {
                        let end = start.saturating_add(f.chars as usize);
                        if f.frame_id == frame_id {
                            return Some(start..end.min(stories[si].raw.len()));
                        }
                        start = end;
                    }
                    None
                });
                ShapeKind::TextFrame {
                    story,
                    story_id,
                    frame_id: Some(frame_id),
                    chars,
                }
            }
            None => ShapeKind::TextFrame {
                story: None,
                story_id: 0,
                frame_id: None,
                chars: None,
            },
        },
        kind::LINE => {
            let b = r.bbox;
            let (start, end) = if r.line_mirrored {
                ((b.left, b.bottom), (b.right, b.top))
            } else {
                ((b.left, b.top), (b.right, b.bottom))
            };
            ShapeKind::Line {
                start: o.pt(start),
                end: o.pt(end),
            }
        }
        kind::RECTANGLE => ShapeKind::Rectangle {
            corner_preset: r.corner_preset,
        },
        kind::ELLIPSE => ShapeKind::Ellipse,
        kind::POLYGON => {
            let (seq, closed) = r.polygon.unwrap_or((0, true));
            let points = if r.polygon.is_some() {
                c.elems(u32::from(seq), rt::POINTS, c.s.points)
                    .into_iter()
                    .map(|e| o.pt(shape::point(c.rd(e))))
                    .collect()
            } else {
                Vec::new()
            };
            ShapeKind::Polygon { points, closed }
        }
        kind::BITMAP | kind::METAFILE => {
            let metafile = r.kind == kind::METAFILE;
            let image = r.picture.as_ref().map(|pic| {
                let seq = u32::from(pic.data_seq);
                // The data is often split over this sequence and the next.
                let mut data = bytes_of(c.p, c.t, seq, &[rt::TIFF, rt::METAFILE]);
                data.extend(bytes_of(c.p, c.t, seq + 1, &[rt::TIFF, rt::METAFILE]));
                let link = links.iter().find(|l| l.id != 0 && l.id == pic.link_id);
                images.push(Image {
                    shape_id: r.id,
                    format: sniff(&data, metafile),
                    data,
                    crop: (pic.crop != [0; 4]).then_some(pic.crop),
                    original_size: (pic.size != (0, 0)).then_some(pic.size),
                    link_id: (pic.link_id != 0 && pic.link_id != u32::MAX).then_some(pic.link_id),
                    link_path: link.map(|l| l.path.clone()),
                });
                images.len() - 1
            });
            ShapeKind::Image { image, metafile }
        }
        kind::GROUP if r.group_start => ShapeKind::GroupStart,
        kind::GROUP => ShapeKind::GroupEnd,
        k => ShapeKind::Unknown(k),
    };
    Shape {
        id: r.id,
        kind,
        bounds,
        transform,
        stroke: r.stroke,
        fill: r.fill,
        locked: r.flags & 0x20 != 0,
        non_printing: r.flags & 0x04 != 0,
        raw: r.raw,
    }
}

fn sniff(d: &[u8], metafile: bool) -> ImageFormat {
    if d.starts_with(b"II*\0") || d.starts_with(b"MM\0*") {
        ImageFormat::Tiff
    } else if d.starts_with(&[0xFF, 0xD8]) {
        ImageFormat::Jpeg
    } else if d.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) || d.starts_with(&[1, 0, 9, 0]) {
        ImageFormat::Wmf
    } else if metafile && !d.is_empty() {
        ImageFormat::Pict
    } else {
        ImageFormat::Unknown
    }
}
