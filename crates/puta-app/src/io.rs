//! File traffic between the desktop shell and the engine crates: File ▸ Open
//! for foreign publications, the readers behind File ▸ Place, and
//! File ▸ Export.

use std::collections::HashMap;
use std::path::Path;

use puta_convert::layout::{layout_publication, LayoutOptions};
use puta_convert::open::{probe, read_raw, InputFormat};
use puta_convert::smart_open::{smart_open, SmartOpenOptions, SmartOpenReport};
use puta_core::document::*;
use puta_core::Publication;
use puta_text::FontSystem;

/// What File ▸ Open found besides the publication: the PANOSE-style font
/// matching results PageMaker shows after opening.
#[derive(Clone, Debug, Default)]
pub struct OpenReport {
    pub file: String,
    pub format: String,
    pub smart: SmartOpenReport,
    /// Fonts the publication asks for that are not installed, with the face used instead.
    pub missing: Vec<(String, String)>,
    pub warnings: Vec<String>,
}

impl OpenReport {
    /// PageMaker only shows the results dialog when something was substituted.
    pub fn worth_showing(&self) -> bool {
        self.smart.has_legacy() || !self.missing.is_empty() || !self.warnings.is_empty()
    }
}

/// File extensions File ▸ Open accepts besides `.puta`.
pub const OPEN_EXTS: &[&str] = &[
    "pmd", "pm7", "p65", "t65", "pmt", "pm6", "pt6", "pm5", "pt5", "pm4", "pt4", "idml", "indd",
    "indt", "inx",
];

/// Text formats File ▸ Place reads.
pub const TEXT_EXTS: &[&str] = &["docx", "rtf", "txt", "text", "tag", "ttx"];
/// Graphic formats File ▸ Place reads.
pub const GRAPHIC_EXTS: &[&str] = &["tif", "tiff", "jpg", "jpeg", "png", "gif", "bmp"];

pub fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn is_graphic(path: &Path) -> bool {
    GRAPHIC_EXTS.contains(&ext_of(path).as_str())
}

