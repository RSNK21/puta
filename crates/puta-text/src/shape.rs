//! Shaping with rustybuzz plus PageMaker character effects: tracking, manual
//! kerning, horizontal scale, baseline shift, case and super/subscript.

use std::str::FromStr;

use puta_core::document::{Case, CharFormat, Position, Tracking};
use unicode_script::Script;

use crate::fonts::{FontSystem, ResolvedFont};
use crate::TextError;

/// Small-caps size as a fraction of the nominal size.
pub const SMALL_CAPS_SCALE: f64 = 0.7;
/// Super/subscript size as a fraction of the nominal size (PageMaker default).
pub const SUPERSCRIPT_SIZE: f64 = 0.583;
/// Superscript rise / subscript drop as a fraction of the nominal size.
pub const SUPERSCRIPT_OFFSET: f64 = 0.333;

/// One shaped glyph, in points. `cluster` is the byte offset (in the
/// caller's coordinate space, normally the story) of the first character the
/// glyph was shaped from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph id in the run's face.
    pub glyph_id: u16,
    /// Source byte offset.
    pub cluster: usize,
    /// Pen advance (includes tracking, kerning and justification).
    pub x_advance: f64,
    /// Horizontal offset from the pen position.
    pub x_offset: f64,
    /// Vertical offset, y down.
    pub y_offset: f64,
    /// Natural width when the glyph is a word space, else 0.
    pub(crate) space: f64,
    /// Last glyph of its cluster (a letter-spacing slot).
    pub(crate) cluster_end: bool,
}

impl ShapedGlyph {
    /// Whether the glyph is a justifiable word space.
    pub fn is_word_space(&self) -> bool {
        self.space > 0.0
    }
}

/// Glyphs of one face/size/style.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// Face.
    pub font: ResolvedFont,
    /// Effective size in points (after small caps / super/subscript).
    pub size: f64,
    /// Horizontal scale factor (1.0 = 100 %).
    pub scale_x: f64,
    /// Baseline offset, y down (negative = raised).
    pub y_shift: f64,
    /// Right-to-left.
    pub rtl: bool,
    /// Character span index the run came from.
    pub span: usize,
    /// Glyphs in visual order.
    pub glyphs: Vec<ShapedGlyph>,
    /// Ascent at `size`.
    pub ascent: f64,
    /// Descent at `size`.
    pub descent: f64,
    /// Width of a space in this face/size, the unit for letter spacing.
    pub space_unit: f64,
    /// Source byte range (same coordinates as clusters).
    pub start: usize,
    /// Source byte range end.
    pub end: usize,
}

impl ShapedRun {
    /// Total advance.
    pub fn width(&self) -> f64 {
        self.glyphs.iter().map(|g| g.x_advance).sum()
    }
}

/// Shaping parameters for one run of text.
#[derive(Debug, Clone, Copy)]
pub struct ShapeParams<'a> {
    /// Face.
    pub font: ResolvedFont,
    /// Script.
    pub script: Script,
    /// Right-to-left.
    pub rtl: bool,
    /// BCP 47 language for OpenType language systems.
    pub language: Option<&'a str>,
    /// Character format.
    pub format: &'a CharFormat,
    /// Span index recorded in the output.
    pub span: usize,
    /// Replacement text for U+0018.
    pub page_number: &'a str,
}

/// PageMaker named-track amount in 1/1000 em at `size`.
///
/// PageMaker's tracks are size-dependent curves; this approximates them:
/// "Normal" is neutral up to 12 pt and tightens to −20/1000 em at 72 pt, the
/// other tracks are offset from it by ±25/1000 em per step.
pub fn track_amount(tracking: Tracking, size: f64) -> f64 {
    let normal = -((size - 12.0) / 60.0).clamp(0.0, 1.0) * 20.0;
    match tracking {
        Tracking::NoTrack => 0.0,
        Tracking::VeryLoose => normal + 50.0,
        Tracking::Loose => normal + 25.0,
        Tracking::Normal => normal,
        Tracking::Tight => normal - 25.0,
        Tracking::VeryTight => normal - 50.0,
        Tracking::Custom(v) => v,
    }
}

/// Whether `c` is a justifiable word space.
pub fn is_word_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{00A0}' | '\u{3000}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}'
    )
}

/// rustybuzz script for a Unicode script.
pub fn hb_script(script: Script) -> Option<rustybuzz::Script> {
    let name = script.short_name();
    rustybuzz::Script::from_iso15924_tag(rustybuzz::ttf_parser::Tag::from_bytes_lossy(
        name.as_bytes(),
    ))
}

/// Text after case transformation, split where the size changes (small
/// caps), with a byte map back to source offsets.
struct Piece {
    text: String,
    /// Source offset for each byte of `text`.
    map: Vec<usize>,
    small: bool,
}

