//! Output: PDF, IDML, HTML, PageMaker Tagged Text and plain text.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use puta_core::document::{
    Alignment, Case, CharFormat, ColorKind, Item, ParaFormat, Position, StoryId, INLINE_ANCHOR,
    LINE_BREAK, PAGE_NUMBER,
};
use puta_core::Publication;
use puta_render::{write_pdf, PdfOptions};
use puta_text::FontSystem;

use crate::error::{ConvertError, Result};
use crate::layout::{layout_publication, LayoutOptions};

/// Output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    /// Native `.puta`.
    Puta,
    /// PDF.
    Pdf,
    /// IDML.
    Idml,
    /// HTML.
    Html,
    /// PageMaker Tagged Text.
    TaggedText,
    /// Plain UTF-8 text.
    Text,
}

impl OutputFormat {
    /// From a file extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        Some(match ext.as_str() {
            "puta" => Self::Puta,
            "pdf" => Self::Pdf,
            "idml" => Self::Idml,
            "html" | "htm" | "xhtml" => Self::Html,
            "tag" | "pmtag" | "ttx" => Self::TaggedText,
            "txt" | "text" => Self::Text,
            _ => return None,
        })
    }
}

/// PDF export options.
#[derive(Debug, Clone, Default)]
pub struct PdfExportOptions {
    /// Renderer options; title/author default to the publication's.
    pub pdf: PdfOptions,
    /// Include non-printing items.
    pub include_non_printing: bool,
}

/// Lays out and writes the publication as PDF bytes.
pub fn pdf_bytes(p: &Publication, fonts: &FontSystem, opts: &PdfExportOptions) -> Result<Vec<u8>> {
    let lo = LayoutOptions {
        include_non_printing: opts.include_non_printing,
        ..LayoutOptions::print()
    };
    let pages = layout_publication(p, fonts, &lo)?;
    if pages.is_empty() {
        return Err(ConvertError::Invalid("publication has no pages".into()));
    }
    let mut po = opts.pdf.clone();
    if po.title.is_none() && !p.title.is_empty() {
        po.title = Some(p.title.clone());
    }
    if po.author.is_none() && !p.metadata.author.is_empty() {
        po.author = Some(p.metadata.author.clone());
    }
    Ok(write_pdf(&pages, &po)?)
}

/// Writes a PDF file.
pub fn export_pdf(
    p: &Publication,
    path: impl AsRef<Path>,
    fonts: &FontSystem,
    opts: &PdfExportOptions,
) -> Result<()> {
    std::fs::write(path, pdf_bytes(p, fonts, opts)?)?;
    Ok(())
}

/// Writes an IDML package.
pub fn export_idml(p: &Publication, path: impl AsRef<Path>) -> Result<()> {
    crate::indesign::write_idml(p, path)
}