/// Opens a PageMaker, InDesign or other foreign publication: reads it,
/// converts legacy 8-bit Indic fonts to Unicode and lays out loose text.
pub fn open_foreign(path: &Path, fonts: &FontSystem) -> Result<(Publication, OpenReport), String> {
    let (mut publ, smart) =
        puta_convert::open::open_with(path, &SmartOpenOptions::default(), fonts)
            .map_err(|e| format!("Cannot open “{}”: {e}", file_name(path)))?;
    if publ.pages.is_empty() {
        publ.add_page();
    }
    if publ.title.is_empty() {
        publ.title = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    let format = publ
        .metadata
        .source_format
        .clone()
        .map(|f| match &publ.metadata.source_version {
            Some(v) => format!("{f} {v}"),
            None => f,
        })
        .unwrap_or_else(|| {
            probe(path)
                .map(|f| f.name().to_string())
                .unwrap_or_default()
        });
    let report = OpenReport {
        file: file_name(path),
        format,
        missing: missing_fonts(
            &publ,
            fonts,
            &smart
                .fonts
                .iter()
                .map(|f| f.legacy_name.clone())
                .collect::<Vec<_>>(),
        ),
        warnings: publ.metadata.import_warnings.clone(),
        smart,
    };
    Ok((publ, report))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Font families the text actually uses that are not installed, paired with
/// the family drawn in their place. Legacy fonts already converted to Unicode
/// are not missing: their text now uses the replacement face.
pub fn missing_fonts(
    publ: &Publication,
    fonts: &FontSystem,
    converted: &[String],
) -> Vec<(String, String)> {
    let mut used: Vec<FontId> = Vec::new();
    let mut note = |a: &CharAttrs| {
        if let Some(Some(f)) = a.font {
            if !used.contains(&f) {
                used.push(f);
            }
        }
    };
    for s in &publ.stories {
        for r in &s.char_runs {
            note(&r.overrides);
        }
    }
    for st in &publ.para_styles {
        note(&st.char);
    }
    for st in &publ.char_styles {
        note(&st.char);
    }
    if let Some(f) = publ.prefs.default_char.font {
        used.push(f);
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for f in publ.fonts.iter().filter(|f| used.contains(&f.id)) {
        let fam = f.family.trim_start_matches("$ID/").to_string();
        if fam.is_empty()
            || f.legacy_encoding.is_some()
            || converted.iter().any(|c| c.eq_ignore_ascii_case(&fam))
            || out.iter().any(|(m, _)| *m == fam)
        {
            continue;
        }
        if fonts.query(&fam, 400, false).is_some() {
            continue;
        }
        let sub = if fonts.query("Noto Serif", 400, false).is_some() {
            "Noto Serif"
        } else {
            "Noto Sans"
        };
        out.push((fam, sub.to_string()));
    }
    out
}

// ---- Place: text ---------------------------------------------------------------------

/// PageMaker's text import options.
#[derive(Clone, Copy, Debug)]
pub struct TextOptions {
    pub retain_format: bool,
    pub convert_quotes: bool,
    pub read_tags: bool,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            retain_format: true,
            convert_quotes: true,
            read_tags: false,
        }
    }
}

/// Text read for placing: a scratch publication holding one story.
pub struct PlacedText {
    pub src: Publication,
    pub story: StoryId,
    pub smart: SmartOpenReport,
    pub retain: bool,
}

/// Reads a text file for File ▸ Place. Legacy-font text (Nudi, Baraha,
/// Chanakya…) comes out as Unicode.
pub fn read_place_text(
    path: &Path,
    opts: TextOptions,
    fonts: &FontSystem,
) -> Result<PlacedText, String> {
    let (mut src, fmt) =
        read_raw(path).map_err(|e| format!("Cannot place “{}”: {e}", file_name(path)))?;
    if !matches!(
        fmt,
        InputFormat::Docx | InputFormat::Rtf | InputFormat::TaggedText | InputFormat::Text
    ) {
        return Err(format!(
            "“{}” is a {} publication; PageMaker cannot place it as text.",
            file_name(path),
            fmt.name()
        ));
    }
    let smart = smart_open(&mut src, &SmartOpenOptions::default(), Some(fonts));
    let story = src
        .stories
        .iter()
        .filter(|s| !is_footnote_story(&src, s.id))
        .max_by_key(|s| s.text.len())
        .map(|s| s.id)
        .ok_or_else(|| format!("“{}” contains no text.", file_name(path)))?;
    if opts.read_tags && fmt == InputFormat::Text {
        read_style_tags(&mut src, story);
    }
    if opts.convert_quotes {
        if let Some(s) = src.story_mut(story) {
            convert_quotes(s);
        }
    }
    Ok(PlacedText {
        src,
        story,
        smart,
        retain: opts.retain_format,
    })
}

fn is_footnote_story(p: &Publication, id: StoryId) -> bool {
    p.stories
        .iter()
        .any(|s| s.footnotes.iter().any(|f| f.story == id))
}

/// "Read tags": a paragraph that starts with `<Style name>` gets that
/// paragraph style and loses the tag.
fn read_style_tags(p: &mut Publication, story: StoryId) {
    let Some(s) = p.story(story) else { return };
    let paras = s.paragraphs();
    let mut tags: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for r in paras {
        let t = &s.text[r.clone()];
        if let Some(rest) = t.strip_prefix('<') {
            if let Some(end) = rest.find('>') {
                let name = &rest[..end];
                if !name.is_empty() && name.len() < 64 && !name.contains('<') {
                    tags.push((r.start..r.start + end + 2, name.to_string()));
                }
            }
        }
    }
    for (tag, name) in tags.into_iter().rev() {
        let id = match p.para_styles.iter().find(|st| st.name == name) {
            Some(st) => st.id,
            None => p.add_para_style(ParaStyle {
                id: StyleId(0),
                name: name.clone(),
                based_on: None,
                next_style: None,
                para: ParaAttrs::default(),
                char: CharAttrs::default(),
            }),
        };
        if let Some(s) = p.story_mut(story) {
            let at = tag.start;
            let _ = s.delete(tag);
            let _ = s.set_para_style(at..at, Some(id));
        }
    }
}

/// "Convert quotes": typographer's quotes, and `--` to an em dash.
fn convert_quotes(s: &mut Story) {
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    let b = s.text.as_bytes();
    let mut prev: Option<char> = None;
    let mut i = 0;
    while i < b.len() {
        let c = s.text[i..].chars().next().unwrap_or(' ');
        let open = prev.is_none_or(|p| p.is_whitespace() || "([{“‘—–-".contains(p));
        match c {
            '"' => edits.push((i, 1, if open { "“" } else { "”" })),
            '\'' => edits.push((i, 1, if open { "‘" } else { "’" })),
            '-' if b.get(i + 1) == Some(&b'-') => {
                edits.push((i, 2, "—"));
                prev = Some('—');
                i += 2;
                continue;
            }
            _ => {}
        }
        prev = Some(c);
        i += c.len_utf8();
    }
    for (at, len, rep) in edits.into_iter().rev() {
        let _ = s.insert_text(at + len, rep);
        let _ = s.delete(at..at + len);
    }
}

/// Copies `story` of `src` into `dst` as a new story, carrying fonts,
/// colours and styles across by name. With `retain_format` off the text
/// arrives plain, as PageMaker does.
pub fn merge_story(
    dst: &mut Publication,
    src: &Publication,
    story: StoryId,
    retain_format: bool,
) -> StoryId {
    let Some(s) = src.story(story) else {
        return dst.add_story("");
    };
    let mut fonts: HashMap<FontId, FontId> = HashMap::new();
    let mut colors: HashMap<ColorId, ColorId> = HashMap::new();
    let mut paras: HashMap<StyleId, StyleId> = HashMap::new();
    let mut chars: HashMap<StyleId, StyleId> = HashMap::new();
    if retain_format {
        for f in &src.fonts {
            let id = dst.intern_font(&f.family, &f.style);
            if let Some(d) = dst.fonts.iter_mut().find(|x| x.id == id) {
                if d.legacy_encoding.is_none() {
                    d.legacy_encoding = f.legacy_encoding.clone();
                }
            }
            fonts.insert(f.id, id);
        }
        for c in &src.colors {
            let id = match dst.colors.iter().find(|x| x.name == c.name) {
                Some(x) => x.id,
                None => dst.add_color(c.clone()),
            };
            colors.insert(c.id, id);
        }
        for st in &src.para_styles {
            let id = match dst.para_styles.iter().find(|x| x.name == st.name) {
                Some(x) => x.id,
                None => {
                    let mut n = st.clone();
                    remap_char(&mut n.char, &fonts, &colors);
                    dst.add_para_style(n)
                }
            };
            paras.insert(st.id, id);
        }
        for st in &src.char_styles {
            let id = match dst.char_styles.iter().find(|x| x.name == st.name) {
                Some(x) => x.id,
                None => {
                    let mut n = st.clone();
                    remap_char(&mut n.char, &fonts, &colors);
                    dst.add_char_style(n)
                }
            };
            chars.insert(st.id, id);
        }
        // Parent and next-style links of the styles just added.
        for st in &src.para_styles {
            let Some(&new) = paras.get(&st.id) else {
                continue;
            };
            let based = st.based_on.and_then(|b| paras.get(&b).copied());
            let next = st.next_style.and_then(|b| paras.get(&b).copied());
            if let Some(d) = dst.para_styles.iter_mut().find(|x| x.id == new) {
                if d.based_on.is_none() {
                    d.based_on = based;
                }
                if d.next_style.is_none() {
                    d.next_style = next;
                }
            }
        }
    }
    let id = dst.add_story("");
    let mut n = s.clone();
    n.id = id;
    n.footnotes.clear();
    n.inline_items.clear();
    n.index_markers.clear();
    n.notes.clear();
    if retain_format {
        for r in &mut n.para_runs {
            r.style = r.style.and_then(|x| paras.get(&x).copied());
        }
        for r in &mut n.char_runs {
            r.style = r.style.and_then(|x| chars.get(&x).copied());
            remap_char(&mut r.overrides, &fonts, &colors);
        }
    } else {
        n.para_runs.clear();
        n.char_runs.clear();
    }
    if let Some(slot) = dst.stories.iter_mut().find(|x| x.id == id) {
        *slot = n;
    }
    id
}

fn remap_char(
    a: &mut CharAttrs,
    fonts: &HashMap<FontId, FontId>,
    colors: &HashMap<ColorId, ColorId>,
) {
    if let Some(Some(f)) = a.font {
        a.font = Some(fonts.get(&f).copied());
    }
    if let Some(c) = a.color {
        a.color = Some(colors.get(&c).copied().unwrap_or(Color::BLACK));
    }
}

/// "Replacing entire story": the placed text takes over `target`, which keeps
/// its id and text blocks.
pub fn replace_story(
    dst: &mut Publication,
    target: StoryId,
    src: &Publication,
    story: StoryId,
    retain: bool,
) {
    let tmp = merge_story(dst, src, story, retain);
    if let Some(pos) = dst.stories.iter().position(|s| s.id == tmp) {
        let mut n = dst.stories.remove(pos);
        if let Some(t) = dst.story_mut(target) {
            n.id = target;
            n.name = t.name.take();
            *t = n;
        }
    }
}

/// "Inserting text": the placed text goes in at `offset` of `target`.
/// Returns the inserted length.
pub fn insert_story(
    dst: &mut Publication,
    target: StoryId,
    offset: usize,
    src: &Publication,
    story: StoryId,
    retain: bool,
) -> usize {
    let tmp = merge_story(dst, src, story, retain);
    let Some(pos) = dst.stories.iter().position(|s| s.id == tmp) else {
        return 0;
    };
    let n = dst.stories.remove(pos);
    let Some(t) = dst.story_mut(target) else {
        return 0;
    };
    let at = offset.min(t.text.len());
    if t.insert_text(at, &n.text).is_err() {
        return 0;
    }
    if retain {
        for r in &n.char_runs {
            let range = at + r.start..at + r.end();
            if r.style.is_some() {
                let _ = t.set_char_style(range.clone(), r.style);
            }
            if !r.overrides.is_empty() {
                let _ = t.set_char_overrides(range, &r.overrides);
            }
        }
    }
    n.text.len()
}

// ---- Place: graphics -----------------------------------------------------------------

/// A graphic read for placing.
#[derive(Clone)]
pub struct PlacedGraphic {
    pub name: String,
    pub link: String,
    pub media_type: String,
    pub format: String,
    pub data: Vec<u8>,
    pub px: (u32, u32),
    /// Resolution in pixels per inch; sets the "actual size" PageMaker places at.
    pub dpi: (f64, f64),
}

impl PlacedGraphic {
    /// Size in points at the image's own resolution.
    pub fn actual_size(&self) -> (f64, f64) {
        (
            f64::from(self.px.0) * 72.0 / self.dpi.0,
            f64::from(self.px.1) * 72.0 / self.dpi.1,
        )
    }
}

pub fn read_place_graphic(path: &Path) -> Result<PlacedGraphic, String> {
    let data =
        std::fs::read(path).map_err(|e| format!("Cannot place “{}”: {e}", file_name(path)))?;
    let fmt = image::guess_format(&data).map_err(|_| {
        format!(
            "“{}” is not a graphic PageMaker can place.",
            file_name(path)
        )
    })?;
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&data), fmt)
        .into_dimensions()
        .map_err(|e| format!("Cannot read “{}”: {e}", file_name(path)))?;
    let dpi = image_dpi(&data).unwrap_or((72.0, 72.0));
    let (format, media) = match fmt {
        image::ImageFormat::Png => ("png", "image/png"),
        image::ImageFormat::Jpeg => ("jpeg", "image/jpeg"),
        image::ImageFormat::Tiff => ("tiff", "image/tiff"),
        image::ImageFormat::Gif => ("gif", "image/gif"),
        image::ImageFormat::Bmp => ("bmp", "image/bmp"),
        _ => ("image", "application/octet-stream"),
    };
    Ok(PlacedGraphic {
        name: file_name(path),
        link: path.display().to_string(),
        media_type: media.into(),
        format: format.into(),
        data,
        px: (w, h),
        dpi,
    })
}

