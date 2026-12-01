//! Line-break opportunities (UAX #14), shaping-safe cluster boundaries and
//! hyphenation.

use unicode_linebreak::BreakOpportunity as Uax14;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

/// Soft (discretionary) hyphen.
pub const SOFT_HYPHEN: char = '\u{00AD}';

/// Kind of line-break opportunity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakKind {
    /// The line must end here (U+2028, paragraph end).
    Mandatory,
    /// The line may end here.
    Allowed,
}

/// A position where a line may or must end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakOpportunity {
    /// Byte offset of the first character of the next line.
    pub offset: usize,
    /// Kind.
    pub kind: BreakKind,
}

/// Hyphenation languages supported by the bundled `hypher` patterns
/// (ISO 639-1 codes).
pub const HYPHENATION_LANGUAGES: &[&str] = &[
    "af", "sq", "as", "be", "bn", "bg", "ca", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "gl",
    "ka", "de", "el", "gu", "hi", "hu", "is", "it", "kn", "ku", "la", "lt", "ml", "mr", "mn", "no",
    "nb", "nn", "or", "pa", "pl", "pt", "ru", "sa", "sr", "sk", "sl", "es", "sv", "ta", "te", "tr",
    "tk", "uk",
];

fn is_virama(c: char) -> bool {
    matches!(
        c,
        '\u{094D}'
            | '\u{09CD}'
            | '\u{0A4D}'
            | '\u{0ACD}'
            | '\u{0B4D}'
            | '\u{0BCD}'
            | '\u{0C4D}'
            | '\u{0CCD}'
            | '\u{0D3B}'
            | '\u{0D3C}'
            | '\u{0D4D}'
            | '\u{0DCA}'
    )
}

fn is_indic(c: char) -> bool {
    ('\u{0900}'..='\u{0DFF}').contains(&c)
        || ('\u{A8E0}'..='\u{A8FF}').contains(&c)
        || ('\u{11000}'..='\u{111FF}').contains(&c)
}

/// Boundaries (byte offsets, including 0 and `text.len()`) that never fall
/// inside a shaping cluster: extended grapheme boundaries, minus positions
/// after a virama (optionally followed by ZWJ/ZWNJ) that precede a letter,
/// so conjuncts such as "క్ష" or "ನ್ನ" stay whole in every Indic script.
pub fn cluster_boundaries(text: &str) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for (i, _) in text.grapheme_indices(true) {
        if i > 0 && joins_previous(text, i) {
            continue;
        }
        out.push(i);
    }
    if out.first() != Some(&0) {
        out.insert(0, 0);
    }
    out.push(text.len());
    out.dedup();
    out
}

fn joins_previous(text: &str, i: usize) -> bool {
    let Some(next) = text[i..].chars().next() else {
        return false;
    };
    if !(is_indic(next) && next.is_alphabetic()) {
        return false;
    }
    let mut prev = text[..i].chars().rev();
    match prev.next() {
        Some(c) if is_virama(c) => true,
        Some('\u{200C}' | '\u{200D}') => prev.next().is_some_and(is_virama),
        _ => false,
    }
}

/// UAX #14 line-break opportunities restricted to cluster boundaries.
///
/// `no_break(offset)` returns true when a break at `offset` is suppressed
/// (e.g. both neighbours carry the no-break character attribute). Breaks after
/// soft hyphens are not reported; they are hyphenation points (see
/// [`discretionary_points`]). Non-breaking space (U+00A0) and non-breaking
/// hyphen (U+2011) never produce opportunities under UAX #14.
pub fn break_opportunities(
    text: &str,
    boundaries: &[usize],
    no_break: &dyn Fn(usize) -> bool,
) -> Vec<BreakOpportunity> {
    let mut out = Vec::new();
    for (off, kind) in unicode_linebreak::linebreaks(text) {
        let kind = match kind {
            Uax14::Mandatory => BreakKind::Mandatory,
            Uax14::Allowed => BreakKind::Allowed,
        };
        if kind == BreakKind::Allowed {
            if boundaries.binary_search(&off).is_err() || no_break(off) {
                continue;
            }
            if text[..off].ends_with(SOFT_HYPHEN) {
                continue;
            }
        }
        out.push(BreakOpportunity { offset: off, kind });
    }
    out
}