fn transform(text: &str, base: usize, case: Case, page_number: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for (i, c) in text.char_indices() {
        let src = base + i;
        let (small, repl): (bool, String) = if c == puta_core::document::PAGE_NUMBER {
            (false, page_number.to_string())
        } else {
            match case {
                Case::Normal => (false, c.to_string()),
                Case::AllCaps => (false, c.to_uppercase().collect()),
                Case::SmallCaps if c.is_lowercase() => (true, c.to_uppercase().collect()),
                Case::SmallCaps => (false, c.to_string()),
            }
        };
        if out.last().is_none_or(|p| p.small != small) {
            out.push(Piece {
                text: String::new(),
                map: Vec::new(),
                small,
            });
        }
        if let Some(p) = out.last_mut() {
            p.text.push_str(&repl);
            p.map.extend(std::iter::repeat_n(src, repl.len()));
        }
    }
    out
}

/// Shapes `text`, whose first byte is at source offset `base`.
pub fn shape(
    fonts: &FontSystem,
    text: &str,
    base: usize,
    p: &ShapeParams<'_>,
) -> Result<Vec<ShapedRun>, TextError> {
    let f = p.format;
    let face_data = fonts.face(p.font.face)?;
    let face = face_data
        .shaper()
        .ok_or_else(|| TextError::BadFace(face_data.postscript_name.clone()))?;
    let pos_scale = if f.position == Position::Normal {
        1.0
    } else {
        SUPERSCRIPT_SIZE
    };
    let y_shift = -f.baseline_shift
        + match f.position {
            Position::Normal => 0.0,
            Position::Superscript => -SUPERSCRIPT_OFFSET * f.size,
            Position::Subscript => SUPERSCRIPT_OFFSET * f.size,
        };
    let scale_x = f.horizontal_scale / 100.0;
    let lang = p
        .language
        .and_then(|l| rustybuzz::Language::from_str(l).ok());
    let mut runs = Vec::new();
    for piece in transform(text, base, f.case, p.page_number) {
        if piece.text.is_empty() {
            continue;
        }
        let size = f.size * pos_scale * if piece.small { SMALL_CAPS_SCALE } else { 1.0 };
        let s = face_data.scale(size) * scale_x;
        let vs = face_data.scale(size);
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(&piece.text);
        buf.set_direction(if p.rtl {
            rustybuzz::Direction::RightToLeft
        } else {
            rustybuzz::Direction::LeftToRight
        });
        if let Some(sc) = hb_script(p.script) {
            buf.set_script(sc);
        }
        if let Some(l) = lang.clone() {
            buf.set_language(l);
        }
        let out = rustybuzz::shape(&face, &[], buf);
        let extra = (track_amount(f.tracking, size) + f.kerning) / 1000.0 * size;
        let infos = out.glyph_infos();
        let poss = out.glyph_positions();
        let mut glyphs = Vec::with_capacity(infos.len());
        for (k, (gi, gp)) in infos.iter().zip(poss).enumerate() {
            let cl = gi.cluster as usize;
            let cluster_end = infos.get(k + 1).is_none_or(|n| n.cluster != gi.cluster);
            let src_char = piece.text.get(cl..).and_then(|t| t.chars().next());
            let mut adv = gp.x_advance as f64 * s;
            if cluster_end {
                adv += extra;
            }
            let space = if src_char.is_some_and(is_word_space) {
                adv.max(1e-9)
            } else {
                0.0
            };
            glyphs.push(ShapedGlyph {
                glyph_id: gi.glyph_id as u16,
                cluster: piece.map.get(cl).copied().unwrap_or(base),
                x_advance: adv,
                x_offset: gp.x_offset as f64 * s,
                y_offset: -(gp.y_offset as f64) * vs,
                space,
                cluster_end: cluster_end && space == 0.0,
            });
        }
        let m = face_data.metrics(size);
        let space_unit = face
            .glyph_index(' ')
            .map_or(0.25 * size, |g| face_data.glyph_advance(g.0, size))
            * scale_x;
        let start = piece.map.first().copied().unwrap_or(base);
        let end = piece.map.last().map_or(base, |&l| {
            l + text[l - base..].chars().next().map_or(0, char::len_utf8)
        });
        runs.push(ShapedRun {
            font: p.font,
            size,
            scale_x,
            y_shift,
            rtl: p.rtl,
            span: p.span,
            glyphs,
            ascent: m.ascent,
            descent: m.descent,
            space_unit,
            start,
            end,
        });
    }
    Ok(runs)
}

/// Shapes `text` with a plain format at `size` (no effects), every glyph
/// attributed to source offset `at`.
pub fn shape_simple(
    fonts: &FontSystem,
    font: ResolvedFont,
    size: f64,
    text: &str,
    at: usize,
) -> Result<Vec<ShapedRun>, TextError> {
    let format = CharFormat {
        size,
        ..CharFormat::default()
    };
    let script = text
        .chars()
        .map(|c| unicode_script::UnicodeScript::script(&c))
        .find(|s| !matches!(s, Script::Common | Script::Inherited))
        .unwrap_or(Script::Common);
    let p = ShapeParams {
        font,
        script,
        rtl: false,
        language: None,
        format: &format,
        span: 0,
        page_number: "",
    };
    let mut runs = shape(fonts, text, 0, &p)?;
    for r in &mut runs {
        r.start = at;
        r.end = at;
        for g in &mut r.glyphs {
            g.cluster = at;
        }
    }
    Ok(runs)
}