/// Resolution stored in a JPEG (JFIF), PNG (pHYs) or TIFF header.
fn image_dpi(d: &[u8]) -> Option<(f64, f64)> {
    let ok = |v: f64| (10.0..=10_000.0).contains(&v).then_some(v);
    if d.starts_with(&[0xFF, 0xD8]) {
        let i = d.windows(5).take(64).position(|w| w == b"JFIF\0")?;
        let unit = *d.get(i + 7)?;
        let x = f64::from(u16::from_be_bytes([*d.get(i + 8)?, *d.get(i + 9)?]));
        let y = f64::from(u16::from_be_bytes([*d.get(i + 10)?, *d.get(i + 11)?]));
        return match unit {
            1 => Some((ok(x)?, ok(y)?)),
            2 => Some((ok(x * 2.54)?, ok(y * 2.54)?)),
            _ => None,
        };
    }
    if d.starts_with(b"\x89PNG") {
        let i = d.windows(4).position(|w| w == b"pHYs")?;
        let x = f64::from(u32::from_be_bytes(d.get(i + 4..i + 8)?.try_into().ok()?));
        let y = f64::from(u32::from_be_bytes(d.get(i + 8..i + 12)?.try_into().ok()?));
        return (*d.get(i + 12)? == 1).then(|| Some((ok(x * 0.0254)?, ok(y * 0.0254)?)))?;
    }
    if d.starts_with(b"II*\0") || d.starts_with(b"MM\0*") {
        let le = d[0] == b'I';
        let u16_at = |o: usize| -> Option<u16> {
            let b = [*d.get(o)?, *d.get(o + 1)?];
            Some(if le {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            })
        };
        let u32_at = |o: usize| -> Option<u32> {
            let b: [u8; 4] = d.get(o..o + 4)?.try_into().ok()?;
            Some(if le {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            })
        };
        let ifd = u32_at(4)? as usize;
        let n = u16_at(ifd)? as usize;
        let (mut x, mut y, mut unit) = (None, None, 2u16);
        for k in 0..n.min(64) {
            let e = ifd + 2 + k * 12;
            let tag = u16_at(e)?;
            let rational = |e: usize| -> Option<f64> {
                let off = u32_at(e + 8)? as usize;
                let (a, b) = (u32_at(off)?, u32_at(off + 4)?);
                (b != 0).then(|| f64::from(a) / f64::from(b))
            };
            match tag {
                282 => x = rational(e),
                283 => y = rational(e),
                296 => unit = u16_at(e + 8)?,
                _ => {}
            }
        }
        let k = if unit == 3 { 2.54 } else { 1.0 };
        return Some((ok(x? * k)?, ok(y.or(x)? * k)?));
    }
    None
}

