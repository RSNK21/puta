//! "Smart open": converting legacy 8-bit Indic font runs to Unicode (like BV
//! Mudrana) and back for PageMaker-compatible output.
//!
//! Legacy text arrives as one `char` per byte (Windows-1252, or U+F0xx for
//! Word symbol runs) in a font whose name identifies the glyph layout. Each
//! such span is decoded with [`puta_legacy_fonts::decode`], re-fonted with a
//! Unicode family per script and re-sized so lines keep roughly their width.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use puta_core::document::{CharAttrs, CharFormat, StoryId, INLINE_ANCHOR, LINE_BREAK, PAGE_NUMBER};
use puta_core::Publication;
use puta_legacy_fonts::{self as lf, Encoding, Script};
use puta_text::FontSystem;

use crate::error::{ConvertError, Result};

/// Options for [`smart_open`].
#[derive(Debug, Clone)]
pub struct SmartOpenOptions {
    /// Unicode replacement family per script.
    pub fonts: HashMap<Script, String>,
    /// Convert the text; `false` only surveys.
    pub convert: bool,
    /// Resize converted runs to the suggested size.
    pub adjust_size: bool,
}

impl Default for SmartOpenOptions {
    fn default() -> Self {
        Self {
            fonts: lf::RunOptions::default().fonts,
            convert: true,
            adjust_size: true,
        }
    }
}

impl SmartOpenOptions {
    /// Replacement family for `script` (Noto Sans defaults).
    pub fn font_for(&self, script: Script) -> String {
        self.fonts.get(&script).cloned().unwrap_or_else(|| {
            match script {
                Script::Kannada => "Noto Sans Kannada",
                Script::Telugu => "Noto Sans Telugu",
                Script::Devanagari => "Noto Sans Devanagari",
                Script::Latin => "Noto Serif",
            }
            .to_string()
        })
    }
}

/// One legacy font found in a publication.
#[derive(Debug, Clone, PartialEq)]
pub struct LegacyFontReport {
    /// Font name as used in the document.
    pub legacy_name: String,
    /// Encoding id (`nudi`, `anu7`, …).
    pub encoding: String,
    /// Script of the decoded text.
    pub script: Script,
    /// Number of text spans in this font.
    pub runs: usize,
    /// Number of legacy characters (bytes).
    pub chars: usize,
    /// Unicode replacement family.
    pub suggested_font: String,
    /// New size / old size (1.0 = unchanged).
    pub suggested_size_ratio: f64,
    /// Whether the ratio was measured with real fonts (else estimated from
    /// average advances).
    pub measured: bool,
}

/// A legacy byte that the encoding table does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCode {
    /// Font name.
    pub font: String,
    /// The byte.
    pub code: u8,
    /// Occurrences.
    pub count: usize,
}

/// Result of [`smart_open`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SmartOpenReport {
    /// Legacy fonts, by name.
    pub fonts: Vec<LegacyFontReport>,
    /// Undecodable bytes.
    pub unknown_codes: Vec<UnknownCode>,
    /// Fonts used that are not legacy (family names).
    pub unicode_fonts: Vec<String>,
    /// Whether text was converted.
    pub converted: bool,
}

impl SmartOpenReport {
    /// Whether any legacy font was found.
    pub fn has_legacy(&self) -> bool {
        !self.fonts.is_empty()
    }
}

fn is_separator(c: char) -> bool {
    matches!(c, '\n' | '\t' | '\r') || c == LINE_BREAK || c == INLINE_ANCHOR || c == PAGE_NUMBER
}

/// Splits `text` into (range, is_payload) pieces at separators.
fn pieces(text: &str) -> Vec<(Range<usize>, bool)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if is_separator(c) {
            if i > start {
                out.push((start..i, true));
            }
            out.push((i..i + c.len_utf8(), false));
            start = i + c.len_utf8();
        }
    }
    if start < text.len() {
        out.push((start..text.len(), true));
    }
    out
}

