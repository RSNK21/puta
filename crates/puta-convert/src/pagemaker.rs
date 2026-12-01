//! PageMaker [`PmDocument`] -> [`Publication`].

use std::collections::HashMap;
use std::path::Path;

use puta_core::document::{
    Alignment, CharAttrs, Color, ColorId, ColorKind, ColorValue, Columns, CornerStyle,
    EllipseShape, Fill, FillPattern, ImageAsset, ImageRef, Insets, Item, ItemId, ItemKind, Layer,
    LayerId, Leading, LineShape, Margins, MasterPage, MasterSide, Orientation, PageSetup,
    ParaAttrs, ParaRule, ParaStyle, Point, PolygonShape, Position, Rect, RectShape, Run, Spacing,
    StoryId, Stroke, StrokeStyle, StyleId, TextBlock, Tracking, Transform, PAGE_NUMBER,
};
use puta_core::document::{Case, Hyphenation};
use puta_core::{page_sizes, Publication};
use puta_pagemaker as pm;

use crate::error::Result;

/// Reads a PageMaker file and maps it to a publication.
pub fn read_pagemaker(path: impl AsRef<Path>) -> Result<Publication> {
    let path = path.as_ref();
    let doc = pm::read(path)?;
    let mut p = pm_to_publication(&doc)?;
    p.metadata.source_file = path.file_name().map(|n| n.to_string_lossy().into_owned());
    if p.title.is_empty() {
        p.title = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    Ok(p)
}

/// Maps a parsed PageMaker document to a publication. Text keeps the
/// one-byte-per-character decoding of the reader; legacy-font runs are
/// converted to Unicode separately by [`crate::smart_open`].
pub fn pm_to_publication(doc: &pm::PmDocument) -> Result<Publication> {
    let mut p = Publication::new(page_setup(doc));
    p.metadata.source_format = Some("PageMaker".into());
    p.metadata.source_version = Some(format!("{:?}", doc.version));
    p.metadata.import_warnings = doc.warnings.clone();

    map_layers(doc, &mut p);
    let colours = map_colours(doc, &mut p);
    let styles: HashMap<u32, StyleId> = doc
        .styles
        .iter()
        .map(|s| {
            let id = p.add_para_style(ParaStyle {
                id: StyleId(0),
                name: s.name.clone(),
                based_on: None,
                next_style: None,
                para: ParaAttrs::default(),
                char: CharAttrs::default(),
            });
            (s.id, id)
        })
        .collect();

    // Stories first so text blocks can reference them.
    let mut story_ids = Vec::with_capacity(doc.stories.len());
    let mut char_offsets = Vec::with_capacity(doc.stories.len());
    for s in &doc.stories {
        let (sid, offs) = map_story(s, &colours, &styles, &mut p);
        story_ids.push(sid);
        char_offsets.push(offs);
    }

    let mut cx = ShapeCx {
        doc,
        colours: &colours,
        story_ids: &story_ids,
        char_offsets: &char_offsets,
        images: HashMap::new(),
        threads: HashMap::new(),
    };

    // Master pages.
    let double = p.setup.double_sided;
    for (i, m) in doc.masters.iter().enumerate() {
        let items = cx.items(&mut p, &m.shapes, &[]);
        let name = if m.name.is_empty() {
            format!("Master {}", i + 1)
        } else {
            m.name.clone()
        };
        if let Some(existing) = p.masters.iter_mut().find(|x| x.name == name) {
            // PageMaker stores a left/right pair as two records with one name.
            match (&mut existing.left, double) {
                (Some(l), true) if l.items.is_empty() && !existing.right.items.is_empty() => {
                    l.items = std::mem::take(&mut existing.right.items);
                    existing.right.items = items;
                }
                _ => existing.right.items.extend(items),
            }
        } else {
            let id = p.alloc_id();
            p.masters.push(MasterPage {
                id,
                name,
                based_on: None,
                left: double.then(MasterSide::default),
                right: MasterSide {
                    items,
                    guides: Vec::new(),
                },
            });
        }
    }

    // Pages.
    let mut pages: Vec<&pm::Page> = doc.pages.iter().collect();
    pages.sort_by_key(|pg| pg.index);
    for pg in pages {
        let pid = p.add_page();
        let items = cx.items(&mut p, &pg.shapes, &pg.groups);
        if let Some(page) = p.page_mut(pid) {
            page.items = items;
        }
    }

    // Threading: text blocks of each story in reading order.
    let mut threads: Vec<(StoryId, Vec<(usize, ItemId)>)> = cx.threads.into_iter().collect();
    threads.sort_by_key(|(s, _)| *s);
    for (story, mut blocks) in threads {
        blocks.sort_by_key(|(start, _)| *start);
        let ids: Vec<ItemId> = blocks.iter().map(|(_, id)| *id).collect();
        if ids.len() > 1 {
            if let Err(e) = p.thread_blocks(&ids) {
                p.metadata
                    .import_warnings
                    .push(format!("story {story}: could not thread text blocks: {e}"));
            }
        }
    }

    p.validate()?;
    Ok(p)
}

fn page_setup(doc: &pm::PmDocument) -> PageSetup {
    let Some(ps) = &doc.page_setup else {
        return PageSetup::default();
    };
    let (w, h) = (ps.width, ps.height);
    let orientation = if w > h {
        Orientation::Wide
    } else {
        Orientation::Tall
    };
    let double_sided = doc.pages.iter().any(|p| p.side == pm::PageSide::Left)
        || ps.left_page_margins.is_some_and(|l| {
            ps.right_page_margins
                .is_some_and(|r| (l.left - r.left).abs() > 0.01 && (l.left - r.right).abs() < 0.01)
        });
    let margins = ps
        .right_page_margins
        .or(ps.left_page_margins)
        .map(|m| Margins {
            inside: m.left,
            outside: m.right,
            top: m.top,
            bottom: m.bottom,
        })
        .unwrap_or_default();
    let columns = doc
        .pages
        .first()
        .and_then(|p| p.columns.as_ref())
        .map(|c| Columns {
            count: u32::from(c.count.max(1)),
            gutter: c.gutter,
        })
        .unwrap_or_default();
    PageSetup {
        width_pt: w,
        height_pt: h,
        orientation,
        double_sided,
        facing_pages: double_sided,
        start_page_number: u32::from(ps.start_page.max(1)),
        margins,
        columns,
        page_size_id: page_sizes::best_match(w, h, 1.0).map(|s| s.id.clone()),
        target_resolution: u32::from(ps.output_resolution_dpi).max(72),
        ..PageSetup::default()
    }
}

fn map_layers(doc: &pm::PmDocument, p: &mut Publication) {
    for (i, l) in doc.layers.iter().enumerate() {
        if i == 0 {
            if let Some(d) = p.layers.first_mut() {
                d.name = l.name.clone();
            }
            continue;
        }
        let id: LayerId = p.alloc_id();
        p.layers.push(Layer {
            id,
            name: l.name.clone(),
            visible: true,
            locked: false,
            color: [0x30, 0x60, 0xff],
        });
    }
}

fn map_colours(doc: &pm::PmDocument, p: &mut Publication) -> Vec<ColorId> {
    doc.colours
        .iter()
        .map(|c| {
            match c.name.as_str() {
                "None" => return Color::NONE,
                "Registration" => return Color::REGISTRATION,
                "Paper" => return Color::PAPER,
                "Black" => return Color::BLACK,
                _ => {}
            }
            let value = match (c.cmyk, c.model) {
                (Some([cc, m, y, k]), _) => ColorValue::Cmyk { c: cc, m, y, k },
                _ => ColorValue::Rgb {
                    r: f64::from(c.rgb[0]) / 255.0,
                    g: f64::from(c.rgb[1]) / 255.0,
                    b: f64::from(c.rgb[2]) / 255.0,
                },
            };
            p.add_color(Color {
                id: ColorId(0),
                name: c.name.clone(),
                kind: if c.process {
                    ColorKind::Process
                } else {
                    ColorKind::Spot
                },
                value,
                overprint: c.overprint,
                library: None,
            })
        })
        .collect()
}

fn colour(colours: &[ColorId], i: usize) -> ColorId {
    colours.get(i).copied().unwrap_or(Color::BLACK)
}

/// Maps a story; returns its id and the byte offset of every character index
/// (length `chars + 1`).
fn map_story(
    s: &pm::Story,
    colours: &[ColorId],
    styles: &HashMap<u32, StyleId>,
    p: &mut Publication,
) -> (StoryId, Vec<usize>) {
    let mut text = String::with_capacity(s.text.len());
    let mut offs = Vec::with_capacity(s.text.len() + 1);
    for c in s.text.chars() {
        offs.push(text.len());
        text.push(match c {
            pm::text::PAGE_NUMBER_CHAR => PAGE_NUMBER,
            '\r' => '\n',
            c => c,
        });
    }
    offs.push(text.len());
    let at = |i: usize| offs[i.min(offs.len() - 1)];

    let mut char_runs = Vec::new();
    let mut last_end = 0;
    for r in &s.char_runs {
        let (start, end) = (at(r.start).max(last_end), at(r.start + r.len));
        if end <= start {
            continue;
        }
        last_end = end;
        let font = (!r.font_name.is_empty()).then(|| {
            let id = p.intern_font(&r.font_name, "Regular");
            if let Some(f) = p.fonts.iter_mut().find(|f| f.id == id) {
                if f.legacy_encoding.is_none() {
                    f.legacy_encoding =
                        puta_legacy_fonts::detect_encoding(&r.font_name).map(|e| e.id.to_string());
                }
            }
            id
        });
        let st = &r.style;
        let attrs = CharAttrs {
            font: font.map(Some),
            size: (r.size > 0.0).then_some(r.size),
            leading: Some(r.leading.map_or(Leading::Auto, Leading::Fixed)),
            bold: Some(st.bold),
            italic: Some(st.italic),
            underline: Some(st.underline),
            strikethrough: Some(st.strikethrough),
            outline: Some(st.outline),
            shadow: Some(st.shadow),
            case: Some(if st.all_caps {
                Case::AllCaps
            } else if st.small_caps {
                Case::SmallCaps
            } else {
                Case::Normal
            }),
            position: Some(if st.superscript {
                Position::Superscript
            } else if st.subscript {
                Position::Subscript
            } else {
                Position::Normal
            }),
            color: Some(colour(colours, usize::from(r.colour))),
            tint: r.tint.map(f64::from),
            horizontal_scale: r.horizontal_scale,
            tracking: r.tracking.map(|t| match t {
                i8::MIN..=-2 => Tracking::VeryTight,
                -1 => Tracking::Tight,
                0 => Tracking::Normal,
                1 => Tracking::Loose,
                _ => Tracking::VeryLoose,
            }),
            kerning: r.kerning.map(f64::from),
            baseline_shift: r.baseline_shift,
            no_break: r.no_break.then_some(true),
            ..CharAttrs::default()
        };
        char_runs.push(Run {
            start,
            len: end - start,
            style: None,
            overrides: attrs,
        });
    }

    let mut para_runs = Vec::new();
    let mut last_end = 0;
    for r in &s.para_runs {
        let (start, end) = (at(r.start).max(last_end), at(r.start + r.len));
        if end <= start {
            continue;
        }
        last_end = end;
        let spacing = match (r.word_spacing, r.letter_spacing) {
            (Some(w), Some(l)) => Some(Spacing {
                word_min: f64::from(w[0]),
                word_max: f64::from(w[1]),
                word_desired: f64::from(w[2]),
                letter_min: f64::from(l[0]),
                letter_max: f64::from(l[1]),
                letter_desired: f64::from(l[2]),
            }),
            _ => None,
        };
        let hyphenation = r.hyphenate.map(|on| Hyphenation {
            enabled: on,
            zone: r.hyphenation_zone.unwrap_or(36.0),
            max_consecutive: r.hyphen_limit.unwrap_or(0),
            ..Hyphenation::default()
        });
        let attrs = ParaAttrs {
            alignment: Some(match r.alignment {
                pm::Alignment::Left | pm::Alignment::Other(_) => Alignment::Left,
                pm::Alignment::Right => Alignment::Right,
                pm::Alignment::Centre => Alignment::Center,
                pm::Alignment::Justify => Alignment::Justify,
                pm::Alignment::ForceJustify => Alignment::ForceJustify,
            }),
            left_indent: Some(r.left_indent),
            right_indent: Some(r.right_indent),
            first_indent: Some(r.first_line_indent),
            space_before: r.space_before,
            space_after: r.space_after,
            auto_leading_pct: r.auto_leading_percent.map(f64::from),
            hyphenation,
            spacing,
            keep_with_next: r.keep_with_next,
            keep_together: r.keep_together,
            widow_control: r.widows,
            orphan_control: r.orphans,
            page_break_before: r.page_break_before,
            column_break_before: r.column_break_before,
            include_in_toc: r.include_in_toc,
            rule_above: r.rule_above.as_ref().map(|x| Some(rule(x, colours))),
            rule_below: r.rule_below.as_ref().map(|x| Some(rule(x, colours))),
            ..ParaAttrs::default()
        };
        para_runs.push(Run {
            start,
            len: end - start,
            style: r.style_id.and_then(|id| styles.get(&id).copied()),
            overrides: attrs,
        });
    }

    let id = p.add_story(text);
    if let Some(story) = p.story_mut(id) {
        story.char_runs = char_runs;
        story.para_runs = para_runs;
    }
    (id, offs)
}

fn rule(r: &pm::ParagraphRule, colours: &[ColorId]) -> ParaRule {
    ParaRule {
        width: r.width,
        style: stroke_style(r.style),
        color: colour(colours, usize::from(r.colour)),
        tint: f64::from(r.tint),
        width_of_column: !r.width_of_text,
        left_indent: r.left_indent,
        right_indent: r.right_indent,
        offset: r.offset,
    }
}

fn stroke_style(s: pm::StrokeStyle) -> StrokeStyle {
    match s {
        pm::StrokeStyle::Single | pm::StrokeStyle::Other(_) => StrokeStyle::Solid,
        pm::StrokeStyle::DoubleThin => StrokeStyle::Double,
        pm::StrokeStyle::ThickThin => StrokeStyle::ThickThin,
        pm::StrokeStyle::ThinThick => StrokeStyle::ThinThick,
        pm::StrokeStyle::Triple => StrokeStyle::Triple,
        pm::StrokeStyle::Dashed => StrokeStyle::Dashed,
        pm::StrokeStyle::SquareDots => StrokeStyle::SquareDots,
        pm::StrokeStyle::RoundDots => StrokeStyle::Dotted,
    }
}

struct ShapeCx<'a> {
    doc: &'a pm::PmDocument,
    colours: &'a [ColorId],
    story_ids: &'a [StoryId],
    char_offsets: &'a [Vec<usize>],
    images: HashMap<usize, puta_core::document::ImageId>,
    /// Text blocks per story with the story offset each starts at.
    threads: HashMap<StoryId, Vec<(usize, ItemId)>>,
}

