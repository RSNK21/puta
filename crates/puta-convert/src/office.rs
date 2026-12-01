//! Word-processor text ([`ImportedText`] from DOCX/RTF/Tagged Text/TXT) ->
//! [`Publication`] with one story, autoflowed onto pages like PageMaker's
//! "Place" with autoflow on.

use std::collections::HashMap;
use std::path::Path;

use puta_core::document::{
    Alignment, Case, CharAttrs, CharStyle, Color, ColorId, ColorKind, ColorValue, Leading,
    PageSetup, ParaAttrs, ParaStyle, Position, Run, StyleId, TabAlign, TabStop, Tracking,
};
use puta_core::Publication;
use puta_office as office;
use puta_office::{CharProps, ImportedText, ParaProps, StyleKind};

use crate::error::Result;

/// Reads a DOCX/RTF/Tagged Text/TXT file into an unplaced publication (one
/// story, no pages); see [`crate::layout::place_unplaced_stories`].
pub fn read_office(path: impl AsRef<Path>) -> Result<Publication> {
    let path = path.as_ref();
    let imported = office::import(path)?;
    let mut p = imported_to_publication(&imported, PageSetup::default());
    p.metadata.source_file = path.file_name().map(|n| n.to_string_lossy().into_owned());
    p.title = path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(p)
}

struct Cx<'a> {
    p: &'a mut Publication,
    colours: HashMap<[u8; 3], ColorId>,
}

impl Cx<'_> {
    fn colour(&mut self, c: &office::Color) -> Option<ColorId> {
        let rgb = c.rgb?;
        if rgb == [0, 0, 0] {
            return Some(Color::BLACK);
        }
        if let Some(id) = self.colours.get(&rgb) {
            return Some(*id);
        }
        let name = c
            .name
            .clone()
            .unwrap_or_else(|| format!("R={} G={} B={}", rgb[0], rgb[1], rgb[2]));
        let id = self.p.add_color(Color {
            id: ColorId(0),
            name,
            kind: ColorKind::Process,
            value: ColorValue::Rgb {
                r: f64::from(rgb[0]) / 255.0,
                g: f64::from(rgb[1]) / 255.0,
                b: f64::from(rgb[2]) / 255.0,
            },
            overprint: false,
            library: None,
        });
        self.colours.insert(rgb, id);
        Some(id)
    }

    fn font(&mut self, name: &str) -> puta_core::document::FontId {
        let id = self.p.intern_font(name, "Regular");
        if let Some(f) = self.p.fonts.iter_mut().find(|f| f.id == id) {
            if f.legacy_encoding.is_none() {
                f.legacy_encoding =
                    puta_legacy_fonts::detect_encoding(name).map(|e| e.id.to_string());
            }
        }
        id
    }

    fn char_props(&mut self, c: &CharProps) -> CharAttrs {
        let size = c.size;
        CharAttrs {
            font: c.font_name.as_deref().map(|n| Some(self.font(n))),
            size,
            leading: c.leading.map(Leading::Fixed),
            bold: c.bold,
            italic: c.italic,
            underline: c.underline,
            strikethrough: c.strike,
            case: match (c.all_caps, c.small_caps) {
                (Some(true), _) => Some(Case::AllCaps),
                (_, Some(true)) => Some(Case::SmallCaps),
                (Some(false), _) | (_, Some(false)) => Some(Case::Normal),
                _ => None,
            },
            position: match (c.superscript, c.subscript) {
                (Some(true), _) => Some(Position::Superscript),
                (_, Some(true)) => Some(Position::Subscript),
                _ => None,
            },
            color: c.color.as_ref().and_then(|x| self.colour(x)),
            tracking: c.tracking.map(|t| tracking(t, size.unwrap_or(12.0))),
            kerning: c.kern.map(|k| k * 1000.0),
            baseline_shift: c.baseline_shift,
            language: c.language.clone().map(Some),
            ..CharAttrs::default()
        }
    }

    fn run(&mut self, r: &office::Run, text: &str) -> CharAttrs {
        // Unicode Indic text often sits in a Latin `w:ascii` font with the
        // real face in the complex-script slot.
        let complex = text.chars().any(|c| u32::from(c) >= 0x0900);
        let name = match (&r.font_name, &r.complex_font) {
            (Some(f), Some(cs))
                if complex && r.raw_bytes.is_none() && !office::is_legacy_font(f) =>
            {
                Some(cs.clone())
            }
            (Some(f), _) => Some(f.clone()),
            (None, cs) => cs.clone(),
        };
        let size = r.size;
        CharAttrs {
            font: name.as_deref().map(|n| Some(self.font(n))),
            size,
            leading: r.leading.map(Leading::Fixed),
            bold: Some(r.bold),
            italic: Some(r.italic),
            underline: Some(r.underline),
            strikethrough: Some(r.strike),
            case: Some(if r.all_caps {
                Case::AllCaps
            } else if r.small_caps {
                Case::SmallCaps
            } else {
                Case::Normal
            }),
            position: Some(if r.superscript {
                Position::Superscript
            } else if r.subscript {
                Position::Subscript
            } else {
                Position::Normal
            }),
            color: r.color.as_ref().and_then(|x| self.colour(x)),
            tracking: r.tracking.map(|t| tracking(t, size.unwrap_or(12.0))),
            kerning: r.kern.map(|k| k * 1000.0),
            baseline_shift: r.baseline_shift,
            language: r.language.clone().map(Some),
            ..CharAttrs::default()
        }
    }
}