/// Stories in reading order: by first text block on document pages, then the rest.
pub fn reading_order(p: &Publication) -> Vec<StoryId> {
    let mut out: Vec<StoryId> = Vec::new();
    for pg in &p.pages {
        let mut items: Vec<&Item> = Vec::new();
        for i in &pg.items {
            i.walk(&mut |x| items.push(x));
        }
        items.sort_by(|a, b| {
            (a.bounds.y, a.bounds.x)
                .partial_cmp(&(b.bounds.y, b.bounds.x))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for i in items {
            if let Some(tb) = i.text_block() {
                if !out.contains(&tb.story) {
                    out.push(tb.story);
                }
            }
        }
    }
    let footnotes: Vec<StoryId> = p
        .stories
        .iter()
        .flat_map(|s| s.footnotes.iter().map(|f| f.story))
        .collect();
    for s in &p.stories {
        if !out.contains(&s.id) && !footnotes.contains(&s.id) {
            out.push(s.id);
        }
    }
    out
}

fn clean_char(c: char) -> Option<char> {
    match c {
        INLINE_ANCHOR => None,
        PAGE_NUMBER => Some('#'),
        c => Some(c),
    }
}

/// Plain text: stories in reading order separated by blank lines.
pub fn export_txt(p: &Publication) -> String {
    let mut out = String::new();
    for sid in reading_order(p) {
        let Some(s) = p.story(sid) else { continue };
        if s.text.trim().is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.extend(s.text.chars().filter_map(clean_char).map(|c| {
            if c == LINE_BREAK {
                '\n'
            } else {
                c
            }
        }));
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn html_escape(s: &str, out: &mut String) {
    for c in s.chars().filter_map(clean_char) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            LINE_BREAK => out.push_str("<br>"),
            '\t' => out.push_str("&emsp;"),
            c => out.push(c),
        }
    }
}

fn css_ident(s: &str) -> String {
    let mut o: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    o.truncate(40);
    o
}

fn css_colour(p: &Publication, id: puta_core::document::ColorId, tint: f64) -> Option<String> {
    let c = p.color(id)?;
    if matches!(c.kind, ColorKind::None | ColorKind::Paper)
        || id == puta_core::document::Color::BLACK && tint >= 100.0
    {
        return None;
    }
    let paint = crate::layout::paint_for(p, c, tint, 0)?;
    let [r, g, b] = paint.to_rgb();
    let h = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!("#{:02x}{:02x}{:02x}", h(r), h(g), h(b)))
}

fn char_css(p: &Publication, f: &CharFormat) -> String {
    let mut css = String::new();
    if let Some(font) = f.font.and_then(|id| p.font(id)) {
        let _ = write!(css, "font-family:\"{}\";", font.family.replace('"', ""));
    }
    let _ = write!(css, "font-size:{}pt;", f.size);
    if f.bold {
        css.push_str("font-weight:bold;");
    }
    if f.italic {
        css.push_str("font-style:italic;");
    }
    match (f.underline, f.strikethrough) {
        (true, true) => css.push_str("text-decoration:underline line-through;"),
        (true, false) => css.push_str("text-decoration:underline;"),
        (false, true) => css.push_str("text-decoration:line-through;"),
        _ => {}
    }
    match f.case {
        Case::AllCaps => css.push_str("text-transform:uppercase;"),
        Case::SmallCaps => css.push_str("font-variant:small-caps;"),
        Case::Normal => {}
    }
    match f.position {
        Position::Superscript => css.push_str("vertical-align:super;font-size:smaller;"),
        Position::Subscript => css.push_str("vertical-align:sub;font-size:smaller;"),
        Position::Normal => {}
    }
    if let Some(c) = css_colour(p, f.color, f.tint) {
        let _ = write!(css, "color:{c};");
    }
    if (f.horizontal_scale - 100.0).abs() > 0.01 {
        let _ = write!(css, "font-stretch:{}%;", f.horizontal_scale);
    }
    css
}

fn para_css(f: &ParaFormat) -> String {
    let mut css = String::new();
    let align = match f.alignment {
        Alignment::Left => "left",
        Alignment::Right => "right",
        Alignment::Center => "center",
        Alignment::Justify | Alignment::ForceJustify => "justify",
    };
    let _ = write!(
        css,
        "text-align:{align};margin:{}pt {}pt {}pt {}pt;",
        f.space_before, f.right_indent, f.space_after, f.left_indent
    );
    if f.first_indent != 0.0 {
        let _ = write!(css, "text-indent:{}pt;", f.first_indent);
    }
    css
}

/// Simple semantic HTML: one `<article>` per story, `<p>` per paragraph with
/// paragraph styles as `p-*` classes and character formats as `c*` classes.
pub fn export_html(p: &Publication) -> String {
    let mut classes: HashMap<String, String> = HashMap::new();
    let mut para_classes: HashMap<String, String> = HashMap::new();
    let mut body = String::new();
    for sid in reading_order(p) {
        let Some(s) = p.story(sid) else { continue };
        if s.text.trim().is_empty() {
            continue;
        }
        let spans = p.char_spans(sid);
        body.push_str("<article>\n");
        for pr in s.paragraphs() {
            let pf = p.resolve_para_format(sid, pr.start);
            let style_name = s
                .para_run_at(pr.start)
                .and_then(|r| r.style)
                .and_then(|id| p.para_style(id))
                .map(|st| st.name.clone())
                .unwrap_or_else(|| "body".into());
            let pcss = para_css(&pf);
            let n = para_classes.len();
            let pclass = para_classes
                .entry(format!("{style_name}\u{0}{pcss}"))
                .or_insert_with(|| format!("p-{}-{n}", css_ident(&style_name)))
                .clone();
            let lang = pf
                .language
                .as_deref()
                .map(|l| format!(" lang=\"{l}\""))
                .unwrap_or_default();
            let _ = write!(body, "<p class=\"{pclass}\"{lang}>");
            let end = if s.text[pr.clone()].ends_with('\n') {
                pr.end - 1
            } else {
                pr.end
            };
            for (r, f) in spans
                .iter()
                .filter(|(r, _)| r.start < end && r.end > pr.start)
            {
                let (a, b) = (r.start.max(pr.start), r.end.min(end));
                if a >= b {
                    continue;
                }
                let css = char_css(p, f);
                let n = classes.len();
                let class = classes
                    .entry(css)
                    .or_insert_with(|| format!("c{n}"))
                    .clone();
                let lang = f
                    .language
                    .as_deref()
                    .map(|l| format!(" lang=\"{l}\""))
                    .unwrap_or_default();
                let _ = write!(body, "<span class=\"{class}\"{lang}>");
                html_escape(&s.text[a..b], &mut body);
                body.push_str("</span>");
            }
            body.push_str("</p>\n");
        }
        body.push_str("</article>\n");
    }
    let mut out =
        String::from("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>");
    html_escape(&p.title, &mut out);
    out.push_str("</title>\n<style>\n");
    let mut pc: Vec<(&String, &String)> = para_classes.iter().collect();
    pc.sort_by(|a, b| a.1.cmp(b.1));
    for (key, class) in pc {
        let css = key.split('\u{0}').nth(1).unwrap_or("");
        let _ = writeln!(out, "p.{class} {{{css}}}");
    }
    let mut cc: Vec<(&String, &String)> = classes.iter().collect();
    cc.sort_by(|a, b| a.1.cmp(b.1));
    for (css, class) in cc {
        let _ = writeln!(out, "span.{class} {{{css}}}");
    }
    out.push_str("</style>\n</head>\n<body>\n");
    out.push_str(&body);
    out.push_str("</body>\n</html>\n");
    out
}

fn tag_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' | '>' | '\\' | '@' => {
                out.push('\\');
                out.push(c);
            }
            INLINE_ANCHOR => {}
            PAGE_NUMBER => out.push_str("<\\d>"),
            LINE_BREAK => out.push_str("<\\#8232>"),
            '\u{2013}' => out.push_str("<\\->"),
            '\u{2014}' => out.push_str("<\\-->"),
            c if (c as u32) < 0x80 => out.push(c),
            c => match puta_legacy_fonts::cp1252::to_byte(c) {
                Some(b) => {
                    let _ = write!(out, "<\\#{b}>");
                }
                None => {
                    let _ = write!(out, "<\\#{}>", c as u32);
                }
            },
        }
    }
}