/// Adds the graphic's bytes to the publication and returns the reference
/// that draws it at `bounds`.
pub fn embed_graphic(publ: &mut Publication, g: &PlacedGraphic, bounds: Rect) -> ImageRef {
    let id: ImageId = publ.alloc_id();
    publ.images.push(ImageAsset {
        id,
        name: g.name.clone(),
        media_type: g.media_type.clone(),
        data: g.data.clone(),
    });
    ImageRef {
        image: Some(id),
        link: Some(g.link.clone()),
        format: g.format.clone(),
        pixel_width: g.px.0,
        pixel_height: g.px.1,
        content_bounds: bounds,
    }
}

// ---- Export --------------------------------------------------------------------------

/// Options from the Export Adobe PDF dialog.
#[derive(Clone, Debug)]
pub struct PdfSettings {
    /// `None` = all pages, else 1-based page numbers.
    pub pages: Option<Vec<u32>>,
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub include_non_printing: bool,
    pub compress: bool,
    pub subset_fonts: bool,
}

/// Parses a PageMaker page range such as `1-3, 5, 8-`.
pub fn parse_ranges(s: &str, last: u32) -> Result<Vec<u32>, String> {
    let mut out = Vec::new();
    for part in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (part, part),
        };
        let a: u32 = if a.is_empty() {
            1
        } else {
            a.parse()
                .map_err(|_| format!("“{part}” is not a page range"))?
        };
        let b: u32 = if b.is_empty() {
            last
        } else {
            b.parse()
                .map_err(|_| format!("“{part}” is not a page range"))?
        };
        if a == 0 || a > b {
            return Err(format!("“{part}” is not a page range"));
        }
        out.extend(a..=b.min(last));
    }
    if out.is_empty() {
        return Err("No pages in that range".into());
    }
    out.dedup();
    Ok(out)
}