/// Legacy-font characters back to their byte codes; characters with no byte
/// are returned as `Err` pieces to be copied verbatim.
fn to_bytes(text: &str) -> Vec<std::result::Result<Vec<u8>, char>> {
    let mut out: Vec<std::result::Result<Vec<u8>, char>> = Vec::new();
    for c in text.chars() {
        match puta_office::legacy_byte_for_char(c) {
            Some(b) => match out.last_mut() {
                Some(Ok(v)) => v.push(b),
                _ => out.push(Ok(vec![b])),
            },
            None => out.push(Err(c)),
        }
    }
    out
}

/// A replaced region: old range -> new range.
#[derive(Debug, Clone, Copy)]
struct Seg {
    old: (usize, usize),
    new: (usize, usize),
}

/// Maps an old byte offset through replaced segments (sorted, disjoint).
fn remap(segs: &[Seg], old: usize) -> usize {
    let mut delta: isize = 0;
    for s in segs {
        if old < s.old.0 {
            break;
        }
        if old == s.old.0 {
            return s.new.0;
        }
        if old < s.old.1 {
            return s.new.0;
        }
        delta = s.new.1 as isize - s.old.1 as isize;
        if old == s.old.1 {
            return s.new.1;
        }
    }
    (old as isize + delta).max(0) as usize
}

/// Rewrites a story's text, keeping formatting runs and anchors aligned.
fn rewrite_story(p: &mut Publication, story: StoryId, text: String, segs: &[Seg]) {
    let Some(s) = p.story_mut(story) else {
        return;
    };
    s.text = text;
    let fix_runs = |starts: &mut dyn Iterator<Item = (&mut usize, &mut usize)>| {
        for (start, len) in starts {
            let (a, b) = (remap(segs, *start), remap(segs, *start + *len));
            *start = a;
            *len = b.saturating_sub(a);
        }
    };
    fix_runs(&mut s.char_runs.iter_mut().map(|r| (&mut r.start, &mut r.len)));
    fix_runs(&mut s.para_runs.iter_mut().map(|r| (&mut r.start, &mut r.len)));
    s.char_runs.retain(|r| r.len > 0);
    s.para_runs.retain(|r| r.len > 0);
    for f in &mut s.footnotes {
        f.anchor = remap(segs, f.anchor);
    }
    for i in &mut s.inline_items {
        i.anchor = remap(segs, i.anchor);
    }
    for i in &mut s.index_markers {
        i.anchor = remap(segs, i.anchor);
    }
    for n in &mut s.notes {
        n.anchor = remap(segs, n.anchor);
    }
}

fn font_name(p: &Publication, f: &CharFormat) -> Option<(String, Option<String>)> {
    let def = p.font(f.font?)?;
    Some((def.family.clone(), def.legacy_encoding.clone()))
}

fn encoding_for(name: &str, tagged: Option<&str>) -> Option<&'static Encoding> {
    tagged
        .and_then(lf::encoding)
        .or_else(|| lf::detect_encoding(name))
}

#[derive(Default)]
struct Acc {
    encoding: String,
    script: Option<Script>,
    runs: usize,
    chars: usize,
    legacy_w: f64,
    unicode_w: f64,
    est_ratio_sum: f64,
    measured: bool,
}

/// Width of `text` in `family` at 100 pt, when the family is installed.
fn width_in(fonts: Option<&FontSystem>, family: &str, text: &str) -> Option<f64> {
    let fs = fonts?;
    let face = fs.query(family, 400, false)?;
    // `query` may fall back to a related face; only trust exact family matches.
    let data = fs.face(face).ok()?;
    if !data.family.eq_ignore_ascii_case(family) {
        return None;
    }
    puta_text::measure_text(fs, face, 100.0, text).ok()
}

