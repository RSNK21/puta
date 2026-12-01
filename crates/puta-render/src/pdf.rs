//! Print-ready PDF export: CID-keyed embedded subset fonts, ToUnicode maps,
//! DeviceCMYK/Separation colour, JPEG pass-through and Flate images.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use pdf_writer::types::{CidFontType, FontFlags, LineCapStyle, SystemInfo};
use pdf_writer::writers::Resources;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect as PdfRect, Ref, Str, TextStr};
use puta_core::document::Affine;
use subsetter::GlyphRemapper;

use crate::display::{
    DisplayItem, DisplayList, FontData, GlyphItem, GroupItem, ImageData, ImageItem, ImageSource,
    Paint, PathCmd,
};
use crate::error::RenderError;
use crate::stroke::stroke_layers;

/// Print boxes around each page. The display list size is the trim size.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PageBoxes {
    /// Bleed beyond the trim edge on every side, in points.
    pub bleed: f64,
    /// Extra media beyond the bleed (crop marks, slug), in points.
    pub slug: f64,
}

/// Options for [`write_pdf`].
#[derive(Debug, Clone)]
pub struct PdfOptions {
    /// Document title.
    pub title: Option<String>,
    /// Document author.
    pub author: Option<String>,
    /// Embed only the glyphs used.
    pub subset_fonts: bool,
    /// PDF version (major, minor).
    pub pdf_version: (u8, u8),
    /// Flate-compress streams.
    pub compress: bool,
    /// Media, bleed and trim boxes.
    pub boxes: PageBoxes,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            title: None,
            author: None,
            subset_fonts: true,
            pdf_version: (1, 7),
            compress: true,
            boxes: PageBoxes::default(),
        }
    }
}

/// Write `pages` as one PDF document.
pub fn write_pdf(pages: &[DisplayList], opts: &PdfOptions) -> Result<Vec<u8>, RenderError> {
    if pages.is_empty() {
        return Err(RenderError::Pdf("no pages".into()));
    }
    let mut w = Writer::new(opts);
    w.collect_fonts(pages);
    w.write_fonts()?;

    let catalog = w.alloc();
    let tree = w.alloc();
    let info = w.alloc();
    let mut page_refs = Vec::new();
    for page in pages {
        let id = w.write_page(page, tree)?;
        page_refs.push(id);
    }
    let mut pdf = w.pdf;
    pdf.set_version(opts.pdf_version.0, opts.pdf_version.1);
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_refs.iter().copied())
        .count(page_refs.len() as i32);
    let mut di = pdf.document_info(info);
    if let Some(t) = &opts.title {
        di.title(TextStr(t));
    }
    if let Some(a) = &opts.author {
        di.author(TextStr(a));
    }
    di.creator(TextStr("Puta"));
    di.producer(TextStr("puta-render"));
    di.finish();
    Ok(pdf.finish())
}

type FontKey = (usize, u32);

struct FontUse {
    data: FontData,
    gids: BTreeSet<u16>,
    texts: HashMap<u16, String>,
}

struct FontEntry {
    id: Ref,
    index: usize,
    /// old glyph id → CID.
    cid: HashMap<u16, u16>,
}

#[derive(Default)]
struct Ctx {
    fonts: BTreeMap<String, Ref>,
    xobjects: BTreeMap<String, Ref>,
    spaces: BTreeMap<String, Ref>,
    gstates: BTreeMap<String, f32>,
}

impl Ctx {
    fn write_resources(&self, mut r: Resources<'_>) {
        if !self.fonts.is_empty() {
            let mut d = r.fonts();
            for (n, id) in &self.fonts {
                d.pair(Name(n.as_bytes()), *id);
            }
        }
        if !self.xobjects.is_empty() {
            let mut d = r.x_objects();
            for (n, id) in &self.xobjects {
                d.pair(Name(n.as_bytes()), *id);
            }
        }
        if !self.spaces.is_empty() {
            let mut d = r.color_spaces();
            for (n, id) in &self.spaces {
                d.pair(Name(n.as_bytes()), *id);
            }
        }
        if !self.gstates.is_empty() {
            let mut d = r.ext_g_states();
            for (n, a) in &self.gstates {
                d.insert(Name(n.as_bytes()))
                    .start::<pdf_writer::writers::ExtGraphicsState>()
                    .non_stroking_alpha(*a)
                    .stroking_alpha(*a);
            }
        }
    }
}

