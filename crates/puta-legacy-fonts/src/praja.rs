//! Prajavani's Praja layout (Praja, Praja_Medium, Praja_Bold, Praja_Demi, Praja_Light).
//!
//! Ported from BV Mudrana's `bv-legacy-converters.js` (praja2unicode), © Brahmavidya,
//! by permission of the repository owner. The glyph data is in `tables/kn-praja.tsv`
//! (kinds documented in its header); this file holds the syllable assembler (Praja to
//! Unicode) and the syllable writer (Unicode to Praja).

use std::collections::HashMap;
use std::sync::OnceLock;

use unicode_normalization::{is_nfc, UnicodeNormalization};

use crate::{cp1252, table, Codec, Completeness, Conversion, Encoding, Script};

const TABLE: &str = include_str!("../tables/kn-praja.tsv");

const VIRAMA: &str = "\u{0CCD}";
const ZWNJ: char = '\u{200C}';
const ZWJ: char = '\u{200D}';

/// Consonants whose ottakshara-less form has a descender: their u / uu hooks differ.
const DESC_TAIL: [char; 3] = ['ಪ', 'ಫ', 'ವ'];

/// Vowel-sign names used by the encoder, in the order of the Unicode signs.
const VOWEL_SIGNS: [(char, &str); 14] = [
    ('ಾ', "aa"),
    ('ಿ', "i"),
    ('ೀ', "ii"),
    ('ು', "u"),
    ('ೂ', "uu"),
    ('ೃ', "r"),
    ('ೄ', "rr"),
    ('ೆ', "e"),
    ('ೇ', "ee"),
    ('ೈ', "ai"),
    ('ೊ', "o"),
    ('ೋ', "oo"),
    ('ೌ', "au"),
    ('್', "vir"),
];

/// The aspirate of a consonant, when a tick turns one into the other.
fn aspirate(c: char) -> Option<char> {
    Some(match c {
        'ಪ' | 'ಫ' => 'ಫ',
        'ದ' | 'ಧ' => 'ಧ',
        'ಡ' | 'ಢ' => 'ಢ',
        'ಬ' | 'ಭ' => 'ಭ',
        'ಠ' | 'ಥ' => 'ಥ',
        'ಚ' | 'ಛ' => 'ಛ',
        'ಘ' => 'ಘ',
        'ಝ' => 'ಝ',
        _ => return None,
    })
}

/// A piece of a vowel sign, as the font draws it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Aa,
    Au,
    U,
    Uu,
    R,
    Rr,
    Len,
    Ai,
    I,
    E,
    Vir,
    /// The ೂ stroke that, after ಋ, makes ೠ.
    UuArm,
}

impl Part {
    fn from_name(name: &str) -> Option<Part> {
        Some(match name {
            "aa" => Part::Aa,
            "au" => Part::Au,
            "u" => Part::U,
            "uu" => Part::Uu,
            "r" => Part::R,
            "rr" => Part::Rr,
            "len" => Part::Len,
            "ai" => Part::Ai,
            "i" => Part::I,
            "e" => Part::E,
            "vir" => Part::Vir,
            _ => return None,
        })
    }

    fn sign(self) -> &'static str {
        match self {
            Part::Aa => "ಾ",
            Part::Au => "ೌ",
            Part::U => "ು",
            Part::Uu => "ೂ",
            Part::R => "ೃ",
            Part::Rr => "ೄ",
            Part::Len => "ೕ",
            Part::Ai => "ೖ",
            Part::I => "ಿ",
            Part::E => "ೆ",
            Part::Vir => VIRAMA,
            Part::UuArm => "",
        }
    }
}

