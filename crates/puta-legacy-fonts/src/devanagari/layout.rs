//! A Devanagari glyph table loaded for decoding and encoding.

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use crate::table;

pub(super) const VIRAMA: char = '\u{094D}';
pub(super) const NUKTA: char = '\u{093C}';
pub(super) const ZWJ: char = '\u{200D}';
pub(super) const ZWNJ: char = '\u{200C}';

/// How a glyph takes part in a syllable (the classes of `tables/README.md`
/// folded into the engine's seven kinds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Consonant or conjunct drawn as one glyph.
    C,
    /// Half form (text ends in a virama).
    H,
    /// Vowel sign drawn after or around the consonant.
    V,
    /// Nukta, virama, anusvara, rakar and other marks.
    M,
    /// I-sign drawn before its cluster; text is what follows it.
    P,
    /// Reph drawn after the cluster; text is what follows it.
    R,
    /// Anything else: independent vowels, digits, punctuation, spacers.
    X,
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub kind: Kind,
    pub text: String,
    /// For `P`: the glyph also carries a reph.
    pub reph: bool,
}

/// Unicode text to glyph bytes, built from the rows that are written.
#[derive(Default)]
pub(super) struct Rev {
    pub c: HashMap<String, Vec<u8>>,
    pub h: HashMap<String, Vec<u8>>,
    pub v: HashMap<String, Vec<u8>>,
    pub m: HashMap<String, Vec<u8>>,
    pub x: HashMap<String, Vec<u8>>,
    /// I-sign glyphs by the text they carry besides the i-sign (`""`, `"ं"`).
    pub p: HashMap<String, Vec<u8>>,
    /// I-sign-with-reph glyphs by the text they carry.
    pub pr: HashMap<String, Vec<u8>>,
    /// Reph glyphs by the text they carry.
    pub r: HashMap<String, Vec<u8>>,
    /// Longest `c`/`h` key in characters.
    pub max_c: usize,
}

pub(super) struct Layout {
    pub decode: HashMap<Vec<u8>, Entry>,
    pub max_len: usize,
    pub rev: Rev,
}

/// `\u{XXXX}` escapes in a table value.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("\\u{") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 3..];
        let Some(end) = tail.find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        match u32::from_str_radix(&tail[..end], 16)
            .ok()
            .and_then(char::from_u32)
        {
            Some(c) => out.push(c),
            None => out.push_str(&rest[i..i + 3 + end + 1]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// One character in the form the encoder matches on: the precomposed nukta
/// letters (U+0929, U+0931, U+0934, U+0958–U+095F) become base + nukta.
pub(super) fn canon_char(c: char, out: &mut impl FnMut(char)) {
    match c {
        '\u{0929}' | '\u{0931}' | '\u{0934}' | '\u{0958}'..='\u{095F}' => {
            for d in std::iter::once(c).nfd() {
                out(d);
            }
        }
        _ => out(c),
    }
}

pub(super) fn canon(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        canon_char(c, &mut |d| o.push(d));
    }
    o
}

fn kind_of(class: &str, line: usize) -> Kind {
    match class {
        "consonant" | "conjunct" => Kind::C,
        "half" => Kind::H,
        "sign-post" | "sign-above" | "sign-below" => Kind::V,
        "virama" | "nukta" | "mod" | "vattu" | "mark" => Kind::M,
        "sign-pre" => Kind::P,
        "reph" => Kind::R,
        "vowel" | "digit" | "punct" | "spacer" => Kind::X,
        other => panic!("dv table line {line}: unknown class {other:?}"),
    }
}

impl Layout {
    pub(super) fn load(src: &'static str) -> Layout {
        let mut decode = HashMap::new();
        let mut rev = Rev::default();
        let mut max_len = 1;
        for row in table::builtin(src) {
            let kind = kind_of(row.kind, row.line);
            let text = unescape(row.value);
            let notes: Vec<&str> = row.pref.split_whitespace().collect();
            let has = |w: &str| notes.contains(&w);
            if !has("write") {
                max_len = max_len.max(row.bytes.len());
                decode.entry(row.bytes.clone()).or_insert_with(|| Entry {
                    kind,
                    text: text.clone(),
                    reph: has("reph"),
                });
            }
            if has("read") {
                continue;
            }
            let key = canon(&text);
            let bytes = row.bytes;
            let slot = match kind {
                Kind::C => &mut rev.c,
                Kind::H => &mut rev.h,
                Kind::V => &mut rev.v,
                Kind::M => &mut rev.m,
                Kind::X => &mut rev.x,
                Kind::P if has("reph") => &mut rev.pr,
                Kind::P => &mut rev.p,
                Kind::R => &mut rev.r,
            };
            if matches!(kind, Kind::P | Kind::R) || !key.is_empty() {
                if matches!(kind, Kind::C | Kind::H) {
                    rev.max_c = rev.max_c.max(key.chars().count());
                }
                slot.entry(key).or_insert(bytes);
            }
        }
        Layout {
            decode,
            max_len,
            rev,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescapes() {
        assert_eq!(unescape("a\\u{200B}b"), "a\u{200B}b");
        assert_eq!(unescape("\\u{zz}"), "\\u{zz}");
    }

    #[test]
    fn canonical_nukta() {
        assert_eq!(
            canon("\u{095B}\u{0929}"),
            "\u{091C}\u{093C}\u{0928}\u{093C}"
        );
    }
}