struct Writer<'o> {
    pdf: Pdf,
    next: i32,
    opts: &'o PdfOptions,
    uses: HashMap<FontKey, FontUse>,
    order: Vec<FontKey>,
    fonts: HashMap<FontKey, FontEntry>,
    spot_spaces: HashMap<String, Ref>,
    images: HashMap<(usize, u32), Ref>,
    n_forms: usize,
}

fn to_matrix(a: &Affine) -> [f32; 6] {
    [
        a.a as f32, a.b as f32, a.c as f32, a.d as f32, a.e as f32, a.f as f32,
    ]
}

impl<'o> Writer<'o> {
    fn new(opts: &'o PdfOptions) -> Self {
        Self {
            pdf: Pdf::new(),
            next: 1,
            opts,
            uses: HashMap::new(),
            order: Vec::new(),
            fonts: HashMap::new(),
            spot_spaces: HashMap::new(),
            images: HashMap::new(),
            n_forms: 0,
        }
    }

    fn alloc(&mut self) -> Ref {
        let r = Ref::new(self.next);
        self.next += 1;
        r
    }

    fn put_stream(&mut self, id: Ref, data: &[u8], filter_extra: Option<Filter>) {
        // `filter_extra` marks data that is already encoded (e.g. DCT).
        if let Some(f) = filter_extra {
            self.pdf.stream(id, data).filter(f);
        } else if self.opts.compress {
            let z = deflate(data);
            self.pdf.stream(id, &z).filter(Filter::FlateDecode);
        } else {
            self.pdf.stream(id, data);
        }
    }

    // ---- fonts -------------------------------------------------------

    fn collect_fonts(&mut self, pages: &[DisplayList]) {
        fn walk(w: &mut Writer<'_>, items: &[DisplayItem]) {
            for it in items {
                match it {
                    DisplayItem::Glyphs(g) => w.note_glyphs(g),
                    DisplayItem::Group(g) => walk(w, &g.items),
                    _ => {}
                }
            }
        }
        for p in pages {
            walk(self, &p.items);
        }
    }

    fn note_glyphs(&mut self, g: &GlyphItem) {
        let key = g.font.key();
        if !self.uses.contains_key(&key) {
            self.order.push(key);
        }
        let u = self.uses.entry(key).or_insert_with(|| FontUse {
            data: g.font.clone(),
            gids: BTreeSet::new(),
            texts: HashMap::new(),
        });
        u.gids.extend(g.glyphs.iter().map(|x| x.id));
        for c in &g.clusters {
            if let Some(first) = g.glyphs.get(c.glyphs.start) {
                u.texts.entry(first.id).or_insert_with(|| c.text.clone());
            }
        }
    }

    fn write_fonts(&mut self) -> Result<(), RenderError> {
        let order = self.order.clone();
        for (index, key) in order.iter().enumerate() {
            let Some(u) = self.uses.remove(key) else {
                continue;
            };
            let entry = self.write_font(index, &u)?;
            self.fonts.insert(*key, entry);
        }
        Ok(())
    }