/// What one legacy glyph code means.
#[derive(Clone, Debug)]
enum Tok {
    Iv(&'static str),
    Ri,
    Anu,
    Mod(&'static str),
    Txt(&'static str),
    C(char),
    Ci(char),
    Ce(char),
    Va,
    Vai,
    Ya,
    Yai,
    Yae,
    Zha,
    Zr,
    Tail,
    V(Part),
    Arm,
    ArmI,
    ArmAa,
    Oo,
    OoD,
    Tick,
    TickS,
    Dot,
    Reph(bool),
    Sub(Vec<char>),
    Skip,
    /// A byte the table does not know; kept as its Windows-1252 character.
    Raw(u8),
}

/// Glyphs drawn left and right of an ottakshara.
type Glyphs = (Vec<u8>, Vec<u8>);

#[derive(Default)]
struct Forms {
    b: Vec<u8>,
    f: Vec<u8>,
    i: Vec<u8>,
}

/// The table, indexed for both directions.
struct Tables {
    tokens: Vec<Vec<Tok>>,
    forms: HashMap<char, Forms>,
    /// (consonant, vowel name) -> (left glyphs, right glyphs).
    special: HashMap<(char, &'static str), Glyphs>,
    ottu: HashMap<char, Vec<u8>>,
    ottu_pair: HashMap<(char, char), Vec<u8>>,
    merge: HashMap<(u8, u8), u8>,
    vowels: HashMap<char, Vec<u8>>,
    glyph: HashMap<String, u8>,
    /// Digits and punctuation written as one glyph.
    text: HashMap<char, u8>,
    anusvara: u8,
    visarga: u8,
}

fn value_char(row: &table::Row) -> char {
    match row.value.chars().next() {
        Some(c) => c,
        None => panic!("kn-praja.tsv line {}: value expected", row.line),
    }
}

fn hex_list(s: &str, line: usize) -> Vec<u8> {
    s.split_whitespace()
        .map(|t| match u8::from_str_radix(t, 16) {
            Ok(b) => b,
            Err(_) => panic!("kn-praja.tsv line {line}: bad hex {t:?}"),
        })
        .collect()
}

fn vowel_name(name: &str, line: usize) -> &'static str {
    match VOWEL_SIGNS.iter().find(|(_, n)| *n == name) {
        Some((_, n)) => n,
        None if name.is_empty() => "",
        None => panic!("kn-praja.tsv line {line}: unknown vowel {name:?}"),
    }
}

impl Tables {
    fn build() -> Tables {
        let mut t = Tables {
            tokens: vec![Vec::new(); 256],
            forms: HashMap::new(),
            special: HashMap::new(),
            ottu: HashMap::new(),
            ottu_pair: HashMap::new(),
            merge: HashMap::new(),
            vowels: HashMap::new(),
            glyph: HashMap::new(),
            text: HashMap::new(),
            anusvara: 0,
            visarga: 0,
        };
        for row in table::builtin(TABLE) {
            let b = row.bytes[0];
            let slot = usize::from(b);
            match row.kind {
                "vowel" => t.tokens[slot].push(Tok::Iv(row.value)),
                "mod" => {
                    t.visarga = b;
                    t.tokens[slot].push(Tok::Mod(row.value));
                }
                "ri" => t.tokens[slot].push(Tok::Ri),
                "anusvara" => {
                    t.anusvara = b;
                    t.tokens[slot].push(Tok::Anu);
                }
                "digit" | "punct" | "spacer" => {
                    t.text.insert(value_char(&row), b);
                    t.tokens[slot].push(Tok::Txt(row.value));
                }
                "consonant" => t.tokens[slot].push(Tok::C(value_char(&row))),
                "consonant-i" => t.tokens[slot].push(Tok::Ci(value_char(&row))),
                "consonant-e" => t.tokens[slot].push(Tok::Ce(value_char(&row))),
                "va" => t.tokens[slot].push(Tok::Va),
                "va-i" => t.tokens[slot].push(Tok::Vai),
                "ya" => t.tokens[slot].push(Tok::Ya),
                "ya-i" => t.tokens[slot].push(Tok::Yai),
                "ya-e" => t.tokens[slot].push(Tok::Yae),
                "zha" => t.tokens[slot].push(Tok::Zha),
                "zr" => t.tokens[slot].push(Tok::Zr),
                "tail" => t.tokens[slot].push(Tok::Tail),
                "sign" => match Part::from_name(row.pref) {
                    Some(p) => t.tokens[slot].push(Tok::V(p)),
                    None => panic!("kn-praja.tsv line {}: unknown sign part", row.line),
                },
                "arm" => t.tokens[slot].push(Tok::Arm),
                "arm-i" => t.tokens[slot].push(Tok::ArmI),
                "arm-aa" => t.tokens[slot].push(Tok::ArmAa),
                "oo" => t.tokens[slot].push(Tok::Oo),
                "oo-d" => t.tokens[slot].push(Tok::OoD),
                "tick" => t.tokens[slot].push(Tok::Tick),
                "tick-s" => t.tokens[slot].push(Tok::TickS),
                "dot" => t.tokens[slot].push(Tok::Dot),
                "reph" => t.tokens[slot].push(Tok::Reph(false)),
                "reph-len" => t.tokens[slot].push(Tok::Reph(true)),
                "ottu" => t.tokens[slot].push(Tok::Sub(row.value.chars().collect())),
                "ignore" => t.tokens[slot].push(Tok::Skip),
                "form-b" => t.forms.entry(value_char(&row)).or_default().b = row.bytes.clone(),
                "form-f" => t.forms.entry(value_char(&row)).or_default().f = row.bytes.clone(),
                "form-i" => t.forms.entry(value_char(&row)).or_default().i = row.bytes.clone(),
                "special" => {
                    let (vow, right) = match row.pref.split_once(" right=") {
                        Some((v, r)) => (v, hex_list(r, row.line)),
                        None => (row.pref, Vec::new()),
                    };
                    let name = vowel_name(vow.trim_start_matches("vowel="), row.line);
                    t.special
                        .insert((value_char(&row), name), (row.bytes.clone(), right));
                }
                "ottu-write" => {
                    let mut cs = row.value.chars();
                    match (cs.next(), cs.next()) {
                        (Some(c), None) => {
                            t.ottu.insert(c, row.bytes.clone());
                        }
                        (Some(c), Some(d)) => {
                            t.ottu_pair.insert((c, d), row.bytes.clone());
                        }
                        _ => panic!("kn-praja.tsv line {}: value expected", row.line),
                    }
                }
                "merge" => {
                    let pair = hex_list(row.pref, row.line);
                    if pair.len() != 2 {
                        panic!("kn-praja.tsv line {}: merge needs two glyphs", row.line);
                    }
                    t.merge.insert((pair[0], pair[1]), b);
                }
                "vowel-write" => {
                    t.vowels.insert(value_char(&row), row.bytes.clone());
                }
                "glyph" => {
                    t.glyph.insert(row.pref.to_string(), b);
                }
                other => panic!("kn-praja.tsv line {}: unknown kind {other}", row.line),
            }
        }
        for (b, s) in [(9u8, "\t"), (10, "\n"), (13, "\r")] {
            t.tokens[usize::from(b)].push(Tok::Txt(s));
        }
        t.check();
        t
    }

    /// A built-in table that lacks an entry the encoder needs is a bug.
    fn check(&self) {
        for c in self.forms.keys() {
            let f = &self.forms[c];
            assert!(
                !f.b.is_empty() && !f.f.is_empty() && !f.i.is_empty(),
                "forms {c}"
            );
        }
        for c in ['ಮ', 'ಯ', 'ಝ'] {
            for (_, v) in VOWEL_SIGNS {
                assert!(self.special.contains_key(&(c, v)), "special {c} {v}");
            }
            assert!(self.special.contains_key(&(c, "")), "special {c}");
        }
        for name in [
            "aa", "e", "au", "vir", "u", "u-desc", "uu", "uu-desc", "r", "rr", "ai", "len",
        ] {
            assert!(self.glyph.contains_key(name), "glyph {name}");
        }
        assert!(self.anusvara != 0 && self.visarga != 0);
    }

    fn is_consonant(&self, c: char) -> bool {
        self.forms.contains_key(&c) || matches!(c, 'ಮ' | 'ಯ' | 'ಝ')
    }

    fn glyph(&self, name: &str) -> u8 {
        self.glyph.get(name).copied().unwrap_or(0)
    }

    /// The glyphs for consonant `c` with vowel sign `v`: the part drawn on the left
    /// (including the consonant) and the part drawn on the right of any ottakshara.
    fn cons_vowel(&self, c: char, v: &str) -> Glyphs {
        if let Some((l, r)) = self.special.get(&(c, vowel_name(v, 0))) {
            return (l.clone(), r.clone());
        }
        let Some(f) = self.forms.get(&c) else {
            return (Vec::new(), Vec::new());
        };
        let desc = DESC_TAIL.contains(&c);
        let u = self.glyph(if desc { "u-desc" } else { "u" });
        let uu = self.glyph(if desc { "uu-desc" } else { "uu" });
        let (aa, e, au, vir) = (
            self.glyph("aa"),
            self.glyph("e"),
            self.glyph("au"),
            self.glyph("vir"),
        );
        let (r, rr, ai, len) = (
            self.glyph("r"),
            self.glyph("rr"),
            self.glyph("ai"),
            self.glyph("len"),
        );
        let with = |mut x: Vec<u8>, y: u8| {
            x.push(y);
            x
        };
        match v {
            "aa" => (with(f.b.clone(), aa), vec![]),
            "i" => (f.i.clone(), vec![]),
            "ii" => (f.i.clone(), vec![len]),
            "u" => (f.f.clone(), vec![u]),
            "uu" => (f.f.clone(), vec![uu]),
            "r" => (f.f.clone(), vec![r]),
            "rr" => (f.f.clone(), vec![rr]),
            "e" => (with(f.b.clone(), e), vec![]),
            "ee" => (with(f.b.clone(), e), vec![len]),
            "ai" => (with(f.b.clone(), e), vec![ai]),
            "o" => (with(f.b.clone(), e), vec![uu]),
            "oo" => (with(f.b.clone(), e), vec![uu, len]),
            "au" => (with(f.b.clone(), au), vec![]),
            "vir" => (with(f.b.clone(), vir), vec![]),
            _ => (f.f.clone(), vec![]),
        }
    }

    fn subs_to_praja(&self, subs: &[char]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < subs.len() {
            if let Some(next) = subs.get(i + 1) {
                if let Some(g) = self.ottu_pair.get(&(subs[i], *next)) {
                    out.extend_from_slice(g);
                    i += 2;
                    continue;
                }
            }
            if let Some(g) = self.ottu.get(&subs[i]) {
                out.extend_from_slice(g);
            }
            i += 1;
        }
        out
    }

    fn syllable_to_praja(&self, base: char, subs: &[char], vowel: &str, reph: bool) -> Vec<u8> {
        let len = self.glyph("len");
        let mut seq: Vec<u8>;
        if base == 'ಜ' && subs.first() == Some(&'ಞ') {
            let rest = &subs[1..];
            let (left, right): (Vec<u8>, Vec<u8>) = match vowel {
                "" => (vec![0x51], vec![]),
                "i" | "ii" => (vec![0x67], if vowel == "ii" { vec![len] } else { vec![] }),
                _ => {
                    let (l, r) = self.cons_vowel('ಜ', vowel);
                    let first = if l.first() == Some(&0xD8) { 0x46 } else { 0x51 };
                    let mut left = vec![first];
                    left.extend(l.iter().skip(1));
                    (left, r)
                }
            };
            seq = left;
            seq.extend(self.subs_to_praja(rest));
            seq.extend(right);
        } else if base == 'ಶ' && subs == ['ರ'] && (vowel == "i" || vowel == "ii") {
            seq = vec![0xE1];
            if vowel == "ii" {
                seq.push(len);
            }
        } else {
            let (l, r) = self.cons_vowel(base, vowel);
            // the short u-hook sits before the ottakshara; other right-hand signs follow it
            let hook = r.first() == Some(&0x22) && !subs.is_empty();
            seq = l;
            if hook {
                seq.push(0x22);
            }
            seq.extend(self.subs_to_praja(subs));
            seq.extend(r.iter().skip(usize::from(hook)));
        }
        // ottakshara + vocalic-r / ai-length pieces that Praja draws as one glyph
        for k in 0..seq.len().saturating_sub(1) {
            if let Some(&g) = self.merge.get(&(seq[k], seq[k + 1])) {
                seq.splice(k..k + 2, [g]);
                break;
            }
        }
        if reph {
            if seq.last() == Some(&len) {
                if let Some(last) = seq.last_mut() {
                    *last = 0xE7;
                }
            } else {
                seq.push(0x7E);
            }
        }
        seq
    }
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(Tables::build)
}

// ---- Praja -> Unicode ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    C,
    Va,
    Ya,
    Zr,
    Ri,
}

/// One syllable being assembled.
struct Syl {
    kind: Kind,
    base: char,
    armed: bool,
    parts: Vec<Part>,
    subs: Vec<char>,
    subtick: Vec<bool>,
    reph: bool,
    tick: bool,
    dot: bool,
    mods: String,
}

impl Syl {
    fn new(kind: Kind, base: char) -> Syl {
        Syl {
            kind,
            base,
            armed: false,
            parts: Vec::new(),
            subs: Vec::new(),
            subtick: Vec::new(),
            reph: false,
            tick: false,
            dot: false,
            mods: String::new(),
        }
    }

    fn needs_arm(&self) -> bool {
        !self.armed && self.kind != Kind::C
    }

    fn render(&self) -> String {
        let mut base = match self.kind {
            Kind::Va if self.armed => 'ಮ',
            Kind::Va => 'ವ',
            Kind::Ya => 'ಯ',
            Kind::Zr => 'ಝ',
            Kind::Ri if self.parts.contains(&Part::UuArm) => 'ೠ',
            Kind::Ri => 'ಋ',
            Kind::C => self.base,
        };
        if self.kind == Kind::C {
            if self.dot && base == 'ರ' {
                base = 'ಠ';
            } else if self.dot && (base == 'ದ' || base == 'ಧ') {
                base = 'ಥ';
            }
            if self.tick {
                if let Some(a) = aspirate(base) {
                    base = a;
                }
            }
        }
        let mut out = String::new();
        if self.reph {
            out.push_str("ರ್");
        }
        out.push(base);
        for (i, &s) in self.subs.iter().enumerate() {
            out.push_str(VIRAMA);
            let ticked = self.subtick.get(i).copied().unwrap_or(false);
            out.push(if ticked { aspirate(s).unwrap_or(s) } else { s });
        }
        if self.kind != Kind::Ri {
            out.push_str(&compose_vowel(&self.parts));
        }
        out.push_str(&self.mods);
        out
    }
}

fn compose_vowel(parts: &[Part]) -> String {
    let p: Vec<Part> = parts
        .iter()
        .copied()
        .filter(|x| *x != Part::UuArm)
        .collect();
    if p.is_empty() {
        return String::new();
    }
    let has = |x: Part| p.contains(&x);
    let (sign, used): (&str, &[Part]) = if has(Part::Vir) {
        (VIRAMA, &[Part::Vir])
    } else if has(Part::I) {
        if has(Part::Len) {
            ("ೀ", &[Part::I, Part::Len])
        } else {
            ("ಿ", &[Part::I])
        }
    } else if has(Part::E) {
        if has(Part::Uu) {
            if has(Part::Len) {
                ("ೋ", &[Part::E, Part::Uu, Part::Len])
            } else {
                ("ೊ", &[Part::E, Part::Uu])
            }
        } else if has(Part::Ai) {
            ("ೈ", &[Part::E, Part::Ai])
        } else if has(Part::Len) {
            ("ೇ", &[Part::E, Part::Len])
        } else {
            ("ೆ", &[Part::E])
        }
    } else {
        ("", &[])
    };
    let mut out = String::from(sign);
    let mut seen: Vec<Part> = Vec::new();
    for x in p {
        if used.contains(&x) || seen.contains(&x) {
            continue;
        }
        seen.push(x);
        out.push_str(x.sign());
    }
    out
}

/// A modifier glyph with no syllable to attach to.
fn stray(tok: &Tok) -> String {
    match tok {
        Tok::V(p) => compose_vowel(&[*p]),
        Tok::Arm | Tok::ArmI => "ು".to_string(),
        Tok::ArmAa => "ಾ".to_string(),
        Tok::Oo | Tok::OoD => "ೂ".to_string(),
        Tok::Sub(v) => v.iter().map(|s| format!("{VIRAMA}{s}")).collect(),
        Tok::Reph(_) => "ರ್".to_string(),
        _ => String::new(),
    }
}

#[derive(Default)]
struct Assembler {
    out: String,
    cur: Option<Syl>,
}

impl Assembler {
    fn flush(&mut self) {
        if let Some(s) = self.cur.take() {
            self.out.push_str(&s.render());
        }
    }

    fn start(&mut self, kind: Kind, base: char) -> &mut Syl {
        self.flush();
        self.cur.insert(Syl::new(kind, base))
    }

    fn push_text(&mut self, s: &str) {
        self.flush();
        self.out.push_str(s);
    }
}

fn decode_bytes(bytes: &[u8]) -> Conversion {
    let t = tables();
    let mut toks: Vec<Tok> = Vec::with_capacity(bytes.len());
    let mut unknown = Vec::new();
    for (off, &b) in bytes.iter().enumerate() {
        let list = &t.tokens[usize::from(b)];
        if list.is_empty() {
            unknown.push((off, b));
            toks.push(Tok::Raw(b));
        } else {
            toks.extend(list.iter().cloned());
        }
    }
    let mut a = Assembler::default();
    for (i, tok) in toks.iter().enumerate() {
        let next_is_arm = matches!(toks.get(i + 1), Some(Tok::ArmI | Tok::ArmAa));
        match tok {
            Tok::C(c) => {
                a.start(Kind::C, *c);
            }
            Tok::Ci(c) => a.start(Kind::C, *c).parts.push(Part::I),
            Tok::Ce(c) => a.start(Kind::C, *c).parts.push(Part::E),
            Tok::Va => {
                a.start(Kind::Va, ' ');
            }
            Tok::Vai => a.start(Kind::Va, ' ').parts.push(Part::I),
            Tok::Ya => {
                a.start(Kind::Ya, ' ');
            }
            Tok::Yai => a.start(Kind::Ya, ' ').parts.push(Part::I),
            Tok::Yae => a.start(Kind::Ya, ' ').parts.push(Part::E),
            Tok::Zha => a.start(Kind::Zr, ' ').armed = true,
            Tok::Zr => match a.cur.as_mut() {
                Some(c) if c.kind == Kind::C && c.base == 'ರ' && c.subs.is_empty() => {
                    c.kind = Kind::Zr;
                    c.base = 'ಝ';
                }
                _ => {
                    a.start(Kind::Zr, ' ');
                }
            },
            Tok::Ri => {
                a.start(Kind::Ri, ' ');
            }
            Tok::Anu => {
                if next_is_arm {
                    a.start(Kind::Ya, ' ');
                } else if let Some(c) = a.cur.as_mut() {
                    c.mods.push('ಂ');
                } else {
                    a.out.push('ಂ');
                }
            }
            Tok::Mod(m) => match a.cur.as_mut() {
                Some(c) => c.mods.push_str(m),
                None => a.out.push_str(m),
            },
            Tok::Iv(v) | Tok::Txt(v) => a.push_text(v),
            Tok::Raw(b) => a.push_text(&cp1252::to_char(*b).to_string()),
            Tok::Skip | Tok::Tail => {}
            other => match a.cur.as_mut() {
                None => a.out.push_str(&stray(other)),
                Some(c) => apply_mark(c, other),
            },
        }
    }
    a.flush();
    Conversion {
        text: a.out.nfc().collect(),
        unknown,
    }
}

/// A modifier glyph that follows a syllable.
fn apply_mark(cur: &mut Syl, tok: &Tok) {
    match tok {
        Tok::V(p) => cur.parts.push(*p),
        Tok::Arm | Tok::ArmI => {
            if cur.needs_arm() {
                cur.armed = true;
            } else {
                cur.parts.push(Part::U);
            }
        }
        Tok::ArmAa => {
            if cur.needs_arm() {
                cur.armed = true;
            }
            cur.parts.push(Part::Aa);
        }
        Tok::Oo => {
            let has_e = cur.parts.contains(&Part::E);
            if cur.kind == Kind::Ri && !cur.armed {
                cur.armed = true;
                cur.parts.push(Part::UuArm);
            } else if matches!(cur.kind, Kind::Va | Kind::Ya | Kind::Zr) && !cur.armed && has_e {
                cur.armed = true;
                cur.parts.push(Part::Uu);
            } else {
                cur.parts.push(Part::Uu);
            }
        }
        Tok::OoD => cur.parts.push(Part::Uu),
        Tok::Tick => {
            if !cur.subs.is_empty() && cur.kind == Kind::C && aspirate(cur.base).is_none() {
                set_last_subtick(cur);
            } else {
                cur.tick = true;
            }
        }
        Tok::TickS => {
            if cur.subs.is_empty() {
                cur.tick = true;
            } else {
                set_last_subtick(cur);
            }
        }
        Tok::Dot => cur.dot = true,
        Tok::Sub(v) => {
            for s in v {
                cur.subs.push(*s);
                cur.subtick.push(false);
            }
        }
        Tok::Reph(len) => {
            cur.reph = true;
            if *len {
                cur.parts.push(Part::Len);
            }
        }
        _ => {}
    }
}

fn set_last_subtick(cur: &mut Syl) {
    if let Some(last) = cur.subtick.last_mut() {
        *last = true;
    }
}

// ---- Unicode -> Praja ----

fn encode_text(text: &str) -> Conversion<Vec<u8>, char> {
    let t = tables();
    let normalized;
    let text = if is_nfc(text) {
        text
    } else {
        // offsets in `unknown` then refer to the normalised text
        normalized = text.nfc().collect::<String>();
        normalized.as_str()
    };
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let n = chars.len();
    let at = |k: usize| chars.get(k).map_or('\0', |&(_, c)| c);
    let mut out: Vec<u8> = Vec::with_capacity(n * 2);
    let mut unknown = Vec::new();
    let mut i = 0;
    while i < n {
        let ch = at(i);
        let mut j = i;
        let mut reph = false;
        if ch == 'ರ' && j + 2 < n && at(j + 1) == '್' && t.is_consonant(at(j + 2)) {
            reph = true;
            j += 2;
        }
        if t.is_consonant(at(j)) {
            let base = at(j);
            j += 1;
            let mut subs = Vec::new();
            while j + 1 < n && at(j) == '್' && t.is_consonant(at(j + 1)) {
                subs.push(at(j + 1));
                j += 2;
            }
            let mut vowel = "";
            if let Some((_, name)) = VOWEL_SIGNS.iter().find(|(c, _)| *c == at(j)) {
                vowel = name;
                j += 1;
            }
            out.extend(t.syllable_to_praja(base, &subs, vowel, reph));
            while j < n && (at(j) == 'ಂ' || at(j) == 'ಃ') {
                out.push(if at(j) == 'ಂ' {
                    t.anusvara
                } else {
                    t.visarga
                });
                j += 1;
            }
            i = j;
            continue;
        }
        if let Some(g) = t.vowels.get(&ch) {
            out.extend_from_slice(g);
        } else if ch == 'ಂ' {
            out.push(t.anusvara);
        } else if ch == 'ಃ' {
            out.push(t.visarga);
        } else if let Some(&g) = t.text.get(&ch).filter(|_| ch != ' ') {
            out.push(g);
        } else if matches!(ch, ' ' | '\t' | '\r' | '\n') {
            out.push(ch as u8);
        } else if let Some((_, name)) = VOWEL_SIGNS.iter().find(|(c, _)| *c == ch) {
            let (l, r) = t.cons_vowel('ಕ', name);
            out.extend(l.iter().skip(1));
            out.extend(r);
        } else if ch != ZWNJ && ch != ZWJ {
            match cp1252::to_byte(ch) {
                Some(b) => out.push(b),
                None => unknown.push((chars[i].0, ch)),
            }
        }
        i += 1;
    }
    Conversion { text: out, unknown }
}

struct Praja;

impl Codec for Praja {
    fn decode(&self, bytes: &[u8]) -> Conversion {
        decode_bytes(bytes)
    }

    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        encode_text(text)
    }
}

static PRAJA: Praja = Praja;

pub(crate) fn encoding() -> Option<Encoding> {
    Some(Encoding {
        id: "praja",
        display_name: "Praja (Prajavani)",
        script: Script::Kannada,
        font_names: &["praja*"],
        completeness: Completeness::Partial,
        source:
            "BV Mudrana praja2unicode (Brahmavidya), ported by permission of the repository owner",
        table: TABLE,
        codec: &PRAJA,
    })
}