fn tracking(t: office::Tracking, size: f64) -> Tracking {
    match t {
        office::Tracking::EmThousandths(v) => Tracking::Custom(v),
        office::Tracking::Points(pt) if size > 0.0 => Tracking::Custom(pt / size * 1000.0),
        office::Tracking::Points(_) => Tracking::NoTrack,
        office::Tracking::Level(l) => match l {
            i8::MIN..=-2 => Tracking::VeryTight,
            -1 => Tracking::Tight,
            0 => Tracking::Normal,
            1 => Tracking::Loose,
            _ => Tracking::VeryLoose,
        },
    }
}

/// Paragraph attributes plus a fixed leading for exact/at-least spacing.
fn para_props(pp: &ParaProps) -> (ParaAttrs, Option<f64>) {
    let mut fixed = None;
    let auto = match pp.line_spacing {
        Some(office::LineSpacing::Multiple(m)) => Some(120.0 * m),
        Some(office::LineSpacing::Exact(v)) | Some(office::LineSpacing::AtLeast(v)) => {
            fixed = Some(v);
            None
        }
        None => None,
    };
    let attrs = ParaAttrs {
        alignment: pp.alignment.map(|a| match a {
            office::Alignment::Left => Alignment::Left,
            office::Alignment::Center => Alignment::Center,
            office::Alignment::Right => Alignment::Right,
            office::Alignment::Justify => Alignment::Justify,
            office::Alignment::ForceJustify => Alignment::ForceJustify,
        }),
        left_indent: pp.left_indent,
        right_indent: pp.right_indent,
        first_indent: pp.first_line_indent,
        space_before: pp.space_before,
        space_after: pp.space_after,
        auto_leading_pct: auto,
        tabs: (!pp.tabs.is_empty()).then(|| {
            pp.tabs
                .iter()
                .filter(|t| t.kind != office::TabKind::Bar)
                .map(|t| TabStop {
                    position: t.position,
                    align: match t.kind {
                        office::TabKind::Left | office::TabKind::Bar => TabAlign::Left,
                        office::TabKind::Center => TabAlign::Center,
                        office::TabKind::Right => TabAlign::Right,
                        office::TabKind::Decimal => TabAlign::Decimal,
                    },
                    leader: t.leader.map(String::from).unwrap_or_default(),
                })
                .collect()
        }),
        keep_with_next: pp.keep_with_next.map(u8::from),
        keep_together: pp.keep_together,
        widow_control: pp.widow_control.map(|w| if w { 2 } else { 0 }),
        orphan_control: pp.widow_control.map(|w| if w { 2 } else { 0 }),
        page_break_before: pp.page_break_before,
        column_break_before: pp.column_break_before,
        include_in_toc: pp.outline_level.map(|_| true),
        ..ParaAttrs::default()
    };
    (attrs, fixed)
}

