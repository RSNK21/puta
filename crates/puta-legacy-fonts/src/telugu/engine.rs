//! The table-driven Telugu engine shared by the Anu layouts.
//!
//! The design follows the Kannada engine (kannadi, MIT OR Apache-2.0): greedy
//! longest-match tokenising of legacy bytes, then per-syllable assembly. Anu draws the
//! ra-vattu (`్ర`) before its base consonant, so decoding holds it back until the
//! syllable's stem is complete, and encoding moves it to the front.

use std::collections::HashMap;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

use crate::table::{builtin, Row};
use crate::{cp1252, Conversion};

const VIRAMA: char = '\u{0C4D}';
const RA: char = '\u{0C30}';

fn is_consonant(c: char) -> bool {
    matches!(c, '\u{0C15}'..='\u{0C39}' | '\u{0C58}'..='\u{0C5A}')
}

fn is_vowel_sign(c: char) -> bool {
    matches!(c, '\u{0C3E}'..='\u{0C4C}' | '\u{0C55}' | '\u{0C56}')
}

fn is_mod(c: char) -> bool {
    matches!(c, '\u{0C01}'..='\u{0C03}')
}

fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}')
}

/// The parsed table: rows indexed both ways.
struct Tables {
    rows: Vec<Row>,
    /// Legacy bytes to the rows that have them, in table order.
    by_bytes: HashMap<Vec<u8>, Vec<usize>>,
    max_len: usize,
    /// Unicode value to the row written for it.
    by_value: HashMap<&'static str, usize>,
}

impl Tables {
    fn build(src: &'static str) -> Self {
        let rows = builtin(src);
        let mut by_bytes: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
        let mut by_value: HashMap<&'static str, usize> = HashMap::new();
        let mut max_len = 1;
        for (i, r) in rows.iter().enumerate() {
            max_len = max_len.max(r.bytes.len());
            by_bytes.entry(r.bytes.clone()).or_default().push(i);
            if r.pref != "read" {
                by_value.entry(r.value).or_insert(i);
            }
        }
        Tables {
            rows,
            by_bytes,
            max_len,
            by_value,
        }
    }

    /// True if the longest glyph at the start of `rest` is a vattu.
    fn vattu_follows(&self, rest: &[u8]) -> bool {
        for len in (1..=self.max_len.min(rest.len())).rev() {
            if let Some(idx) = self.by_bytes.get(&rest[..len]) {
                return idx.iter().any(|&r| self.rows[r].kind == "vattu");
            }
        }
        false
    }

    fn row_for(&self, value: &str) -> Option<&Row> {
        self.by_value.get(value).map(|&i| &self.rows[i])
    }

    fn bytes_for(&self, value: &str) -> Option<&[u8]> {
        self.row_for(value).map(|r| r.bytes.as_slice())
    }
}

/// A layout's engine; the table is parsed on first use.
pub(super) struct Engine {
    src: &'static str,
    tables: OnceLock<Tables>,
}

/// A syllable being assembled while decoding.
#[derive(Default)]
struct Cluster {
    open: bool,
    stem: String,
    /// The ra-vattu seen before the base consonant.
    pre_ra: bool,
    /// The cluster ends in a virama (pollu form).
    halant: bool,
    /// Byte offset in `stem` of the last vattu, and whether it is `్య`.
    last_vattu: Option<(usize, bool)>,
    vowel: String,
    mods: String,
}

impl Cluster {
    fn flush(&mut self, out: &mut String) {
        if self.open {
            // The pre-base ra-vattu is the last conjunct member, except before a
            // final ya-vattu (త్ర్య), which cannot precede it.
            let at = match self.last_vattu {
                Some((at, true)) if self.pre_ra => at,
                _ => self.stem.len(),
            };
            let (head, tail) = self.stem.split_at(at);
            out.push_str(head);
            if self.pre_ra {
                out.push(VIRAMA);
                out.push(RA);
            }
            out.push_str(tail);
            if self.halant {
                out.push(VIRAMA);
            }
            out.push_str(&self.vowel);
            out.push_str(&self.mods);
        } else if self.pre_ra {
            out.push(VIRAMA);
            out.push(RA);
        }
        *self = Cluster::default();
    }

    /// Starts a syllable from a glyph that stands for consonant(s) plus a vowel sign.
    fn start(&mut self, value: &str, pre_ra: bool) {
        let (stem, vowel, mods) = split_value(value);
        self.open = true;
        self.halant = false;
        self.last_vattu = None;
        self.stem = stem.to_string();
        if let Some(s) = self.stem.strip_suffix(VIRAMA) {
            self.stem.truncate(s.len());
            self.halant = true;
        }
        self.vowel = vowel.to_string();
        self.mods = mods.to_string();
        self.pre_ra = pre_ra;
    }
}