/// Byte offsets inside `word` just after each soft hyphen.
pub fn discretionary_points(word: &str) -> Vec<usize> {
    word.char_indices()
        .filter(|(_, c)| *c == SOFT_HYPHEN)
        .map(|(i, c)| i + c.len_utf8())
        .filter(|&i| i < word.len())
        .collect()
}

/// Hyphenation language for a BCP 47 tag, or inferred from the script when
/// the tag is absent or unsupported.
pub fn hyphenation_lang(tag: Option<&str>, script: Script) -> Option<hypher::Lang> {
    if let Some(t) = tag {
        let primary = t
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let code = match primary.as_str() {
            "nb" | "nn" => "no",
            p => p,
        };
        if let [a, b] = code.as_bytes() {
            if let Some(l) = hypher::Lang::from_iso([*a, *b]) {
                return Some(l);
            }
        }
    }
    Some(match script {
        Script::Kannada => hypher::Lang::Kannada,
        Script::Telugu => hypher::Lang::Telugu,
        Script::Devanagari => hypher::Lang::Hindi,
        Script::Tamil => hypher::Lang::Tamil,
        Script::Malayalam => hypher::Lang::Malayalam,
        Script::Bengali => hypher::Lang::Bengali,
        Script::Gujarati => hypher::Lang::Gujarati,
        Script::Gurmukhi => hypher::Lang::Panjabi,
        Script::Oriya => hypher::Lang::Oriya,
        Script::Latin => hypher::Lang::English,
        Script::Cyrillic => hypher::Lang::Russian,
        Script::Greek => hypher::Lang::Greek,
        _ => return None,
    })
}

/// Dictionary hyphenation points in `word` (byte offsets), keeping at least
/// `min_before` clusters before and `min_after` after each point and never
/// splitting a cluster. Leading/trailing punctuation is not counted.
pub fn hyphenation_points(
    word: &str,
    lang: hypher::Lang,
    min_before: usize,
    min_after: usize,
) -> Vec<usize> {
    // Hyphenate only the alphabetic core.
    let core_start = word
        .char_indices()
        .find(|(_, c)| c.is_alphabetic())
        .map_or(word.len(), |(i, _)| i);
    let core_end = word
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphabetic() || c.script() == Script::Inherited || is_indic(*c))
        .map_or(core_start, |(i, c)| i + c.len_utf8());
    if core_end <= core_start {
        return Vec::new();
    }
    let core = &word[core_start..core_end];
    let bounds = cluster_boundaries(core);
    let n_clusters = bounds.len().saturating_sub(1);
    let mut out = Vec::new();
    let mut off = 0;
    for syl in hypher::hyphenate_bounded(core, lang, 1, 1) {
        off += syl.len();
        if off >= core.len() {
            break;
        }
        let Ok(k) = bounds.binary_search(&off) else {
            continue;
        };
        if k >= min_before.max(1) && n_clusters - k >= min_after.max(1) {
            out.push(core_start + off);
        }
    }
    out
}

/// Number of clusters in `text`.
pub fn cluster_count(text: &str) -> usize {
    cluster_boundaries(text).len().saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conjuncts_are_single_clusters() {
        assert_eq!(cluster_count("క్ష"), 1);
        assert_eq!(cluster_count("ಕನ್ನಡ"), 3);
        assert_eq!(cluster_count("क्‍ष"), 1);
    }

    #[test]
    fn nbsp_and_no_break() {
        let t = "a\u{a0}b c";
        let b = cluster_boundaries(t);
        let o = break_opportunities(t, &b, &|_| false);
        assert_eq!(o.iter().map(|o| o.offset).collect::<Vec<_>>(), vec![5, 6]);
        let o = break_opportunities(t, &b, &|off| off == 5);
        assert_eq!(o.len(), 1);
    }

    #[test]
    fn english_hyphenation() {
        let p = hyphenation_points("hyphenation", hypher::Lang::English, 2, 3);
        assert!(!p.is_empty());
        assert!(p.iter().all(|&i| i >= 2 && i <= "hyphenation".len() - 3));
    }
}