/// PageMaker Tagged Text (`<PMTags1.0 win>`), one paragraph per line with
/// `<@Style>` paragraph tags and font/size/style tags per run. Non-ASCII
/// characters are written as `<\#n>` codes so the file stays ASCII.
pub fn export_tagged_text(p: &Publication) -> String {
    let mut out = String::from("<PMTags1.0 win>");
    for sid in reading_order(p) {
        let Some(s) = p.story(sid) else { continue };
        let spans = p.char_spans(sid);
        for pr in s.paragraphs() {
            let style = s
                .para_run_at(pr.start)
                .and_then(|r| r.style)
                .and_then(|id| p.para_style(id))
                .map(|st| st.name.clone())
                .unwrap_or_else(|| "Body text".into());
            let _ = write!(out, "<@{}>", style.replace(['<', '>', ':'], ""));
            let end = if s.text[pr.clone()].ends_with('\n') {
                pr.end - 1
            } else {
                pr.end
            };
            for (r, f) in spans
                .iter()
                .filter(|(r, _)| r.start < end && r.end > pr.start)
            {
                let (a, b) = (r.start.max(pr.start), r.end.min(end));
                if a >= b {
                    continue;
                }
                if let Some(font) = f.font.and_then(|id| p.font(id)) {
                    let _ = write!(out, "<FONT \"{}\">", font.family.replace('"', ""));
                }
                let _ = write!(out, "<SIZE {}>", f.size);
                let toggles: Vec<&str> = [
                    (f.bold, "B"),
                    (f.italic, "I"),
                    (f.underline, "U"),
                    (f.strikethrough, "X"),
                ]
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, t)| *t)
                .collect();
                for t in &toggles {
                    let _ = write!(out, "<{t}>");
                }
                tag_text(&s.text[a..b], &mut out);
                for t in toggles.iter().rev() {
                    let _ = write!(out, "<{t}>");
                }
            }
            out.push_str("\r\n");
        }
    }
    out
}

/// Writes `p` to `path` in the format implied by the extension.
pub fn export_to_path(
    p: &Publication,
    path: impl AsRef<Path>,
    fonts: &FontSystem,
) -> Result<OutputFormat> {
    let path = path.as_ref();
    let fmt = OutputFormat::from_path(path).ok_or_else(|| {
        ConvertError::Unsupported(format!("unknown output extension: {}", path.display()))
    })?;
    match fmt {
        OutputFormat::Puta => p.save(path)?,
        OutputFormat::Pdf => export_pdf(p, path, fonts, &PdfExportOptions::default())?,
        OutputFormat::Idml => export_idml(p, path)?,
        OutputFormat::Html => std::fs::write(path, export_html(p))?,
        OutputFormat::TaggedText => std::fs::write(path, export_tagged_text(p))?,
        OutputFormat::Text => std::fs::write(path, export_txt(p))?,
    }
    Ok(fmt)
}
