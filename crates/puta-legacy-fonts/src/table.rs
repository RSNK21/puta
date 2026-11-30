//! Glyph tables: `tables/*.tsv`, 1 per layout, shared by both directions.
//!
//! The format is kannadi's (github.com/openkannada/kannadi, `src/legacy/table.rs`),
//! extended for Devanagari and Telugu. Each line is a glyph sequence and what it
//! means, in tab-separated columns: the glyph codes (hex Windows-1252 bytes), the
//! kind, the Unicode value, and optionally a preference. `#` starts a comment;
//! `# completeness: complete|partial` declares how much of the font is covered, and
//! `#!` lines are directives.
//!
//! Kinds (the brief's glyph classes in brackets):
//!
//! - `letter` [vowel, consonant, conjunct]: starts a syllable; a vowel letter, a
//!   consonant or conjunct with its inherent vowel, optionally with a vowel sign
//!   drawn into it.
//! - `base`: a consonant shape that needs a sign: the head stroke for the inherent
//!   vowel, a vowel sign, or the virama (Kannada, Telugu).
//! - `half` [half-form]: consonants ending in a virama, joined to the next consonant
//!   (Devanagari).
//! - `sign` [vowel-sign post/above/below]: a vowel sign or part of one; an empty
//!   value is the head stroke; the virama is a sign.
//! - `pre` [vowel-sign pre]: a sign typed before the consonants it follows in
//!   Unicode (Devanagari i); the value may start with a reph and end with marks.
//! - `ottu` [vattu/ottu]: subscript consonants, optionally with the vowel sign drawn
//!   with them; also Devanagari rakar and yaphala.
//! - `arka` or `reph` [reph]: ra + virama written before the cluster; the value is
//!   any mark drawn with it.
//! - `mod`: anusvara, visarga, candrabindu, accents. `nukta`: the nukta.
//! - `aspirate`: the tick that turns a plain stop into its aspirate.
//! - `ignore` [spacer]: a spacing glyph with no text.
//! - `literal` [digit, punct]: drawn as the value.
//! - `accent`: a zero-width dead-key accent typed before its letter (Nalanda).
//!
//! Preferences (for Unicode to legacy; otherwise the first row wins): `on X` the
//! syllable's consonant is one of X; `with X` its vowel sign contains one of X;
//! `after-ottu` the glyph follows a subscript; `read` never written; `cap`/`lower`
//! accent over capital or lower-case letters.
//!
//! Directives: `#!interleave`: subscripts are typed inside multi-glyph forms;
//! `#!tail <sign> <n>`: subscripts go before the last n glyphs of a form with that
//! sign; `#!after-ottu <from> <to>`: a tail glyph changes shape after a subscript.

use std::collections::{HashMap, HashSet};

use crate::cp1252::{windows_1252_char, Unit};
use crate::script::{class, Class};
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Letter,
    Base,
    Half,
    Sign,
    Pre,
    Ottu,
    Reph,
    Mod,
    Nukta,
    Aspirate,
    Ignore,
    Literal,
    Accent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prefer {
    Otherwise,
    On(String),
    With(String),
    AfterOttu,
    Read,
    Cap,
    Lower,
}

/// How much of a font's glyph inventory a table covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Completeness {
    /// Every glyph of the font is mapped; round trips are exact.
    Complete,
    /// Some glyphs are known to be missing; see the table's comments.
    Partial,
    /// No table ships: the font is recognised but its text cannot be converted.
    Unavailable,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub key: Vec<u8>,
    pub kind: Kind,
    pub value: String,
    pub prefer: Prefer,
}

/// A parsed glyph table.
#[derive(Debug)]
pub struct Table {
    pub rows: Vec<Row>,
    pub completeness: Completeness,
    pub(crate) interleave: bool,
    pub(crate) tails: HashMap<char, usize>,
    pub(crate) after_ottu: HashMap<u8, u8>,
    /// Row index by key; the first row with a key wins.
    index: HashMap<Vec<u8>, usize>,
    prefixes: HashSet<Vec<u8>>,
    max_key: usize,
}

/// A table match: the row, how many units it spans, and subscript rows typed
/// inside it (interleaved tables only).
pub(crate) struct Match {
    pub row: usize,
    pub len: usize,
    pub inner: Vec<usize>,
}