pub fn export_pdf(
    publ: &Publication,
    path: &Path,
    fonts: &FontSystem,
    s: &PdfSettings,
) -> Result<usize, String> {
    let lo = LayoutOptions {
        include_non_printing: s.include_non_printing,
        ..LayoutOptions::print()
    };
    let all = layout_publication(publ, fonts, &lo).map_err(|e| e.to_string())?;
    let pages: Vec<_> = all
        .into_iter()
        .zip(&publ.pages)
        .filter(|(_, pg)| s.pages.as_ref().is_none_or(|v| v.contains(&pg.number)))
        .map(|(dl, _)| dl)
        .collect();
    if pages.is_empty() {
        return Err("No pages to export".into());
    }
    let nonempty = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_string());
    let opts = puta_render::PdfOptions {
        title: nonempty(&s.title),
        author: nonempty(&s.author),
        subset_fonts: s.subset_fonts,
        compress: s.compress,
        ..Default::default()
    };
    let bytes = puta_render::write_pdf(&pages, &opts).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(pages.len())
}

pub fn export_html(publ: &Publication, path: &Path) -> Result<(), String> {
    std::fs::write(path, puta_convert::export::export_html(publ)).map_err(|e| e.to_string())
}

pub fn export_idml(publ: &Publication, path: &Path) -> Result<(), String> {
    puta_convert::export::export_idml(publ, path).map_err(|e| e.to_string())
}

