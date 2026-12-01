//! The list of shipped encodings and font-name detection.

use std::sync::OnceLock;

use crate::Encoding;

fn all() -> &'static [Encoding] {
    static ALL: OnceLock<Vec<Encoding>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = crate::kn::encodings();
        v.extend(crate::devanagari::encodings());
        v.extend(crate::telugu::encodings());
        v.extend(crate::nalanda::encodings());
        v
    })
}

/// Every shipped encoding, Kannada first, then Devanagari, Telugu and Latin.
pub fn encodings() -> &'static [Encoding] {
    all()
}

/// The encoding with this id (`nudi`, `chanakya`, `anu7`, …).
pub fn encoding(id: &str) -> Option<&'static Encoding> {
    all().iter().find(|e| e.id.eq_ignore_ascii_case(id))
}

/// Lowercases a font name and drops everything but ASCII letters and digits, so
/// `"Nudi 01 e"`, `"NUDI01E"` and `"nudi-01-e"` all become `"nudi01e"`.
pub fn normalize_font_name(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Strips style suffixes PageMaker and Windows append to family names.
fn strip_style(n: &str) -> &str {
    const SUFFIXES: [&str; 10] = [
        "bolditalic",
        "italic",
        "bold",
        "regular",
        "normal",
        "medium",
        "oblique",
        "bd",
        "it",
        "bi",
    ];
    for s in SUFFIXES {
        if let Some(rest) = n.strip_suffix(s) {
            if rest.len() >= 3 {
                return rest;
            }
        }
    }
    n
}

/// True if the font name names a script other than `script`, as in
/// `BRH Devanagari` against the Kannada `brh*` pattern.
fn names_other_script(name: &str, script: crate::Script) -> bool {
    use crate::Script::*;
    const WORDS: [(&str, Option<crate::Script>); 10] = [
        ("kannada", Some(Kannada)),
        ("devanagari", Some(Devanagari)),
        ("hindi", Some(Devanagari)),
        ("telugu", Some(Telugu)),
        ("tamil", None),
        ("malayalam", None),
        ("bengali", None),
        ("gujarati", None),
        ("gurmukhi", None),
        ("oriya", None),
    ];
    WORDS
        .iter()
        .any(|&(w, s)| name.contains(w) && s != Some(script))
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

/// The encoding a font name uses, if it is a known legacy font. The longest
/// matching pattern wins. `Praja03` (Praja in the Nudi layout) and `Praja-03`
/// (Prajavani's own layout) resolve as BV Mudrana does.
pub fn detect_encoding(font_name: &str) -> Option<&'static Encoding> {
    if let Some(id) = crate::kn::special_font(font_name) {
        if let Some(e) = encoding(id) {
            return Some(e);
        }
    }
    let full = normalize_font_name(font_name);
    // Unicode fonts named after their legacy predecessors ("Nudi Uni 01 e",
    // "Praja Unicode") are not legacy fonts.
    if full.is_empty() || full.contains("unicode") || full.contains("uni0") {
        return None;
    }
    let stripped = strip_style(&full).to_string();
    let mut best: Option<(&'static Encoding, usize)> = None;
    for enc in all() {
        if names_other_script(&full, enc.script) {
            continue;
        }
        for pat in enc.font_names {
            let len = pat.trim_end_matches('*').len() + usize::from(!pat.ends_with('*'));
            if (matches(pat, &full) || matches(pat, &stripped)) && best.is_none_or(|(_, l)| len > l)
            {
                best = Some((enc, len));
            }
        }
    }
    best.map(|(e, _)| e)
}

/// The encoding of a document font: its `legacy_encoding` tag when that names a
/// shipped encoding, else detection from its family and PostScript names.
pub fn font_def_encoding(def: &puta_core::document::FontDef) -> Option<&'static Encoding> {
    def.legacy_encoding
        .as_deref()
        .and_then(encoding)
        .or_else(|| detect_encoding(&def.family))
        .or_else(|| def.postscript_name.as_deref().and_then(detect_encoding))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique_and_tables_parse() {
        let mut seen = HashSet::new();
        for e in encodings() {
            assert!(seen.insert(e.id), "duplicate id {}", e.id);
            assert!(!e.font_names.is_empty(), "{} has no font names", e.id);
            for p in e.font_names {
                assert_eq!(
                    *p,
                    normalize_font_name(p.trim_end_matches('*'))
                        + if p.ends_with('*') { "*" } else { "" },
                    "pattern {p} is not normalised"
                );
            }
        }
    }

    #[test]
    fn normalises() {
        assert_eq!(normalize_font_name("Nudi 01 e"), "nudi01e");
        assert_eq!(normalize_font_name("SHREE-TEL-0900"), "shreetel0900");
    }
}