/// Maps imported text to a publication with one unplaced story. Tables become
/// tab-separated rows; footnotes are appended at the end of the story.
pub fn imported_to_publication(t: &ImportedText, setup: PageSetup) -> Publication {
    let mut p = Publication::new(setup);
    p.metadata.source_format = Some(format!("{:?}", t.format));
    p.metadata.import_warnings = t.warnings.clone();
    if let Some(n) = &t.encoding_note {
        p.metadata.import_warnings.push(n.clone());
    }
    let mut cx = Cx {
        p: &mut p,
        colours: HashMap::new(),
    };

    // Styles (two passes so `based_on`/`next` can refer forward).
    let mut para_ids: HashMap<String, StyleId> = HashMap::new();
    let mut char_ids: HashMap<String, StyleId> = HashMap::new();
    for s in &t.styles {
        match s.kind {
            StyleKind::Paragraph => {
                let (para, fixed) = para_props(&s.para);
                let mut ch = cx.char_props(&s.chars);
                if let Some(f) = fixed {
                    ch.leading = Some(Leading::Fixed(f));
                }
                let id = cx.p.add_para_style(ParaStyle {
                    id: StyleId(0),
                    name: s.name.clone(),
                    based_on: None,
                    next_style: None,
                    para,
                    char: ch,
                });
                para_ids.insert(s.name.clone(), id);
                para_ids.entry(s.id.clone()).or_insert(id);
            }
            StyleKind::Character => {
                let ch = cx.char_props(&s.chars);
                let id = cx.p.add_char_style(CharStyle {
                    id: StyleId(0),
                    name: s.name.clone(),
                    based_on: None,
                    char: ch,
                });
                char_ids.insert(s.name.clone(), id);
                char_ids.entry(s.id.clone()).or_insert(id);
            }
            StyleKind::Table | StyleKind::Numbering => {}
        }
    }
    for s in &t.styles {
        let lookup = |m: &HashMap<String, StyleId>, n: &Option<String>| {
            n.as_ref().and_then(|n| m.get(n).copied())
        };
        match s.kind {
            StyleKind::Paragraph => {
                let (Some(id), based, next) = (
                    para_ids.get(&s.name).copied(),
                    lookup(&para_ids, &s.based_on),
                    lookup(&para_ids, &s.next),
                ) else {
                    continue;
                };
                if let Some(st) = cx.p.para_styles.iter_mut().find(|x| x.id == id) {
                    st.based_on = based.filter(|b| *b != id);
                    st.next_style = next;
                }
            }
            StyleKind::Character => {
                let (Some(id), based) = (
                    char_ids.get(&s.name).copied(),
                    lookup(&char_ids, &s.based_on),
                ) else {
                    continue;
                };
                if let Some(st) = cx.p.char_styles.iter_mut().find(|x| x.id == id) {
                    st.based_on = based.filter(|b| *b != id);
                }
            }
            _ => {}
        }
    }

    // Flatten tables and footnotes into paragraphs.
    let mut paras: Vec<office::Paragraph> = Vec::new();
    for para in &t.paragraphs {
        match para.table.and_then(|i| t.tables.get(i)) {
            Some(table) => {
                for row in &table.rows {
                    let mut text = String::new();
                    let mut runs = Vec::new();
                    for (ci, cell) in row.cells.iter().enumerate() {
                        if ci > 0 {
                            text.push('\t');
                        }
                        for (k, cp) in cell.paragraphs.iter().enumerate() {
                            if k > 0 {
                                text.push(' ');
                            }
                            let base = text.len();
                            text.push_str(&cp.text);
                            runs.extend(cp.runs.iter().map(|r| office::Run {
                                start: r.start + base,
                                ..r.clone()
                            }));
                        }
                    }
                    paras.push(office::Paragraph {
                        text,
                        style_name: para.style_name.clone(),
                        runs,
                        ..office::Paragraph::default()
                    });
                }
            }
            None => paras.push(para.clone()),
        }
        if !para.images.is_empty() {
            cx.p.metadata
                .import_warnings
                .push(format!("{} inline image(s) not placed", para.images.len()));
        }
    }
    for f in &t.footnotes {
        for (k, fp) in f.paragraphs.iter().enumerate() {
            let mut q = fp.clone();
            if k == 0 {
                let prefix = format!("{}\t", f.mark);
                q.text.insert_str(0, &prefix);
                for r in &mut q.runs {
                    r.start += prefix.len();
                }
            }
            paras.push(q);
        }
    }
    for img in &t.images {
        let id = cx.p.alloc_id();
        cx.p.images.push(puta_core::document::ImageAsset {
            id,
            name: img.name.clone().unwrap_or_else(|| format!("image{id}")),
            media_type: img.mime.clone(),
            data: img.data.clone(),
        });
    }

    let mut text = String::new();
    let mut char_runs: Vec<Run<CharAttrs>> = Vec::new();
    let mut para_runs: Vec<Run<ParaAttrs>> = Vec::new();
    let n = paras.len();
    for (i, para) in paras.iter().enumerate() {
        let base = text.len();
        // Normalise characters that would break paragraph structure.
        let body: String = para
            .text
            .chars()
            .map(|c| match c {
                '\n' | '\r' => '\u{2028}',
                c => c,
            })
            .collect();
        text.push_str(&body);
        if i + 1 < n {
            text.push('\n');
        }
        let end = text.len();
        let (pa, fixed) = para_props(&para.para);
        if end > base || i + 1 == n {
            para_runs.push(Run {
                start: base,
                len: end - base,
                style: para
                    .style_name
                    .as_ref()
                    .and_then(|s| para_ids.get(s).copied()),
                overrides: pa,
            });
        }
        let mut last = base;
        for r in &para.runs {
            let (s, e) = (base + r.start, base + r.start + r.len);
            if s < last
                || e > base + body.len()
                || !text.is_char_boundary(s)
                || !text.is_char_boundary(e)
                || e <= s
            {
                continue;
            }
            last = e;
            let mut attrs = cx.run(r, &text[s..e]);
            if let (Some(f), None) = (fixed, attrs.leading) {
                attrs.leading = Some(Leading::Fixed(f));
            }
            char_runs.push(Run {
                start: s,
                len: e - s,
                style: None,
                overrides: attrs,
            });
        }
    }
    let sid = p.add_story(text);
    if let Some(s) = p.story_mut(sid) {
        s.char_runs = char_runs;
        s.para_runs = para_runs;
    }
    p
}