/// Splits a value into consonant stem, vowel sign and trailing marks.
fn split_value(value: &str) -> (&str, &str, &str) {
    let mut mods_start = value.len();
    for (i, c) in value.char_indices().rev() {
        if !is_mod(c) {
            break;
        }
        mods_start = i;
    }
    let mut stem_end = mods_start;
    for (i, c) in value[..mods_start].char_indices().rev() {
        if is_vowel_sign(c) {
            stem_end = i;
        } else {
            break;
        }
    }
    (
        &value[..stem_end],
        &value[stem_end..mods_start],
        &value[mods_start..],
    )
}

/// Decode priority of a class given whether a syllable is open: lower wins among rows
/// that share bytes.
fn rank(class: &str, open: bool, sign_first: bool) -> u8 {
    match class {
        "vattu" | "vattu-pre" => match (open, sign_first) {
            (true, false) => 1,
            (true, true) => 2,
            (false, _) => 4,
        },
        c if c.starts_with("sign") => match (open, sign_first) {
            (true, false) => 2,
            (true, true) => 1,
            (false, _) => 1,
        },
        _ => 0,
    }
}

impl Engine {
    pub(super) const fn new(src: &'static str) -> Self {
        Engine {
            src,
            tables: OnceLock::new(),
        }
    }

    fn t(&self) -> &Tables {
        self.tables.get_or_init(|| Tables::build(self.src))
    }

    pub(super) fn decode(&self, bytes: &[u8]) -> Conversion {
        let t = self.t();
        let mut out = String::with_capacity(bytes.len() * 2);
        let mut unknown = Vec::new();
        let mut cl = Cluster::default();
        let mut i = 0;
        while i < bytes.len() {
            let rest = &bytes[i..];
            let mut hit: Option<(usize, &Row)> = None;
            for len in (1..=t.max_len.min(rest.len())).rev() {
                if let Some(idx) = t.by_bytes.get(&rest[..len]) {
                    // A bare sign before another vattu (ఙ + ు + ్క) is a sign, not a vattu.
                    let sign_first = idx.len() > 1 && t.vattu_follows(&rest[len..]);
                    let best = idx
                        .iter()
                        .map(|&r| &t.rows[r])
                        .min_by_key(|r| rank(r.kind, cl.open, sign_first));
                    if let Some(r) = best {
                        hit = Some((len, r));
                        break;
                    }
                }
            }
            let Some((len, row)) = hit else {
                cl.flush(&mut out);
                let b = bytes[i];
                if !matches!(b, b'\t' | b'\n' | b'\r' | b' ') && !passes_through(b) {
                    unknown.push((i, b));
                }
                out.push(cp1252::to_char(b));
                i += 1;
                continue;
            };
            i += len;
            apply(&mut cl, &mut out, row);
        }
        cl.flush(&mut out);
        Conversion {
            text: finish(&out),
            unknown,
        }
    }

    pub(super) fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        let t = self.t();
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let mut out: Vec<u8> = Vec::with_capacity(text.len() * 2);
        let mut unknown = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let (off, c) = chars[i];
            if is_consonant(c) {
                i = encode_cluster(t, &chars, i, &mut out, &mut unknown);
                continue;
            }
            i += 1;
            if is_joiner(c) {
                continue;
            }
            let mut buf = [0u8; 4];
            let s: &str = c.encode_utf8(&mut buf);
            // A vowel sign pair such as ె + ౖ is a single glyph, ై.
            let pair;
            let key = if c == '\u{0C46}' && chars.get(i).map(|x| x.1) == Some('\u{0C56}') {
                i += 1;
                pair = "\u{0C48}";
                pair
            } else {
                s
            };
            if let Some(b) = t.bytes_for(key) {
                out.extend_from_slice(b);
            } else if let Some(b) = ascii_byte(c) {
                out.push(b);
            } else {
                unknown.push((off, c));
            }
        }
        Conversion { text: out, unknown }
    }
}

/// ASCII control and whitespace characters, digits, and ASCII punctuation that the
/// Anu tables do not claim, stay as they are.
fn ascii_byte(c: char) -> Option<u8> {
    if c.is_ascii() && !c.is_ascii_alphabetic() {
        u8::try_from(u32::from(c)).ok()
    } else {
        None
    }
}

fn passes_through(b: u8) -> bool {
    b < 0x80 && !b.is_ascii_alphanumeric()
}

fn finish(s: &str) -> String {
    s.nfc().collect()
}

fn apply(cl: &mut Cluster, out: &mut String, row: &Row) {
    match row.kind {
        "vattu-pre" => {
            // The ra-vattu belongs to the next base consonant, not the open syllable.
            if cl.open {
                cl.flush(out);
            }
            cl.pre_ra = true;
        }
        "vattu" => {
            if cl.open {
                let (stem, vowel, mods) = split_value(row.value);
                cl.last_vattu = Some((cl.stem.len(), row.value == "\u{0C4D}\u{0C2F}"));
                cl.stem.push_str(stem);
                if cl.vowel.is_empty() {
                    cl.vowel.push_str(vowel);
                }
                cl.mods.push_str(mods);
            } else {
                cl.flush(out);
                out.push_str(row.value);
            }
        }
        "consonant" | "conjunct" | "half" => {
            let pre = cl.pre_ra && !cl.open;
            if !pre {
                cl.flush(out);
            }
            cl.start(row.value, pre);
        }
        "mod" => {
            if cl.open {
                cl.mods.push_str(row.value);
            } else {
                cl.flush(out);
                out.push_str(row.value);
            }
        }
        k if cl.open && k.starts_with("sign") => cl.vowel.push_str(row.value),
        _ => {
            cl.flush(out);
            out.push_str(row.value);
        }
    }
}