/// Surveys the fonts of `publication` and, when `opts.convert`, converts
/// every legacy-font span to Unicode. `fonts` is used to measure text widths
/// for the size suggestion; without it (or without the fonts installed) the
/// size is estimated from per-layout average advances.
pub fn smart_open(
    publication: &mut Publication,
    opts: &SmartOpenOptions,
    fonts: Option<&FontSystem>,
) -> SmartOpenReport {
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();
    let mut unknown: BTreeMap<(String, u8), usize> = BTreeMap::new();
    let mut unicode_fonts: Vec<String> = Vec::new();

    let story_ids: Vec<StoryId> = publication.stories.iter().map(|s| s.id).collect();
    for sid in story_ids {
        let spans = publication.char_spans(sid);
        let Some(old_text) = publication.story(sid).map(|s| s.text.clone()) else {
            continue;
        };
        let mut new_text = String::with_capacity(old_text.len() * 3);
        let mut segs = Vec::new();
        // (new range, attrs) to apply after the rewrite.
        let mut restyle: Vec<(Range<usize>, CharAttrs)> = Vec::new();
        let mut cursor = 0;
        for (range, fmt) in spans {
            let Some((name, tag)) = font_name(publication, &fmt) else {
                continue;
            };
            let Some(enc) = encoding_for(&name, tag.as_deref()) else {
                if !unicode_fonts.contains(&name) {
                    unicode_fonts.push(name);
                }
                continue;
            };
            let src = &old_text[range.clone()];
            if src.trim().is_empty() {
                continue;
            }
            let replacement = opts.font_for(enc.script);
            let a = acc.entry(name.clone()).or_default();
            a.encoding = enc.id.to_string();
            a.script = Some(enc.script);
            a.runs += 1;

            let mut decoded = String::with_capacity(src.len() * 2);
            for (r, payload) in pieces(src) {
                let piece = &src[r.clone()];
                if !payload {
                    decoded.push_str(piece);
                    continue;
                }
                for part in to_bytes(piece) {
                    match part {
                        Ok(bytes) => {
                            a.chars += bytes.len();
                            let conv = lf::decode(enc, &bytes);
                            for (_, b) in &conv.unknown {
                                *unknown.entry((name.clone(), *b)).or_default() += 1;
                            }
                            decoded.push_str(&conv.text);
                        }
                        Err(c) => decoded.push(c),
                    }
                }
            }

            // Size suggestion.
            let est = lf::metrics::estimate_size(enc.id, enc.script, 100.0) / 100.0;
            a.est_ratio_sum += est;
            let measured = width_in(fonts, &name, src)
                .zip(width_in(fonts, &replacement, &decoded))
                .filter(|(l, u)| *l > 0.0 && *u > 0.0);
            let new_size = match measured {
                Some((lw, uw)) => {
                    a.legacy_w += lw;
                    a.unicode_w += uw;
                    a.measured = true;
                    lf::metrics::suggest_size(fmt.size, lw, uw)
                }
                None => ((fmt.size * est) * 2.0).round() / 2.0,
            };

            if opts.convert {
                new_text.push_str(&old_text[cursor..range.start]);
                let ns = new_text.len();
                new_text.push_str(&decoded);
                let ne = new_text.len();
                segs.push(Seg {
                    old: (range.start, range.end),
                    new: (ns, ne),
                });
                cursor = range.end;
                let font = publication.intern_font(&replacement, "Regular");
                let lang = match enc.script {
                    Script::Kannada => Some("kn"),
                    Script::Telugu => Some("te"),
                    Script::Devanagari => Some("hi"),
                    Script::Latin => None,
                };
                restyle.push((
                    ns..ne,
                    CharAttrs {
                        font: Some(Some(font)),
                        size: (opts.adjust_size && new_size > 0.0).then_some(new_size),
                        legacy_font: Some(Some(name.clone())),
                        language: lang.map(|l| Some(l.to_string())),
                        ..CharAttrs::default()
                    },
                ));
            }
        }
        if segs.is_empty() {
            continue;
        }
        new_text.push_str(&old_text[cursor..]);
        rewrite_story(publication, sid, new_text, &segs);
        if let Some(s) = publication.story_mut(sid) {
            for (r, attrs) in restyle {
                if let Err(e) = s.set_char_overrides(r, &attrs) {
                    log::warn!("smart open: {e}");
                }
            }
        }
    }

    let converted = opts.convert && !acc.is_empty();
    let fonts_out = acc
        .into_iter()
        .filter_map(|(name, a)| {
            let script = a.script?;
            let ratio = if a.measured && a.unicode_w > 0.0 {
                lf::metrics::suggest_size(100.0, a.legacy_w, a.unicode_w) / 100.0
            } else if a.runs > 0 {
                a.est_ratio_sum / a.runs as f64
            } else {
                1.0
            };
            Some(LegacyFontReport {
                legacy_name: name,
                encoding: a.encoding,
                script,
                runs: a.runs,
                chars: a.chars,
                suggested_font: opts.font_for(script),
                suggested_size_ratio: ratio,
                measured: a.measured,
            })
        })
        .collect();
    if converted {
        publication
            .metadata
            .import_warnings
            .push("legacy-font text converted to Unicode (smart open)".into());
    }
    SmartOpenReport {
        fonts: fonts_out,
        unknown_codes: unknown
            .into_iter()
            .map(|((font, code), count)| UnknownCode { font, code, count })
            .collect(),
        unicode_fonts,
        converted,
    }
}