    fn write_font(&mut self, index: usize, u: &FontUse) -> Result<FontEntry, RenderError> {
        let face = ttf_parser::Face::parse(&u.data.bytes, u.data.index)
            .map_err(|e| RenderError::Font(e.to_string()))?;
        let mut cid: HashMap<u16, u16> = HashMap::new();
        let mut embedded: Option<Vec<u8>> = None;
        if self.opts.subset_fonts {
            let mut remap = GlyphRemapper::new();
            remap.remap(0);
            for g in &u.gids {
                remap.remap(*g);
            }
            match subsetter::subset(&u.data.bytes, u.data.index, &remap) {
                Ok(bytes) => {
                    for old in std::iter::once(0).chain(u.gids.iter().copied()) {
                        if let Some(new) = remap.get(old) {
                            cid.insert(old, new);
                        }
                    }
                    embedded = Some(bytes);
                }
                Err(e) => log::warn!("font subsetting failed, embedding in full: {e:?}"),
            }
        }
        let subset = embedded.is_some();
        let font_bytes: &[u8] = embedded.as_deref().unwrap_or(&u.data.bytes[..]);
        if !subset {
            for g in &u.gids {
                cid.insert(*g, *g);
            }
            cid.insert(0, 0);
        }

        let type0 = self.alloc();
        let cidfont = self.alloc();
        let desc = self.alloc();
        let file = self.alloc();
        let tounicode = self.alloc();

        let ps_name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == 6 && n.is_unicode())
            .and_then(|n| n.to_string())
            .unwrap_or_else(|| "Font".into());
        let mut clean: String = ps_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if clean.is_empty() {
            clean = "Font".into();
        }
        let base = if subset {
            format!("{}+{clean}", subset_tag(index))
        } else {
            clean
        };

        let is_cff = font_bytes.starts_with(b"OTTO") || !is_sfnt(font_bytes);
        let upem = f32::from(face.units_per_em().max(1));
        let scale = 1000.0 / upem;

        // Font file.
        {
            let z = if self.opts.compress {
                deflate(font_bytes)
            } else {
                font_bytes.to_vec()
            };
            let mut s = self.pdf.stream(file, &z);
            if self.opts.compress {
                s.filter(Filter::FlateDecode);
            }
            if is_cff {
                s.pair(
                    Name(b"Subtype"),
                    if is_sfnt(font_bytes) {
                        Name(b"OpenType")
                    } else {
                        Name(b"CIDFontType0C")
                    },
                );
            } else {
                s.pair(Name(b"Length1"), font_bytes.len() as i32);
            }
        }

        // Descriptor.
        let bb = face.global_bounding_box();
        {
            let mut d = self.pdf.font_descriptor(desc);
            d.name(Name(base.as_bytes()))
                .flags(FontFlags::NON_SYMBOLIC)
                .bbox(PdfRect::new(
                    f32::from(bb.x_min) * scale,
                    f32::from(bb.y_min) * scale,
                    f32::from(bb.x_max) * scale,
                    f32::from(bb.y_max) * scale,
                ))
                .italic_angle(face.italic_angle())
                .ascent(f32::from(face.ascender()) * scale)
                .descent(f32::from(face.descender()) * scale)
                .cap_height(
                    face.capital_height()
                        .map(|h| f32::from(h) * scale)
                        .unwrap_or(f32::from(face.ascender()) * scale),
                )
                .stem_v(80.0);
            if is_cff {
                d.font_file3(file);
            } else {
                d.font_file2(file);
            }
        }

