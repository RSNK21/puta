//! Nalanda / Nalandagar (IAST) <-> Unicode Latin: a port of BV Mudrana's Nalanda
//! converter (by the repository owner). Accents are zero-width dead-key glyphs typed
//! before the letter they sit on, each in a capital-height and a lower-case version.

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use crate::cp1252::units;
use crate::decode::Conversion;
use crate::table::{Kind, Prefer, Table};

pub(crate) fn decode_str(table: &Table, text: &str) -> Conversion {
    let mut lit: HashMap<u8, &str> = HashMap::new();
    let mut acc: HashMap<u8, &str> = HashMap::new();
    for r in &table.rows {
        let Some(&b) = r.key.first() else { continue };
        match r.kind {
            Kind::Accent => {
                acc.entry(b).or_insert(&r.value);
            }
            Kind::Literal | Kind::Ignore => {
                lit.entry(b).or_insert(&r.value);
            }
            _ => {}
        }
    }
    let mut out = String::new();
    let mut pending = String::new();
    let mut unknown = Vec::new();
    for (offset, unit) in units(text) {
        if let Some(a) = unit.byte().and_then(|b| acc.get(&b)) {
            pending.push_str(a);
            continue;
        }
        match unit.byte().and_then(|b| lit.get(&b)) {
            Some(v) => out.push_str(v),
            None => {
                let c = unit.char();
                if let (Some(b), false) = (unit.byte(), c.is_whitespace() || c.is_ascii()) {
                    unknown.push((offset, b));
                }
                out.push(c);
            }
        }
        out.push_str(&pending);
        pending.clear();
    }
    out.push_str(&pending);
    Conversion { text: out.nfc().collect(), unknown, unencodable: Vec::new(), malformed: Vec::new() }
}

pub(crate) fn encode_str(table: &Table, text: &str) -> Conversion<Vec<u8>> {
    let mut back: HashMap<String, u8> = HashMap::new();
    let mut cap: HashMap<char, u8> = HashMap::new();
    let mut lower: HashMap<char, u8> = HashMap::new();
    for r in &table.rows {
        let Some(&b) = r.key.first() else { continue };
        match (r.kind, &r.prefer) {
            (Kind::Literal, _) if !r.value.is_empty() => {
                back.entry(r.value.nfc().collect()).or_insert(b);
            }
            (Kind::Accent, Prefer::Cap) => {
                cap.extend(r.value.chars().next().map(|c| (c, b)));
            }
            (Kind::Accent, Prefer::Lower) => {
                lower.extend(r.value.chars().next().map(|c| (c, b)));
            }
            _ => {}
        }
    }
    let t: Vec<(usize, char)> = text.nfc().collect::<String>().char_indices().collect();
    let mut out = Vec::new();
    let mut unencodable = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let hit = (1..=3.min(t.len() - i)).rev().find_map(|n| {
            let s: String = t[i..i + n].iter().map(|&(_, c)| c).collect();
            back.get(&s).map(|&b| (b, n))
        });
        if let Some((b, n)) = hit {
            out.push(b);
            i += n;
            continue;
        }
        // A letter with accents the font has no glyph for: the accents, then the letter.
        let (o, c) = t[i];
        let d: Vec<char> = c.nfd().collect();
        let base = d[0];
        let tall = base.is_uppercase() || "bdfhklt".contains(base);
        let mut ok = true;
        let mut bytes = Vec::new();
        for m in &d[1..] {
            match (tall.then(|| cap.get(m)).flatten()).or_else(|| lower.get(m)) {
                Some(&b) => bytes.push(b),
                None => ok = false,
            }
        }
        match back.get(&base.to_string()) {
            Some(&b) if ok => {
                out.extend(bytes);
                out.push(b);
            }
            _ => unencodable.push((o, c)),
        }
        i += 1;
    }
    Conversion { text: out, unknown: Vec::new(), unencodable, malformed: Vec::new() }
}