impl Table {
    /// Parses a table in the format above. `file` names it in errors.
    pub fn parse(source: &str, file: &str) -> Result<Table, Error> {
        let bad = |line: usize, why: String| Error::Table {
            file: file.to_string(),
            line,
            why,
        };
        let mut t = Table {
            rows: Vec::new(),
            completeness: Completeness::Partial,
            interleave: false,
            tails: HashMap::new(),
            after_ottu: HashMap::new(),
            index: HashMap::new(),
            prefixes: HashSet::new(),
            max_key: 0,
        };
        for (n, line) in source.lines().enumerate() {
            let n = n + 1;
            if let Some(d) = line.strip_prefix("#!") {
                let words: Vec<&str> = d.split_whitespace().collect();
                match words.as_slice() {
                    ["interleave"] => t.interleave = true,
                    ["tail", sign, count] => {
                        let sign = sign.chars().next().ok_or_else(|| bad(n, "tail sign".into()))?;
                        let count = count.parse().map_err(|_| bad(n, "tail count".into()))?;
                        t.tails.insert(sign, count);
                    }
                    ["after-ottu", from, to] => {
                        let from = u8::from_str_radix(from, 16).map_err(|_| bad(n, "hex".into()))?;
                        let to = u8::from_str_radix(to, 16).map_err(|_| bad(n, "hex".into()))?;
                        t.after_ottu.insert(from, to);
                    }
                    _ => return Err(bad(n, format!("unknown directive {d:?}"))),
                }
                continue;
            }
            if let Some(c) = line.strip_prefix('#') {
                match c.trim().strip_prefix("completeness:").map(str::trim) {
                    Some("complete") => t.completeness = Completeness::Complete,
                    Some("partial") => t.completeness = Completeness::Partial,
                    Some(other) => return Err(bad(n, format!("completeness {other:?}"))),
                    None => {}
                }
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            let mut cols = line.split('\t');
            let codes = cols.next().unwrap_or_default();
            let kind = cols.next().unwrap_or_default();
            let value = cols.next().unwrap_or_default().to_string();
            let prefer = parse_prefer(cols.next().unwrap_or_default())
                .ok_or_else(|| bad(n, "unknown preference".into()))?;
            let key = codes
                .split_whitespace()
                .map(|h| u8::from_str_radix(h, 16))
                .collect::<Result<Vec<u8>, _>>()
                .map_err(|_| bad(n, format!("bad codes {codes:?}")))?;
            if key.is_empty() {
                return Err(bad(n, "no codes".into()));
            }
            let kind = match kind {
                "letter" => Kind::Letter,
                "base" => Kind::Base,
                "half" => Kind::Half,
                "sign" => Kind::Sign,
                "pre" => Kind::Pre,
                "ottu" => Kind::Ottu,
                "arka" | "reph" => Kind::Reph,
                "mod" => Kind::Mod,
                "nukta" => Kind::Nukta,
                "aspirate" => Kind::Aspirate,
                "ignore" => Kind::Ignore,
                "literal" => Kind::Literal,
                "accent" => Kind::Accent,
                other => return Err(bad(n, format!("unknown kind {other:?}"))),
            };
            // kannadi lists a vowel sign drawn with a subscript after the consonants.
            if kind == Kind::Ottu {
                let consonants = value.chars().take_while(|&c| class(c) == Class::Consonant).count();
                if consonants == 0 {
                    return Err(bad(n, format!("ottu {value:?} has no consonant")));
                }
            }
            let row = t.rows.len();
            for i in 1..key.len() {
                t.prefixes.insert(key[..i].to_vec());
            }
            t.max_key = t.max_key.max(key.len());
            t.index.entry(key.clone()).or_insert(row);
            t.rows.push(Row { key, kind, value, prefer });
        }
        Ok(t)
    }

    pub(crate) fn row(&self, i: usize) -> &Row {
        &self.rows[i]
    }

    /// The row for exactly `key`.
    pub(crate) fn get(&self, key: &[u8]) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// The longest key at the start of `units`. A key that starts with a space only
    /// matches when `in_syllable`.
    pub(crate) fn longest(&self, units: &[(usize, Unit)], in_syllable: bool) -> Option<Match> {
        let contiguous = self.contiguous(units, in_syllable);
        if !self.interleave {
            return contiguous;
        }
        let mut best = contiguous.map(|m| (m.len, 0usize, m));
        let mut key = Vec::new();
        self.search(units, 0, &mut key, &mut Vec::new(), &mut best);
        best.map(|(_, _, m)| m)
    }

    fn contiguous(&self, units: &[(usize, Unit)], in_syllable: bool) -> Option<Match> {
        let mut key = Vec::with_capacity(self.max_key);
        let mut found = None;
        for (i, &(_, u)) in units.iter().take(self.max_key).enumerate() {
            let Some(b) = u.byte() else { break };
            key.push(b);
            if let Some(&row) = self.index.get(&key) {
                found = Some(Match { row, len: i + 1, inner: Vec::new() });
            }
            if !self.prefixes.contains(&key) {
                break;
            }
        }
        let starts_with_space = units.first().is_some_and(|&(_, u)| u.char().is_whitespace());
        found.filter(|m| !(starts_with_space && m.len > 1 && !in_syllable))
    }

    /// Depth-first search for the form consuming the most form glyphs while skipping
    /// over subscript glyphs typed inside it.
    fn search(
        &self,
        units: &[(usize, Unit)],
        pos: usize,
        key: &mut Vec<u8>,
        inner: &mut Vec<usize>,
        best: &mut Option<(usize, usize, Match)>,
    ) {
        if key.len() >= self.max_key {
            return;
        }
        let Some(b) = units.get(pos).and_then(|&(_, u)| u.byte()) else {
            return;
        };
        key.push(b);
        if let Some(&row) = self.index.get(key.as_slice()) {
            if !inner.is_empty() && self.rows[row].kind == Kind::Letter {
                let better = best.as_ref().map_or(true, |(n, skips, _)| {
                    key.len() > *n || (key.len() == *n && inner.len() < *skips)
                });
                if better {
                    *best = Some((key.len(), inner.len(), Match { row, len: pos + 1, inner: inner.clone() }));
                }
            }
        }
        if self.prefixes.contains(key.as_slice()) {
            self.search(units, pos + 1, key, inner, best);
            // A subscript typed inside the form.
            if let Some(m) = self.contiguous(&units[pos + 1..], true) {
                if self.rows[m.row].kind == Kind::Ottu && m.len > 0 {
                    inner.push(m.row);
                    self.search(units, pos + 1 + m.len, key, inner, best);
                    inner.pop();
                }
            }
        }
        key.pop();
    }

    /// The table's codes as characters, for messages.
    pub(crate) fn key_text(key: &[u8]) -> String {
        key.iter().map(|&b| windows_1252_char(b)).collect()
    }
}

fn parse_prefer(column: &str) -> Option<Prefer> {
    Some(match column.split_once(' ') {
        None if column.is_empty() => Prefer::Otherwise,
        None if column == "after-ottu" => Prefer::AfterOttu,
        None if column == "read" => Prefer::Read,
        None if column == "cap" => Prefer::Cap,
        None if column == "lower" => Prefer::Lower,
        Some(("on", chars)) => Prefer::On(chars.replace(' ', "")),
        Some(("with", chars)) => Prefer::With(chars.replace(' ', "")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cp1252::units;

    #[test]
    fn parses_rows_directives_and_completeness() {
        let t = Table::parse(
            "# completeness: complete\n#!interleave\n#!tail ు 1\n#!after-ottu D5 ED\n41\tletter\tక\n41 42\tletter\tకు\n43\tottu\tష\n",
            "t",
        )
        .expect("parses");
        assert_eq!(t.completeness, Completeness::Complete);
        assert!(t.interleave);
        assert_eq!(t.tails.get(&'ు'), Some(&1));
        assert_eq!(t.after_ottu.get(&0xD5), Some(&0xED));
        let m = t.longest(&units("ACB"), false).expect("matches");
        assert_eq!((m.row, m.len, m.inner.as_slice()), (1, 3, &[2][..]));
    }

    #[test]
    fn rejects_bad_rows() {
        assert!(Table::parse("ZZ\tletter\tక", "t").is_err());
        assert!(Table::parse("41\twhat\tక", "t").is_err());
        assert!(Table::parse("41\tottu\tి", "t").is_err());
        assert!(Table::parse("41\tsign\tి\tsometimes", "t").is_err());
    }

    #[test]
    fn preferences_parse() {
        assert_eq!(parse_prefer("on ಪ ಫ"), Some(Prefer::On("ಪಫ".into())));
        assert_eq!(parse_prefer("with ಿ"), Some(Prefer::With("ಿ".into())));
        assert_eq!(parse_prefer(""), Some(Prefer::Otherwise));
    }
}