        // CID font with widths.
        let mut by_cid: Vec<(u16, u16)> = cid.iter().map(|(o, n)| (*n, *o)).collect();
        by_cid.sort_unstable();
        {
            let mut f = self.pdf.cid_font(cidfont);
            f.subtype(if is_cff {
                CidFontType::Type0
            } else {
                CidFontType::Type2
            })
            .base_font(Name(base.as_bytes()))
            .system_info(SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"Identity"),
                supplement: 0,
            })
            .font_descriptor(desc)
            .default_width(1000.0);
            if !is_cff {
                f.cid_to_gid_map_predefined(Name(b"Identity"));
            }
            let mut widths = f.widths();
            let mut i = 0;
            while i < by_cid.len() {
                let start = by_cid[i].0;
                let mut run = vec![];
                let mut j = i;
                while j < by_cid.len() && by_cid[j].0 as usize == start as usize + (j - i) {
                    let adv = face
                        .glyph_hor_advance(ttf_parser::GlyphId(by_cid[j].1))
                        .unwrap_or(0);
                    run.push(f32::from(adv) * scale);
                    j += 1;
                }
                widths.consecutive(start, run);
                i = j;
            }
            widths.finish();
            f.finish();
        }

        self.pdf
            .type0_font(type0)
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cidfont)
            .to_unicode(tounicode);

        // ToUnicode: first glyph of a cluster carries the whole text.
        let mut cmap = pdf_writer::types::UnicodeCmap::new(
            Name(b"Adobe-Identity-UCS"),
            SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"UCS"),
                supplement: 0,
            },
        );
        for (new, old) in &by_cid {
            if let Some(t) = u.texts.get(old) {
                cmap.pair_with_multiple(*new, t.chars());
            }
        }
        let cm = cmap.finish();
        self.put_stream(tounicode, cm.as_slice(), None);

        Ok(FontEntry {
            id: type0,
            index,
            cid,
        })
    }

    // ---- pages -------------------------------------------------------

    fn write_page(&mut self, page: &DisplayList, tree: Ref) -> Result<Ref, RenderError> {
        let b = self.opts.boxes;
        let m = (b.bleed + b.slug).max(0.0);
        let mw = page.width_pt + 2.0 * m;
        let mh = page.height_pt + 2.0 * m;
        let mut ctx = Ctx::default();
        let mut c = Content::new();
        c.transform([1.0, 0.0, 0.0, -1.0, m as f32, (mh - m) as f32]);
        if let Some(bg) = &page.background {
            self.set_paint(&mut c, &mut ctx, bg, false);
            c.rect(
                -(b.bleed as f32),
                -(b.bleed as f32),
                (page.width_pt + 2.0 * b.bleed) as f32,
                (page.height_pt + 2.0 * b.bleed) as f32,
            )
            .fill_nonzero();
        }
        self.draw_items(&mut c, &mut ctx, &page.items)?;
        let content = c.finish();
        let content_id = self.alloc();
        self.put_stream(content_id, content.as_slice(), None);

        let id = self.alloc();
        let r = |x: f64, y: f64, w: f64, h: f64| {
            PdfRect::new(x as f32, y as f32, (x + w) as f32, (y + h) as f32)
        };
        let mut p = self.pdf.page(id);
        p.parent(tree)
            .media_box(r(0.0, 0.0, mw, mh))
            .bleed_box(r(
                b.slug,
                b.slug,
                page.width_pt + 2.0 * b.bleed,
                page.height_pt + 2.0 * b.bleed,
            ))
            .trim_box(r(m, m, page.width_pt, page.height_pt))
            .contents(content_id);
        ctx.write_resources(p.resources());
        p.finish();
        Ok(id)
    }

    fn draw_items(
        &mut self,
        c: &mut Content,
        ctx: &mut Ctx,
        items: &[DisplayItem],
    ) -> Result<(), RenderError> {
        for item in items {
            match item {
                DisplayItem::Path { path, fill, stroke } => {
                    if let Some(f) = fill {
                        self.set_paint(c, ctx, f, false);
                        emit_path(c, path);
                        c.fill_nonzero();
                    }
                    if let Some(s) = stroke {
                        for layer in stroke_layers(path, s.width, &s.style) {
                            self.set_paint(c, ctx, &s.paint, true);
                            c.save_state();
                            c.set_line_width(layer.width as f32);
                            if layer.round_caps {
                                c.set_line_cap(LineCapStyle::RoundCap);
                            }
                            if !layer.dash.is_empty() {
                                c.set_dash_pattern(layer.dash.iter().map(|d| *d as f32), 0.0);
                            }
                            emit_path(c, &layer.path);
                            c.stroke();
                            c.restore_state();
                        }
                    }
                }
                DisplayItem::Glyphs(g) => self.draw_glyphs(c, ctx, g)?,
                DisplayItem::Image(i) => self.draw_image(c, ctx, i)?,
                DisplayItem::Group(g) => self.draw_group(c, ctx, g)?,
            }
        }
        Ok(())
    }

    fn set_paint(&mut self, c: &mut Content, ctx: &mut Ctx, paint: &Paint, stroke: bool) {
        let f = |v: f64| v.clamp(0.0, 1.0) as f32;
        match paint {
            Paint::Rgb { r, g, b } => {
                if stroke {
                    c.set_stroke_rgb(f(*r), f(*g), f(*b));
                } else {
                    c.set_fill_rgb(f(*r), f(*g), f(*b));
                }
            }
            Paint::Cmyk {
                c: cy,
                m,
                y,
                k,
                tint,
            } => {
                let t = tint.clamp(0.0, 1.0);
                let v = [f(cy * t), f(m * t), f(y * t), f(k * t)];
                if stroke {
                    c.set_stroke_cmyk(v[0], v[1], v[2], v[3]);
                } else {
                    c.set_fill_cmyk(v[0], v[1], v[2], v[3]);
                }
            }
            Paint::Spot { name, alt, tint } => {
                let id = match self.spot_spaces.get(name) {
                    Some(id) => *id,
                    None => {
                        let id = self.alloc();
                        let cs = self.pdf.color_space(id);
                        let mut sep = cs.separation(Name(name.as_bytes()));
                        sep.alternate_color_space().device_cmyk();
                        sep.tint_exponential()
                            .domain([0.0, 1.0])
                            .c0([0.0, 0.0, 0.0, 0.0])
                            .c1([f(alt[0]), f(alt[1]), f(alt[2]), f(alt[3])])
                            .n(1.0);
                        sep.finish();
                        self.spot_spaces.insert(name.clone(), id);
                        id
                    }
                };
                let key = format!("Cs{}", id.get());
                ctx.spaces.insert(key.clone(), id);
                if stroke {
                    c.set_stroke_color_space(Name(key.as_bytes()));
                    c.set_stroke_color([f(*tint)]);
                } else {
                    c.set_fill_color_space(Name(key.as_bytes()));
                    c.set_fill_color([f(*tint)]);
                }
            }
        }
    }

    fn draw_glyphs(
        &mut self,
        c: &mut Content,
        ctx: &mut Ctx,
        g: &GlyphItem,
    ) -> Result<(), RenderError> {
        let Some(entry) = self.fonts.get(&g.font.key()) else {
            return Err(RenderError::Font("font was not collected".into()));
        };
        let name = format!("F{}", entry.index);
        ctx.fonts.insert(name.clone(), entry.id);
        let codes: Vec<(usize, [u8; 2])> = g
            .glyphs
            .iter()
            .enumerate()
            .map(|(i, gl)| (i, entry.cid.get(&gl.id).copied().unwrap_or(0).to_be_bytes()))
            .collect();
        self.set_paint(c, ctx, &g.paint, false);
        c.begin_text();
        c.set_font(Name(name.as_bytes()), g.size as f32);
        // Text space is y-up inside the page's y-down CTM, hence the -1.
        let (sx, sk) = (g.scale_x as f32, g.skew as f32);
        for (i, code) in codes {
            let gl = &g.glyphs[i];
            c.set_text_matrix([sx, 0.0, sk, -1.0, gl.x as f32, gl.y as f32]);
            c.show(Str(&code));
        }
        c.end_text();
        Ok(())
    }

    fn draw_image(
        &mut self,
        c: &mut Content,
        ctx: &mut Ctx,
        img: &ImageItem,
    ) -> Result<(), RenderError> {
        let t = &img.transform;
        let target_w = img.dpi.and_then(|dpi| {
            let w = t.a.hypot(t.b) / 72.0 * dpi;
            (w >= 1.0 && w * 1.25 < f64::from(img.data.width)).then(|| w.ceil() as u32)
        });
        let id = self.image_object(&img.data, target_w)?;
        let name = format!("Im{}", id.get());
        ctx.xobjects.insert(name.clone(), id);
        c.save_state();
        if let Some(clip) = &img.clip {
            emit_path(c, clip);
            c.clip_nonzero();
            c.end_path();
        }
        let flip = Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: -1.0,
            e: 0.0,
            f: 1.0,
        };
        c.transform(to_matrix(&flip.then(t)));
        c.x_object(Name(name.as_bytes()));
        c.restore_state();
        Ok(())
    }

    fn image_object(&mut self, d: &ImageData, target_w: Option<u32>) -> Result<Ref, RenderError> {
        let key = (d as *const ImageData as usize, target_w.unwrap_or(0));
        if let Some(id) = self.images.get(&key) {
            return Ok(*id);
        }
        let id = self.alloc();
        match &d.source {
            ImageSource::Jpeg(bytes) => {
                let info = jpeg_info(bytes)
                    .ok_or_else(|| RenderError::Image("unreadable JPEG header".into()))?;
                let mut s = self.pdf.image_xobject(id, bytes);
                s.filter(Filter::DctDecode);
                s.width(info.width as i32).height(info.height as i32);
                match info.components {
                    1 => s.color_space().device_gray(),
                    4 => {
                        s.color_space().device_cmyk();
                        if info.adobe {
                            s.decode([1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
                        }
                    }
                    _ => s.color_space().device_rgb(),
                };
                s.bits_per_component(8);
            }
            ImageSource::Rgba8(_) | ImageSource::Png(_) => {
                let (mut w, mut h, mut rgba) = match &d.source {
                    ImageSource::Rgba8(px) => {
                        if px.len() as u64 != u64::from(d.width) * u64::from(d.height) * 4 {
                            return Err(RenderError::Image("rgba buffer size mismatch".into()));
                        }
                        (d.width, d.height, px.clone())
                    }
                    ImageSource::Png(b) | ImageSource::Jpeg(b) => {
                        let im = image::load_from_memory(b)
                            .map_err(|e| RenderError::Image(e.to_string()))?
                            .to_rgba8();
                        (im.width(), im.height(), im.into_raw())
                    }
                };
                if let Some(tw) = target_w.filter(|tw| *tw < w) {
                    let th = ((u64::from(h) * u64::from(tw)) / u64::from(w)).max(1) as u32;
                    rgba = box_downsample(&rgba, w, h, tw, th);
                    w = tw;
                    h = th;
                }
                let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
                let mut alpha = Vec::with_capacity(rgba.len() / 4);
                for px in rgba.as_chunks::<4>().0 {
                    rgb.extend_from_slice(&px[..3]);
                    alpha.push(px[3]);
                }
                let smask = if alpha.iter().any(|a| *a != 255) {
                    let sid = self.alloc();
                    let data = self.maybe_deflate(&alpha);
                    let mut s = self.pdf.image_xobject(sid, &data.0);
                    if data.1 {
                        s.filter(Filter::FlateDecode);
                    }
                    s.width(w as i32).height(h as i32);
                    s.color_space().device_gray();
                    s.bits_per_component(8);
                    s.finish();
                    Some(sid)
                } else {
                    None
                };
                let data = self.maybe_deflate(&rgb);
                let mut s = self.pdf.image_xobject(id, &data.0);
                if data.1 {
                    s.filter(Filter::FlateDecode);
                }
                s.width(w as i32).height(h as i32);
                s.color_space().device_rgb();
                s.bits_per_component(8);
                if let Some(sid) = smask {
                    s.s_mask(sid);
                }
            }
        }
        self.images.insert(key, id);
        Ok(id)
    }

    fn maybe_deflate(&self, data: &[u8]) -> (Vec<u8>, bool) {
        if self.opts.compress {
            (deflate(data), true)
        } else {
            (data.to_vec(), false)
        }
    }

    fn draw_group(
        &mut self,
        c: &mut Content,
        ctx: &mut Ctx,
        g: &GroupItem,
    ) -> Result<(), RenderError> {
        c.save_state();
        if let Some(clip) = &g.clip {
            emit_path(c, clip);
            c.clip_nonzero();
            c.end_path();
        }
        c.transform(to_matrix(&g.transform));
        let translucent = g.opacity < 1.0 && self.opts.pdf_version >= (1, 4);
        if !translucent {
            self.draw_items(c, ctx, &g.items)?;
        } else {
            let mut inner_ctx = Ctx::default();
            let mut inner = Content::new();
            self.draw_items(&mut inner, &mut inner_ctx, &g.items)?;
            let bytes = inner.finish();
            let form = self.alloc();
            self.n_forms += 1;
            let z = self.maybe_deflate(bytes.as_slice());
            let mut s = self.pdf.form_xobject(form, &z.0);
            if z.1 {
                s.filter(Filter::FlateDecode);
            }
            s.bbox(PdfRect::new(-50000.0, -50000.0, 50000.0, 50000.0));
            s.group().transparency().isolated(true);
            inner_ctx.write_resources(s.resources());
            s.finish();
            let alpha = format!("Gs{}", form.get());
            ctx.gstates
                .insert(alpha.clone(), g.opacity.clamp(0.0, 1.0) as f32);
            let name = format!("Fm{}", form.get());
            ctx.xobjects.insert(name.clone(), form);
            c.set_parameters(Name(alpha.as_bytes()));
            c.x_object(Name(name.as_bytes()));
        }
        c.restore_state();
        Ok(())
    }
}

fn emit_path(c: &mut Content, path: &[PathCmd]) {
    let mut cur = (0.0f64, 0.0f64);
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(x, y) => {
                c.move_to(x as f32, y as f32);
                cur = (x, y);
            }
            PathCmd::LineTo(x, y) => {
                c.line_to(x as f32, y as f32);
                cur = (x, y);
            }
            PathCmd::QuadTo(qx, qy, x, y) => {
                let (x1, y1) = (
                    cur.0 + 2.0 / 3.0 * (qx - cur.0),
                    cur.1 + 2.0 / 3.0 * (qy - cur.1),
                );
                let (x2, y2) = (x + 2.0 / 3.0 * (qx - x), y + 2.0 / 3.0 * (qy - y));
                c.cubic_to(
                    x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
                );
                cur = (x, y);
            }
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                c.cubic_to(
                    x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
                );
                cur = (x, y);
            }
            PathCmd::Close => {
                c.close_path();
            }
        }
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    // Writing to a Vec cannot fail.
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