/// Fonts survey only (no changes).
pub fn survey(publication: &Publication, fonts: Option<&FontSystem>) -> SmartOpenReport {
    let mut copy = publication.clone();
    smart_open(
        &mut copy,
        &SmartOpenOptions {
            convert: false,
            ..SmartOpenOptions::default()
        },
        fonts,
    )
}

/// Result of [`export_legacy`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportLegacyReport {
    /// Spans converted.
    pub runs: usize,
    /// Characters with no glyph in the layout (dropped).
    pub unencodable: Vec<char>,
}

fn in_script(c: char, script: Script) -> bool {
    let u = u32::from(c);
    match script {
        Script::Kannada => (0x0C80..=0x0CFF).contains(&u),
        Script::Telugu => (0x0C00..=0x0C7F).contains(&u),
        Script::Devanagari => (0x0900..=0x097F).contains(&u) || (0xA8E0..=0xA8FF).contains(&u),
        Script::Latin => c.is_alphabetic() && !c.is_ascii(),
    }
}

/// Byte ranges of `text` in `script` (with joiners, dandas and spaces between
/// script characters).
fn script_ranges(text: &str, script: Script) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, c) in text.char_indices() {
        let hit =
            in_script(c, script) || matches!(c, '\u{200C}' | '\u{200D}' | '\u{0964}' | '\u{0965}');
        if !hit {
            continue;
        }
        let end = i + c.len_utf8();
        match out.last_mut() {
            Some(r) if r.end == i || text[r.end..i].chars().all(|c| c == ' ') => r.end = end,
            _ => out.push(i..end),
        }
    }
    out
}

