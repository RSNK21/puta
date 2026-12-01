//! Nalanda / Nalandagar: IAST transliteration fonts.
//!
//! Ported from BV Mudrana's `bv-legacy-converters.js` (same author as this
//! repository). Accents are zero-width dead-key glyphs typed *before* the letter they
//! sit on, each with a lower-case and a capital-height version, so decoding holds
//! accents until the next glyph and appends them to it; encoding does the reverse.

use std::collections::HashMap;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

use crate::table::{self, Row};
use crate::{cp1252, Codec, Completeness, Conversion, Encoding, Script};

/// Longest text a single glyph stands for (`g̱ẖ`).
const MAX_GLYPH_CHARS: usize = 4;

struct Nalanda {
    /// Text per code for `letter` rows; `None` = no meaning.
    letters: [Option<&'static str>; 256],
    /// Combining mark per code for `accent` rows.
    accents: [Option<&'static str>; 256],
    /// Writing direction: text -> code, first (lowest) code wins.
    back: HashMap<String, u8>,
    /// Accent code for a combining mark on a capital or ascender letter.
    cap: HashMap<char, u8>,
    /// Accent code for a combining mark on a lower-case letter.
    lc: HashMap<char, u8>,
}

fn build(rows: &[Row]) -> Nalanda {
    let mut n = Nalanda {
        letters: [None; 256],
        accents: [None; 256],
        back: HashMap::new(),
        cap: HashMap::new(),
        lc: HashMap::new(),
    };
    for row in rows {
        let Some(&code) = row.bytes.first() else {
            continue;
        };
        let i = usize::from(code);
        match row.kind {
            "letter" => {
                n.letters[i] = Some(row.value);
                if row.pref != "read" {
                    n.back.entry(row.value.nfc().collect()).or_insert(code);
                }
            }
            "spacer" => n.letters[i] = Some(""),
            "accent" => {
                n.accents[i] = Some(row.value);
                let mut it = row.value.chars();
                if let (Some(mark), None) = (it.next(), it.next()) {
                    match row.pref {
                        "cap" => {
                            n.cap.insert(mark, code);
                        }
                        "lc" => {
                            n.lc.insert(mark, code);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    n
}

fn is_control(b: u8) -> bool {
    b < 0x20
}

impl Codec for Nalanda {
    fn decode(&self, bytes: &[u8]) -> Conversion {
        let mut out = String::with_capacity(bytes.len() + 8);
        let mut pending = String::new();
        let mut unknown = Vec::new();
        for (off, &b) in bytes.iter().enumerate() {
            if let Some(mark) = self.accents[usize::from(b)] {
                pending.push_str(mark);
                continue;
            }
            match self.letters[usize::from(b)] {
                Some(t) => out.push_str(t),
                None => {
                    out.push(cp1252::to_char(b));
                    if !is_control(b) {
                        unknown.push((off, b));
                    }
                }
            }
            out.push_str(&pending);
            pending.clear();
        }
        out.push_str(&pending);
        Conversion {
            text: out.nfc().collect(),
            unknown,
        }
    }

    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        let mut out = Vec::with_capacity(text.len());
        let mut unknown = Vec::new();
        let chars: Vec<(usize, char)> = text
            .nfc()
            .scan(0usize, |off, c| {
                let at = *off;
                *off += c.len_utf8();
                Some((at, c))
            })
            .collect();
        let mut i = 0;
        while i < chars.len() {
            let max = MAX_GLYPH_CHARS.min(chars.len() - i);
            let hit = (1..=max).rev().find_map(|n| {
                let s: String = chars[i..i + n].iter().map(|&(_, c)| c).collect();
                self.back.get(s.as_str()).map(|&b| (b, n))
            });
            if let Some((b, n)) = hit {
                out.push(b);
                i += n;
                continue;
            }
            let (off, c) = chars[i];
            i += 1;
            if let Some(b) = u8::try_from(u32::from(c)).ok().filter(|&b| is_control(b)) {
                out.push(b);
                continue;
            }
            self.encode_accented(c, off, &mut out, &mut unknown);
        }
        Conversion { text: out, unknown }
    }
}

impl Nalanda {
    /// A letter with accents the font has no single glyph for: the accent glyphs
    /// first (capital height on capitals and ascenders), then the base letter.
    fn encode_accented(
        &self,
        c: char,
        off: usize,
        out: &mut Vec<u8>,
        unknown: &mut Vec<(usize, char)>,
    ) {
        let mut parts = std::iter::once(c).nfd();
        let Some(base) = parts.next() else { return };
        let marks: Vec<char> = parts.collect();
        let tall = base.is_uppercase() || "bdfhklt".contains(base);
        let mut b_buf = [0u8; 4];
        let base_code = self.back.get(&*base.encode_utf8(&mut b_buf)).copied();
        let mut codes = Vec::new();
        let mut bad = Vec::new();
        for &m in &marks {
            let code = if tall { self.cap.get(&m) } else { None }
                .or_else(|| self.lc.get(&m))
                .copied();
            match code {
                Some(code) => codes.push(code),
                None => bad.push(m),
            }
        }
        match base_code {
            Some(code) => {
                out.extend(codes);
                out.push(code);
            }
            None => {
                // No glyph for the base: report the whole character.
                unknown.push((off, c));
                return;
            }
        }
        for m in bad {
            unknown.push((off, m));
        }
    }
}

static CODEC: OnceLock<Nalanda> = OnceLock::new();

struct Lazy;

impl Codec for Lazy {
    fn decode(&self, bytes: &[u8]) -> Conversion {
        codec().decode(bytes)
    }

    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        codec().encode(text)
    }
}

static LAZY: Lazy = Lazy;
const TABLE: &str = include_str!("../tables/la-nalanda.tsv");

fn codec() -> &'static Nalanda {
    CODEC.get_or_init(|| build(&table::builtin(TABLE)))
}

pub(crate) fn encodings() -> Vec<Encoding> {
    vec![Encoding {
        id: "nalanda",
        display_name: "Nalanda (IAST)",
        script: Script::Latin,
        font_names: &["nalanda*"],
        completeness: Completeness::Complete,
        source: "BV Mudrana bv-legacy-converters.js (same author as this repository)",
        table: TABLE,
        codec: &LAZY,
    }]
}