impl ShapeCx<'_> {
    fn stroke(&self, s: Option<&pm::Stroke>) -> Stroke {
        match s {
            Some(s) => Stroke {
                width: s.width,
                style: stroke_style(s.style),
                color: colour(self.colours, s.colour),
                tint: f64::from(s.tint),
                reverse: s.reversed,
                overprint: s.overprint,
                ..Stroke::default()
            },
            None => Stroke {
                style: StrokeStyle::None,
                ..Stroke::default()
            },
        }
    }

    fn fill(&self, f: Option<&pm::Fill>) -> Fill {
        let Some(f) = f else {
            return Fill::default();
        };
        use pm::FillKind as K;
        Fill {
            pattern: match f.kind {
                K::None => FillPattern::None,
                K::Paper => FillPattern::Paper,
                K::Solid => FillPattern::Solid,
                K::VerticalLines | K::TightVerticalLines => FillPattern::Vertical,
                K::HorizontalLines | K::TightHorizontalLines => FillPattern::Horizontal,
                K::DiagonalLines | K::TightDiagonalLines => FillPattern::DiagonalUp,
                K::Grid | K::TightGrid => FillPattern::Cross,
                K::Other(n) => FillPattern::Other(n),
            },
            color: colour(self.colours, f.colour),
            tint: f64::from(f.tint),
            overprint: f.overprint,
        }
    }

    /// Items for a shape list, with `groups` (shape indices) folded into groups.
    fn items(
        &mut self,
        p: &mut Publication,
        shapes: &[pm::Shape],
        groups: &[Vec<usize>],
    ) -> Vec<Item> {
        let mut items: Vec<Option<Item>> = shapes.iter().map(|s| self.item(p, s)).collect();
        for g in groups {
            let members: Vec<Item> = g
                .iter()
                .filter_map(|&i| items.get_mut(i).and_then(Option::take))
                .collect();
            let Some(first) = g.iter().copied().min() else {
                continue;
            };
            if members.is_empty() || first >= items.len() {
                continue;
            }
            let bounds = members
                .iter()
                .map(|m| m.visual_bounds())
                .reduce(|a, b| a.union(&b))
                .unwrap_or_default();
            let id: ItemId = p.alloc_id();
            items[first] = Some(Item::new(
                id,
                Publication::DEFAULT_LAYER,
                ItemKind::Group(members),
                bounds,
            ));
        }
        items.into_iter().flatten().collect()
    }

    fn item(&mut self, p: &mut Publication, s: &pm::Shape) -> Option<Item> {
        let (bounds, transform) = match &s.transform {
            Some(t) if t.rotation != 0.0 || t.skew != 0.0 => {
                let f = t.frame();
                (
                    Rect::from_ltrb(f.left, f.top, f.right, f.bottom),
                    Transform {
                        rotation_deg: t.rotation,
                        skew_deg: t.skew,
                        ..Transform::default()
                    },
                )
            }
            _ => (
                Rect::from_ltrb(s.bounds.left, s.bounds.top, s.bounds.right, s.bounds.bottom),
                Transform::default(),
            ),
        };
        let stroke = self.stroke(s.stroke.as_ref());
        let fill = self.fill(s.fill.as_ref());
        let kind = match &s.kind {
            pm::ShapeKind::TextFrame { story, chars, .. } => {
                let si = (*story)?;
                let sid = *self.story_ids.get(si)?;
                let offs = self.char_offsets.get(si)?;
                let mut tb = TextBlock::new(sid);
                tb.inset = Insets::default();
                let range = chars.clone().unwrap_or(0..0);
                let at = |i: usize| offs.get(i).or(offs.last()).copied().unwrap_or(0);
                tb.text_range_start = at(range.start);
                tb.text_range_len = at(range.end).saturating_sub(tb.text_range_start);
                ItemKind::TextBlock(tb)
            }
            pm::ShapeKind::Line { start, end } => ItemKind::Line(LineShape {
                start: Point::new(start.x, start.y),
                end: Point::new(end.x, end.y),
                stroke: if s.stroke.is_some() {
                    stroke
                } else {
                    Stroke::default()
                },
            }),
            pm::ShapeKind::Rectangle { corner_preset } => ItemKind::Rect(RectShape {
                stroke,
                fill,
                corners: match corner_preset {
                    0 => CornerStyle::Square,
                    n => CornerStyle::Rounded(f64::from(*n) * 3.0),
                },
            }),
            pm::ShapeKind::Ellipse => ItemKind::Ellipse(EllipseShape { stroke, fill }),
            pm::ShapeKind::Polygon { points, closed } => ItemKind::Polygon(PolygonShape {
                points: points.iter().map(|q| Point::new(q.x, q.y)).collect(),
                closed: *closed,
                sides: None,
                star_inset_pct: 0.0,
                stroke,
                fill,
            }),
            pm::ShapeKind::Image { image, .. } => {
                let mut r = ImageRef {
                    image: None,
                    link: None,
                    format: String::new(),
                    pixel_width: 0,
                    pixel_height: 0,
                    content_bounds: bounds,
                };
                if let Some(img) = image.and_then(|i| self.doc.images.get(i).map(|x| (i, x))) {
                    let (i, img) = img;
                    let (fmt, mime) = match img.format {
                        pm::ImageFormat::Tiff => ("tiff", "image/tiff"),
                        pm::ImageFormat::Jpeg => ("jpeg", "image/jpeg"),
                        pm::ImageFormat::Wmf => ("wmf", "image/wmf"),
                        pm::ImageFormat::Pict => ("pict", "image/pict"),
                        pm::ImageFormat::Unknown => ("unknown", "application/octet-stream"),
                    };
                    r.format = fmt.into();
                    r.link = img.link_path.clone();
                    if let Some((w, h)) = img.original_size {
                        r.pixel_width = u32::from(w);
                        r.pixel_height = u32::from(h);
                    }
                    if !img.data.is_empty() {
                        let id = match self.images.get(&i) {
                            Some(id) => *id,
                            None => {
                                let id = p.alloc_id();
                                p.images.push(ImageAsset {
                                    id,
                                    name: img
                                        .link_path
                                        .clone()
                                        .unwrap_or_else(|| format!("image{}.{fmt}", i + 1)),
                                    media_type: mime.into(),
                                    data: img.data.clone(),
                                });
                                self.images.insert(i, id);
                                id
                            }
                        };
                        r.image = Some(id);
                    }
                }
                ItemKind::Image(r)
            }
            pm::ShapeKind::GroupStart | pm::ShapeKind::GroupEnd | pm::ShapeKind::Unknown(_) => {
                return None
            }
        };
        let id: ItemId = p.alloc_id();
        if let ItemKind::TextBlock(tb) = &kind {
            self.threads
                .entry(tb.story)
                .or_default()
                .push((tb.text_range_start, id));
        }
        let mut item = Item::new(id, Publication::DEFAULT_LAYER, kind, bounds);
        item.transform = transform;
        item.locked = s.locked;
        item.non_printing = s.non_printing;
        Some(item)
    }
}
