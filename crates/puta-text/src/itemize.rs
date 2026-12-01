//! Splits paragraph text into runs of uniform script, bidi level, character
//! span and resolved face. Runs never split a cluster (see
//! [`crate::linebreak::cluster_boundaries`]), so ZWJ/ZWNJ stay with the
//! conjunct they control.

use std::ops::Range;

use unicode_bidi::BidiInfo;
use unicode_script::{Script, UnicodeScript};

use crate::fonts::{FontRequest, FontSystem, ResolvedFont};
use crate::linebreak::cluster_boundaries;
use crate::TextError;

/// One itemized run.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Byte range in the itemized text.
    pub range: Range<usize>,
    /// Index of the character span (format) the run belongs to.
    pub span: usize,
    /// Script (`Common` only when the whole text has no strong script).
    pub script: Script,
    /// Bidi embedding level (odd = right-to-left).
    pub level: u8,
    /// Face.
    pub font: ResolvedFont,
}

impl Item {
    /// Right-to-left run.
    pub fn rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// Itemizes `text`. `spans` gives each format's byte range (relative to
/// `text`) and font request; text outside every span uses span 0.
pub fn itemize(
    fonts: &FontSystem,
    text: &str,
    spans: &[(Range<usize>, FontRequest)],
) -> Result<Vec<Item>, TextError> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let bidi = BidiInfo::new(text, None);
    let has_rtl = bidi.levels.iter().any(|l| l.is_rtl());
    let bounds = cluster_boundaries(text);
    let span_at = |off: usize| {
        spans
            .iter()
            .position(|(r, _)| r.contains(&off))
            .unwrap_or(0)
    };

    struct Cl {
        range: Range<usize>,
        span: usize,
        script: Option<Script>,
        level: u8,
    }
    let mut cls: Vec<Cl> = bounds
        .windows(2)
        .map(|w| {
            let s = &text[w[0]..w[1]];
            let script = s
                .chars()
                .map(|c| c.script())
                .find(|s| !matches!(s, Script::Common | Script::Inherited | Script::Unknown));
            let level = if has_rtl {
                bidi.levels[w[0]].number()
            } else {
                0
            };
            Cl {
                range: w[0]..w[1],
                span: span_at(w[0]),
                script,
                level,
            }
        })
        .collect();

    // Neutral clusters take the previous strong script, else the next one.
    let mut last = None;
    let mut neutral = vec![false; cls.len()];
    for (i, c) in cls.iter_mut().enumerate() {
        match c.script {
            Some(s) => last = Some(s),
            None => {
                neutral[i] = true;
                c.script = last;
            }
        }
    }
    let mut next = None;
    for c in cls.iter_mut().rev() {
        match c.script {
            None => c.script = next,
            Some(_) => next = c.script,
        }
    }

    let mut preferred: Vec<Option<ResolvedFont>> = vec![None; spans.len().max(1)];
    let default_req = FontRequest::new(fonts.default_family.clone());
    let mut items: Vec<Item> = Vec::new();
    for (i, c) in cls.iter().enumerate() {
        let req = spans.get(c.span).map_or(&default_req, |s| &s.1);
        let si = c.span.min(preferred.len() - 1);
        let pref = match preferred[si] {
            Some(p) => p,
            None => {
                let p = fonts
                    .resolve(req)
                    .ok_or_else(|| TextError::NoFont(req.family.clone()))?;
                preferred[si] = Some(p);
                p
            }
        };
        let script = c.script.unwrap_or(Script::Common);
        let s = &text[c.range.clone()];
        // Neutral clusters (spaces, punctuation, dandas) stay in the current
        // run's face when it has the glyphs.
        let font = match items.last() {
            Some(it)
                if neutral[i]
                    && it.span == c.span
                    && it.level == c.level
                    && fonts.face(it.font.face).is_ok_and(|f| f.covers_str(s)) =>
            {
                it.font
            }
            _ => fonts.face_for_cluster(pref, req, s, script),
        };
        match items.last_mut() {
            Some(it)
                if it.span == c.span
                    && it.level == c.level
                    && it.font == font
                    && (it.script == script || neutral[i]) =>
            {
                it.range.end = c.range.end;
            }
            _ => items.push(Item {
                range: c.range.clone(),
                span: c.span,
                script,
                level: c.level,
                font,
            }),
        }
    }
    Ok(items)
}