/// Converts Unicode text in `encoding`'s script back to legacy glyph codes
/// (stored one `char` per byte, Windows-1252) in a legacy font, for output
/// to PageMaker-era workflows. Runs that came from a legacy font get that
/// font back (`CharFormat::legacy_font`); others get the layout's first font name.
pub fn export_legacy(
    publication: &mut Publication,
    encoding: &Encoding,
) -> Result<ExportLegacyReport> {
    let default_font = encoding
        .font_names
        .first()
        .map(|n| n.trim_end_matches('*').trim().to_string())
        .filter(|n| !n.is_empty())
        .ok_or_else(|| ConvertError::Unsupported(format!("no font name for {}", encoding.id)))?;
    let mut report = ExportLegacyReport::default();
    let story_ids: Vec<StoryId> = publication.stories.iter().map(|s| s.id).collect();
    for sid in story_ids {
        let spans = publication.char_spans(sid);
        let Some(old_text) = publication.story(sid).map(|s| s.text.clone()) else {
            continue;
        };
        let mut new_text = String::with_capacity(old_text.len());
        let mut segs = Vec::new();
        let mut restyle = Vec::new();
        let mut cursor = 0;
        for (range, fmt) in spans {
            let src = &old_text[range.clone()];
            for r in script_ranges(src, encoding.script) {
                let (a, b) = (range.start + r.start, range.start + r.end);
                let conv = lf::encode(encoding, &old_text[a..b]);
                report
                    .unencodable
                    .extend(conv.unknown.iter().map(|(_, c)| *c));
                report.runs += 1;
                new_text.push_str(&old_text[cursor..a]);
                let ns = new_text.len();
                new_text.extend(conv.text.iter().map(|&b| lf::cp1252::to_char(b)));
                let ne = new_text.len();
                segs.push(Seg {
                    old: (a, b),
                    new: (ns, ne),
                });
                cursor = b;
                let family = fmt
                    .legacy_font
                    .clone()
                    .unwrap_or_else(|| default_font.clone());
                let font = publication.intern_font(&family, "Regular");
                if let Some(f) = publication.fonts.iter_mut().find(|f| f.id == font) {
                    f.legacy_encoding = Some(encoding.id.to_string());
                }
                restyle.push((
                    ns..ne,
                    CharAttrs {
                        font: Some(Some(font)),
                        legacy_font: Some(None),
                        ..CharAttrs::default()
                    },
                ));
            }
        }
        if segs.is_empty() {
            continue;
        }
        new_text.push_str(&old_text[cursor..]);
        rewrite_story(publication, sid, new_text, &segs);
        if let Some(s) = publication.story_mut(sid) {
            for (r, attrs) in restyle {
                s.set_char_overrides(r, &attrs)?;
            }
        }
    }
    report.unencodable.sort_unstable();
    report.unencodable.dedup();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remap_offsets() {
        let segs = [Seg {
            old: (2, 4),
            new: (2, 8),
        }];
        assert_eq!(remap(&segs, 0), 0);
        assert_eq!(remap(&segs, 2), 2);
        assert_eq!(remap(&segs, 4), 8);
        assert_eq!(remap(&segs, 6), 10);
    }

    #[test]
    fn nudi_round_trip_in_publication() {
        let mut p = Publication::default();
        let s = p.add_story("x \u{50}\u{C0}\u{A3}\u{C0}\u{DF}\u{71}\u{C0}\ny");
        let f = p.intern_font("Nudi 01 e", "Regular");
        let story = p.story_mut(s).unwrap();
        story
            .set_char_overrides(
                2..story.text.find('\n').unwrap(),
                &CharAttrs {
                    font: Some(Some(f)),
                    ..CharAttrs::default()
                },
            )
            .unwrap();
        let rep = smart_open(&mut p, &SmartOpenOptions::default(), None);
        assert_eq!(rep.fonts.len(), 1);
        assert_eq!(rep.fonts[0].encoding, "nudi");
        let story = p.story(s).unwrap();
        assert_eq!(story.text, "x ಕನ್ನಡ\ny");
        p.validate().unwrap();
        let at = story.text.find('ಕ').unwrap();
        let fmt = p.resolve_char_format(s, at);
        assert_eq!(fmt.legacy_font.as_deref(), Some("Nudi 01 e"));
        assert_eq!(
            p.font(fmt.font.unwrap()).unwrap().family,
            "Noto Sans Kannada"
        );

        let nudi = lf::encoding("nudi").unwrap();
        let back = export_legacy(&mut p, nudi).unwrap();
        assert_eq!(back.runs, 1);
        let story = p.story(s).unwrap();
        assert_eq!(
            story.text,
            "x \u{50}\u{C0}\u{A3}\u{C0}\u{DF}\u{71}\u{C0}\ny"
        );
        let fmt = p.resolve_char_format(s, 2);
        assert_eq!(p.font(fmt.font.unwrap()).unwrap().family, "Nudi 01 e");
        p.validate().unwrap();
    }
}