/// File ▸ Export ▸ Text: one story, or the whole publication in reading
/// order, as plain text or PageMaker tagged text.
pub fn export_text(
    publ: &Publication,
    story: Option<StoryId>,
    tagged: bool,
    path: &Path,
) -> Result<(), String> {
    let body = match story {
        Some(id) => {
            let mut one = publ.clone();
            one.stories.retain(|s| s.id == id);
            for pg in &mut one.pages {
                pg.items
                    .retain(|it| it.text_block().is_some_and(|t| t.story == id));
            }
            if tagged {
                puta_convert::export::export_tagged_text(&one)
            } else {
                one.story(id).map(|s| s.text.clone()).unwrap_or_default()
            }
        }
        None if tagged => puta_convert::export::export_tagged_text(publ),
        None => puta_convert::export::export_txt(publ),
    };
    std::fs::write(path, body).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_dashes() {
        let mut s = Story::with_text(StoryId(1), "He said \"it's here\" -- 'yes'.");
        convert_quotes(&mut s);
        assert_eq!(s.text, "He said “it’s here” — ‘yes’.");
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_ranges("1-3, 5", 9).unwrap(), vec![1, 2, 3, 5]);
        assert_eq!(parse_ranges("8-", 9).unwrap(), vec![8, 9]);
        assert!(parse_ranges("4-2", 9).is_err());
    }

    #[test]
    fn style_tags() {
        let mut p = Publication::default();
        let id = p.add_story("<Headline>Title\nBody\n<Caption>Note");
        read_style_tags(&mut p, id);
        let s = p.story(id).unwrap();
        assert_eq!(s.text, "Title\nBody\nNote");
        let head = p
            .para_styles
            .iter()
            .find(|x| x.name == "Headline")
            .unwrap()
            .id;
        assert_eq!(s.para_run_at(0).and_then(|r| r.style), Some(head));
    }

    #[test]
    fn merge_keeps_styles_by_name() {
        let mut src = Publication::default();
        let st = src.add_para_style(ParaStyle {
            id: StyleId(0),
            name: "Body text".into(),
            based_on: None,
            next_style: None,
            para: ParaAttrs::default(),
            char: CharAttrs::default(),
        });
        let sid = src.add_story("ಕನ್ನಡ ಪಠ್ಯ");
        src.story_mut(sid)
            .unwrap()
            .set_para_style(0..0, Some(st))
            .unwrap();
        let mut dst = Publication::default();
        let existing = dst.add_para_style(ParaStyle {
            id: StyleId(0),
            name: "Body text".into(),
            based_on: None,
            next_style: None,
            para: ParaAttrs::default(),
            char: CharAttrs::default(),
        });
        let n = merge_story(&mut dst, &src, sid, true);
        let s = dst.story(n).unwrap();
        assert_eq!(s.text, "ಕನ್ನಡ ಪಠ್ಯ");
        assert_eq!(s.para_run_at(0).and_then(|r| r.style), Some(existing));
        assert_eq!(dst.para_styles.len(), 1);
    }

    #[test]
    fn jfif_dpi() {
        let mut d = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        d.extend_from_slice(b"JFIF\0\x01\x01\x01\x01\x2C\x01\x2C");
        assert_eq!(image_dpi(&d), Some((300.0, 300.0)));
    }
}