/// Encodes the consonant cluster starting at `chars[start]`; returns the next index.
fn encode_cluster(
    t: &Tables,
    chars: &[(usize, char)],
    start: usize,
    out: &mut Vec<u8>,
    unknown: &mut Vec<(usize, char)>,
) -> usize {
    let mut i = start;
    let mut cons: Vec<(usize, char)> = vec![chars[i]];
    i += 1;
    let mut halant = false;
    // consonant (virama consonant)* [virama]
    loop {
        let mut j = i;
        while j < chars.len() && is_joiner(chars[j].1) {
            j += 1;
        }
        if j < chars.len() && chars[j].1 == VIRAMA {
            let mut k = j + 1;
            while k < chars.len() && is_joiner(chars[k].1) {
                k += 1;
            }
            if k < chars.len() && is_consonant(chars[k].1) {
                cons.push(chars[k]);
                i = k + 1;
                continue;
            }
            halant = true;
            i = j + 1;
        }
        break;
    }
    let mut vowel: Option<char> = None;
    if !halant && i < chars.len() && is_vowel_sign(chars[i].1) {
        let mut v = chars[i].1;
        i += 1;
        if v == '\u{0C46}' && chars.get(i).map(|x| x.1) == Some('\u{0C56}') {
            v = '\u{0C48}';
            i += 1;
        }
        vowel = Some(v);
    }
    let mut mods = Vec::new();
    if !halant {
        while i < chars.len() && is_mod(chars[i].1) {
            mods.push(chars[i]);
            i += 1;
        }
    }

    let stem_of = |n: usize| -> String {
        let mut s = String::new();
        for (k, &(_, c)) in cons[..n].iter().enumerate() {
            if k > 0 {
                s.push(VIRAMA);
            }
            s.push(c);
        }
        s
    };

    let mut base: Option<(usize, Vec<u8>)> = None;
    if halant {
        for n in (1..=cons.len()).rev() {
            let key = format!("{}{VIRAMA}", stem_of(n));
            if let Some(b) = t.bytes_for(&key) {
                base = Some((n, b.to_vec()));
                break;
            }
        }
        if base.is_none() {
            // No pollu glyph: write the syllable without its virama.
            unknown.push((chars[i - 1].0, VIRAMA));
        }
    }
    if base.is_none() {
        for n in (1..=cons.len()).rev() {
            let mut key = stem_of(n);
            if let Some(v) = vowel {
                key.push(v);
            }
            if let Some(row) = t.row_for(&key) {
                if row.pref == "bare" && !mods.is_empty() {
                    continue;
                }
                base = Some((n, row.bytes.clone()));
                break;
            }
        }
    }
    if base.is_none() {
        // No glyph for the base with this vowel sign: base consonant plus the bare sign.
        let key = cons[0].1.to_string();
        if let Some(b) = t.bytes_for(&key) {
            let mut bytes = b.to_vec();
            if let Some(v) = vowel {
                match t.bytes_for(&v.to_string()) {
                    Some(sign) => bytes.extend_from_slice(sign),
                    None => unknown.push((chars[i - 1].0, v)),
                }
            }
            base = Some((1, bytes));
        }
    }
    let Some((n, base_bytes)) = base else {
        for &(o, c) in &cons {
            unknown.push((o, c));
        }
        return i;
    };

    // The remaining consonants are vattus, grouped by the longest table match.
    let mut pre: Vec<u8> = Vec::new();
    let mut post: Vec<u8> = Vec::new();
    let mut k = n;
    while k < cons.len() {
        let mut matched = false;
        for e in (k + 1..=cons.len()).rev() {
            let mut key = String::new();
            for &(_, c) in &cons[k..e] {
                key.push(VIRAMA);
                key.push(c);
            }
            if let Some(&row) = t.by_value.get(key.as_str()) {
                let r = &t.rows[row];
                if r.kind == "vattu-pre" {
                    pre.extend_from_slice(&r.bytes);
                } else {
                    post.extend_from_slice(&r.bytes);
                }
                k = e;
                matched = true;
                break;
            }
        }
        if !matched {
            // No vattu glyph: fall back to the full consonant glyph.
            let (o, c) = cons[k];
            match t.bytes_for(&c.to_string()) {
                Some(b) => post.extend_from_slice(b),
                None => unknown.push((o, c)),
            }
            k += 1;
        }
    }
    out.extend_from_slice(&pre);
    out.extend_from_slice(&base_bytes);
    out.extend_from_slice(&post);
    for &(o, m) in &mods {
        match t.bytes_for(&m.to_string()) {
            Some(b) => out.extend_from_slice(b),
            None => unknown.push((o, m)),
        }
    }
    i
}