fn is_sfnt(b: &[u8]) -> bool {
    b.starts_with(&[0, 1, 0, 0]) || b.starts_with(b"OTTO") || b.starts_with(b"true")
}

/// Six-letter tag required before `+` in subset font names.
fn subset_tag(mut n: usize) -> String {
    (0..6)
        .map(|_| {
            let c = (b'A' + (n % 26) as u8) as char;
            n /= 26;
            c
        })
        .collect()
}

fn box_downsample(src: &[u8], w: u32, h: u32, tw: u32, th: u32) -> Vec<u8> {
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for ty in 0..th {
        let y0 = (u64::from(ty) * u64::from(h) / u64::from(th)) as u32;
        let y1 = (((u64::from(ty) + 1) * u64::from(h) / u64::from(th)) as u32).max(y0 + 1);
        for tx in 0..tw {
            let x0 = (u64::from(tx) * u64::from(w) / u64::from(tw)) as u32;
            let x1 = (((u64::from(tx) + 1) * u64::from(w) / u64::from(tw)) as u32).max(x0 + 1);
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    let i = ((y * w + x) * 4) as usize;
                    for (k, a) in acc.iter_mut().enumerate() {
                        *a += u64::from(src[i + k]);
                    }
                    n += 1;
                }
            }
            let o = ((ty * tw + tx) * 4) as usize;
            for k in 0..4 {
                out[o + k] = (acc[k] / n.max(1)) as u8;
            }
        }
    }
    out
}

struct JpegInfo {
    width: u32,
    height: u32,
    components: u8,
    adobe: bool,
}

fn jpeg_info(b: &[u8]) -> Option<JpegInfo> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    let mut adobe = false;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) {
            i += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
        let seg = b.get(i + 4..i + 2 + len)?;
        if m == 0xEE && seg.starts_with(b"Adobe") {
            adobe = true;
        }
        if matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            if seg.len() < 6 {
                return None;
            }
            return Some(JpegInfo {
                height: u32::from(u16::from_be_bytes([seg[1], seg[2]])),
                width: u32::from(u16::from_be_bytes([seg[3], seg[4]])),
                components: seg[5],
                adobe,
            });
        }
        i += 2 + len;
    }
    None
}

#[allow(unused)]
fn _assert_send(_: &GroupItem) {}
