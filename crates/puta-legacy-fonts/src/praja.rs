//! Praja (Prajavani) <-> Unicode Kannada: a port of BV Mudrana's praja2unicode.js
//! v1.0.1 (by the repository owner). Praja draws each consonant in 3 shapes (B
//! bare, F with head stroke, I with the i sign) and arms ಮ, ಯ, ಝ and ಋ with the
//! pieces that follow, so it has its own assembler. Data: `tables/praja.tsv`.

use std::collections::HashMap;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

use crate::cp1252::{units, windows_1252_byte};
use crate::decode::Conversion;

#[derive(Clone, Debug)]
struct Token {
    kind: String,
    args: Vec<String>,
}

#[derive(Default)]
struct Data {
    tokens: HashMap<u8, Vec<Token>>,
    aspirate: HashMap<char, char>,
    forms: HashMap<char, [Vec<u8>; 3]>,
    desc_tail: Vec<char>,
    special: HashMap<(char, String), (Vec<u8>, Vec<u8>)>,
    sub: HashMap<char, Vec<u8>>,
    sub2: HashMap<String, Vec<u8>>,
    sub_sign: HashMap<(u8, u8), u8>,
    vowels: HashMap<char, Vec<u8>>,
}

const SOURCE: &str = include_str!("../tables/praja.tsv");

fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace().filter_map(|h| u8::from_str_radix(h, 16).ok()).collect()
}

fn first(s: &str) -> char {
    s.chars().next().unwrap_or('\0')
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut d = Data::default();
        for line in SOURCE.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let c: Vec<&str> = line.split('\t').collect();
            let col = |i: usize| c.get(i).copied().unwrap_or("");
            match col(0) {
                "token" => {
                    let byte = hex(col(1)).first().copied().unwrap_or(0);
                    let args = c
                        .iter()
                        .skip(3)
                        .map(|a| match *a {
                            "\\s" => " ".to_string(),
                            "\\t" => "\t".to_string(),
                            "\\n" => "\n".to_string(),
                            "\\r" => "\r".to_string(),
                            other => other.to_string(),
                        })
                        .collect();
                    d.tokens.entry(byte).or_default().push(Token { kind: col(2).to_string(), args });
                }
                "form" => {
                    let e = d.forms.entry(first(col(1))).or_default();
                    let i = match col(2) {
                        "B" => 0,
                        "F" => 1,
                        _ => 2,
                    };
                    e[i] = hex(col(3));
                }
                "special" => {
                    let v = if col(2) == "-" { String::new() } else { col(2).to_string() };
                    d.special.insert((first(col(1)), v), (hex(col(3)), hex(col(4))));
                }
                "desc-tail" => d.desc_tail.push(first(col(1))),
                "sub" => {
                    d.sub.insert(first(col(1)), hex(col(2)));
                }
                "sub2" => {
                    d.sub2.insert(col(1).to_string(), hex(col(2)));
                }
                "sub-sign" => {
                    let k = hex(col(1));
                    if let ([a, b], Some(&v)) = (k.as_slice(), hex(col(2)).first()) {
                        d.sub_sign.insert((*a, *b), v);
                    }
                }
                "vowel" => {
                    d.vowels.insert(first(col(1)), hex(col(2)));
                }
                "aspirate" => {
                    d.aspirate.insert(first(col(1)), first(col(2)));
                }
                _ => {}
            }
        }
        d
    })
}

// ------------------------------------------------------------ Praja -> Unicode

struct Syl {
    kind: &'static str,
    base: char,
    armed: bool,
    parts: Vec<String>,
    subs: Vec<char>,
    subtick: Vec<bool>,
    reph: bool,
    tick: bool,
    dot: bool,
    mods: String,
}

impl Syl {
    fn new(kind: &'static str, base: char) -> Self {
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
        matches!(self.kind, "VA" | "YA" | "ZR" | "RI") && !self.armed
    }

    fn has(&self, p: &str) -> bool {
        self.parts.iter().any(|x| x == p)
    }

    fn render(&self, d: &Data) -> String {
        let mut base = match self.kind {
            "VA" => {
                if self.armed {
                    'ಮ'
                } else {
                    'ವ'
                }
            }
            "YA" => 'ಯ',
            "ZR" => 'ಝ',
            "RI" => {
                if self.has("uu_arm") {
                    'ೠ'
                } else {
                    'ಋ'
                }
            }
            _ => self.base,
        };
        if self.kind == "C" {
            if self.dot && base == 'ರ' {
                base = 'ಠ';
            } else if self.dot && (base == 'ದ' || base == 'ಧ') {
                base = 'ಥ';
            }
            if self.tick {
                if let Some(&a) = d.aspirate.get(&base) {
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
            out.push('್');
            let tick = self.subtick.get(i).copied().unwrap_or(false);
            out.push(if tick { d.aspirate.get(&s).copied().unwrap_or(s) } else { s });
        }
        if self.kind != "RI" {
            out.push_str(&compose_vowel(&self.parts));
        }
        out.push_str(&self.mods);
        out
    }
}

fn single(p: &str) -> &'static str {
    match p {
        "aa" => "ಾ",
        "au" => "ೌ",
        "u" => "ು",
        "uu" => "ೂ",
        "r" => "ೃ",
        "rr" => "ೄ",
        "len" => "ೕ",
        "ai" => "ೖ",
        "i" => "ಿ",
        "e" => "ೆ",
        "vir" => "್",
        _ => "",
    }
}

fn compose_vowel(parts: &[String]) -> String {
    let p: Vec<&str> = parts.iter().map(String::as_str).filter(|&x| x != "uu_arm").collect();
    if p.is_empty() {
        return String::new();
    }
    let s = |x: &str| p.contains(&x);
    let (sign, used): (&str, &[&str]) = if s("vir") {
        ("್", &["vir"])
    } else if s("i") {
        if s("len") {
            ("ೀ", &["i", "len"])
        } else {
            ("ಿ", &["i"])
        }
    } else if s("e") {
        if s("uu") {
            if s("len") {
                ("ೋ", &["e", "uu", "len"])
            } else {
                ("ೊ", &["e", "uu"])
            }
        } else if s("ai") {
            ("ೈ", &["e", "ai"])
        } else if s("len") {
            ("ೇ", &["e", "len"])
        } else {
            ("ೆ", &["e"])
        }
    } else {
        ("", &[])
    };
    let mut out = sign.to_string();
    let mut seen: Vec<&str> = Vec::new();
    for x in p {
        if used.contains(&x) || seen.contains(&x) {
            continue;
        }
        seen.push(x);
        out.push_str(single(x));
    }
    out
}

fn stray(t: &Token) -> String {
    match t.kind.as_str() {
        "V" => compose_vowel(&t.args),
        "ARM" | "ARMI" => "ು".into(),
        "ARMAA" => "ಾ".into(),
        "OO" | "OOD" => "ೂ".into(),
        "SUB" => t.args.iter().map(|s| format!("್{s}")).collect(),
        "REPH" => "ರ್".into(),
        _ => String::new(),
    }
}

pub(crate) fn decode_str(text: &str) -> Conversion {
    let d = data();
    let mut toks: Vec<(usize, Option<u8>, Token)> = Vec::new();
    for (offset, unit) in units(text) {
        match unit.byte().and_then(|b| d.tokens.get(&b).map(|t| (b, t))) {
            Some((b, list)) => toks.extend(list.iter().map(|t| (offset, Some(b), t.clone()))),
            None => toks.push((offset, unit.byte(), Token { kind: "RAW".into(), args: vec![unit.char().to_string()] })),
        }
    }
    let mut out = String::new();
    let mut unknown = Vec::new();
    let mut malformed = Vec::new();
    let mut cur: Option<Syl> = None;
    let flush = |cur: &mut Option<Syl>, out: &mut String| {
        if let Some(s) = cur.take() {
            out.push_str(&s.render(d));
        }
    };
    let arg = |t: &Token| t.args.first().cloned().unwrap_or_default();
    for i in 0..toks.len() {
        let (offset, byte, tok) = &toks[i];
        let next = toks.get(i + 1).map(|t| t.2.kind.as_str());
        let k = tok.kind.as_str();
        let mut start = |kind: &'static str, base: char, part: Option<&str>, cur: &mut Option<Syl>, out: &mut String| {
            flush(cur, out);
            let mut s = Syl::new(kind, base);
            if let Some(p) = part {
                s.parts.push(p.into());
            }
            *cur = Some(s);
        };
        match k {
            "C" => start("C", first(&arg(tok)), None, &mut cur, &mut out),
            "CI" => start("C", first(&arg(tok)), Some("i"), &mut cur, &mut out),
            "CE" => start("C", first(&arg(tok)), Some("e"), &mut cur, &mut out),
            "VA" => start("VA", '\0', None, &mut cur, &mut out),
            "VAI" => start("VA", '\0', Some("i"), &mut cur, &mut out),
            "YA" => start("YA", '\0', None, &mut cur, &mut out),
            "YAI" => start("YA", '\0', Some("i"), &mut cur, &mut out),
            "YAE" => start("YA", '\0', Some("e"), &mut cur, &mut out),
            "ZHA" => {
                start("ZR", '\0', None, &mut cur, &mut out);
                if let Some(s) = cur.as_mut() {
                    s.armed = true;
                }
            }
            "ZR" => match cur.as_mut() {
                Some(s) if s.kind == "C" && s.base == 'ರ' && s.subs.is_empty() => {
                    s.kind = "ZR";
                    s.base = 'ಝ';
                }
                _ => start("ZR", '\0', None, &mut cur, &mut out),
            },
            "RI" => start("RI", '\0', None, &mut cur, &mut out),
            "ANU" => {
                if matches!(next, Some("ARMI" | "ARMAA")) {
                    start("YA", '\0', None, &mut cur, &mut out);
                } else if let Some(s) = cur.as_mut() {
                    s.mods.push('ಂ');
                } else {
                    out.push('ಂ');
                }
            }
            "MOD" => match cur.as_mut() {
                Some(s) => s.mods.push_str(&arg(tok)),
                None => out.push_str(&arg(tok)),
            },
            "IV" | "TXT" => {
                flush(&mut cur, &mut out);
                out.push_str(&arg(tok));
            }
            "RAW" => {
                flush(&mut cur, &mut out);
                let c = arg(tok);
                let ch = first(&c);
                let known = ch.is_whitespace() || ch.is_ascii_punctuation() || ch.is_ascii_digit() || ('\u{0C80}'..='\u{0CFF}').contains(&ch);
                if let (false, Some(b)) = (known, byte) {
                    unknown.push((*offset, *b));
                }
                out.push_str(&c);
            }
            "SKIP" | "T" => {}
            _ => {
                let Some(s) = cur.as_mut() else {
                    let st = stray(tok);
                    if st.is_empty() {
                        if let Some(b) = byte {
                            unknown.push((*offset, *b));
                        }
                    } else {
                        malformed.push(out.len()..out.len() + st.len());
                    }
                    out.push_str(&st);
                    continue;
                };
                match k {
                    "V" => s.parts.push(arg(tok)),
                    "ARM" | "ARMI" => {
                        if s.needs_arm() {
                            s.armed = true;
                        } else {
                            s.parts.push("u".into());
                        }
                    }
                    "ARMAA" => {
                        if s.needs_arm() {
                            s.armed = true;
                        }
                        s.parts.push("aa".into());
                    }
                    "OO" => {
                        if s.kind == "RI" && !s.armed {
                            s.armed = true;
                            s.parts.push("uu_arm".into());
                        } else if matches!(s.kind, "VA" | "YA" | "ZR") && !s.armed && s.has("e") {
                            s.armed = true;
                            s.parts.push("uu".into());
                        } else {
                            s.parts.push("uu".into());
                        }
                    }
                    "OOD" => s.parts.push("uu".into()),
                    "TICK" => {
                        if !s.subs.is_empty() && s.kind == "C" && !d.aspirate.contains_key(&s.base) {
                            if let Some(t) = s.subtick.last_mut() {
                                *t = true;
                            }
                        } else {
                            s.tick = true;
                        }
                    }
                    "STICK" => {
                        if let Some(t) = s.subtick.last_mut() {
                            *t = true;
                        } else {
                            s.tick = true;
                        }
                    }
                    "DOT" => s.dot = true,
                    "SUB" => {
                        for a in &tok.args {
                            s.subs.push(first(a));
                            s.subtick.push(false);
                        }
                    }
                    "REPH" => {
                        s.reph = true;
                        if arg(tok) == "true" {
                            s.parts.push("len".into());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    flush(&mut cur, &mut out);
    Conversion { text: out.nfc().collect(), unknown, unencodable: Vec::new(), malformed }
}

// ------------------------------------------------------------ Unicode -> Praja

fn vowel_name(c: char) -> Option<&'static str> {
    Some(match c {
        'ಾ' => "aa",
        'ಿ' => "i",
        'ೀ' => "ii",
        'ು' => "u",
        'ೂ' => "uu",
        'ೃ' => "r",
        'ೄ' => "rr",
        'ೆ' => "e",
        'ೇ' => "ee",
        'ೈ' => "ai",
        'ೊ' => "o",
        'ೋ' => "oo",
        'ೌ' => "au",
        '್' => "vir",
        _ => return None,
    })
}

fn cons_vowel_parts(d: &Data, c: char, v: &str) -> (Vec<u8>, Vec<u8>) {
    if let Some((l, r)) = d.special.get(&(c, v.to_string())) {
        return (l.clone(), r.clone());
    }
    let Some([b, f, i]) = d.forms.get(&c) else {
        return (Vec::new(), Vec::new());
    };
    let desc = d.desc_tail.contains(&c);
    let (u, uu) = if desc { (0xFB, 0xD1) } else { (0x22, 0x72) };
    let with = |x: &[u8], y: &[u8]| [x, y].concat();
    match v {
        "" => (f.clone(), vec![]),
        "aa" => (with(b, &[0x6F]), vec![]),
        "i" => (i.clone(), vec![]),
        "ii" => (i.clone(), vec![0x7C]),
        "u" => (f.clone(), vec![u]),
        "uu" => (f.clone(), vec![uu]),
        "r" => (f.clone(), vec![0xE2]),
        "rr" => (f.clone(), vec![0x79]),
        "e" => (with(b, &[0x75]), vec![]),
        "ee" => (with(b, &[0x75]), vec![0x7C]),
        "ai" => (with(b, &[0x75]), vec![0xE3]),
        "o" => (with(b, &[0x75]), vec![uu]),
        "oo" => (with(b, &[0x75]), vec![uu, 0x7C]),
        "au" => (with(b, &[0x7A]), vec![]),
        "vir" => (with(b, &[0x7D]), vec![]),
        _ => (Vec::new(), Vec::new()),
    }
}

fn subs_to_praja(d: &Data, subs: &[char]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < subs.len() {
        if i + 1 < subs.len() {
            if let Some(v) = d.sub2.get(&format!("{}+{}", subs[i], subs[i + 1])) {
                out.extend(v);
                i += 2;
                continue;
            }
        }
        if let Some(v) = d.sub.get(&subs[i]) {
            out.extend(v);
        }
        i += 1;
    }
    out
}

fn syllable(d: &Data, base: char, subs: &[char], vowel: &str, reph: bool) -> Vec<u8> {
    let mut seq: Vec<u8>;
    if base == 'ಜ' && subs.first() == Some(&'ಞ') {
        let rest = &subs[1..];
        let (left, right): (Vec<u8>, Vec<u8>) = if vowel.is_empty() {
            (vec![0x51], vec![])
        } else if vowel == "i" || vowel == "ii" {
            (vec![0x67], if vowel == "ii" { vec![0x7C] } else { vec![] })
        } else {
            let (l, r) = cons_vowel_parts(d, 'ಜ', vowel);
            let head = if l.first() == Some(&0xD8) { 0x46 } else { 0x51 };
            (std::iter::once(head).chain(l.iter().skip(1).copied()).collect(), r)
        };
        seq = [left, subs_to_praja(d, rest), right].concat();
    } else if base == 'ಶ' && subs == ['ರ'] && (vowel == "i" || vowel == "ii") {
        seq = vec![0xE1];
        if vowel == "ii" {
            seq.push(0x7C);
        }
    } else {
        let (l, r) = cons_vowel_parts(d, base, vowel);
        // The short u hook sits before the subscript; other right-hand signs follow it.
        let pre = r.first() == Some(&0x22) && !subs.is_empty();
        let skip = usize::from(pre);
        seq = [l, if pre { vec![0x22] } else { vec![] }, subs_to_praja(d, subs), r[skip..].to_vec()].concat();
    }
    // A subscript and a vocalic-r or ai piece Praja draws as 1 glyph.
    for k in 0..seq.len().saturating_sub(1) {
        if let Some(&v) = d.sub_sign.get(&(seq[k], seq[k + 1])) {
            seq.splice(k..k + 2, [v]);
            break;
        }
    }
    if reph {
        if seq.last() == Some(&0x7C) {
            if let Some(l) = seq.last_mut() {
                *l = 0xE7;
            }
        } else {
            seq.push(0x7E);
        }
    }
    seq
}

pub(crate) fn encode_str(text: &str) -> Conversion<Vec<u8>> {
    let d = data();
    let nfc: String = text.nfc().collect();
    let t: Vec<(usize, char)> = nfc.char_indices().collect();
    let is_cons = |c: char| d.forms.contains_key(&c) || d.special.contains_key(&(c, String::new()));
    let at = |j: usize| t.get(j).map(|&(_, c)| c);
    let mut out = Vec::new();
    let mut unencodable = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let (o, ch) = t[i];
        let mut j = i;
        let mut reph = false;
        if ch == 'ರ' && at(j + 1) == Some('್') && at(j + 2).is_some_and(is_cons) {
            reph = true;
            j += 2;
        }
        if let Some(base) = at(j).filter(|&c| is_cons(c)) {
            j += 1;
            let mut subs = Vec::new();
            while at(j) == Some('್') && at(j + 1).is_some_and(is_cons) {
                subs.extend(at(j + 1));
                j += 2;
            }
            let mut vowel = "";
            if let Some(v) = at(j).and_then(vowel_name) {
                vowel = v;
                j += 1;
            }
            out.extend(syllable(d, base, &subs, vowel, reph));
            while let Some(m) = at(j).filter(|&c| c == 'ಂ' || c == 'ಃ') {
                out.push(if m == 'ಂ' { 0xE0 } else { 0x2F });
                j += 1;
            }
            i = j;
            continue;
        }
        if let Some(v) = d.vowels.get(&ch) {
            out.extend(v);
        } else if ch == 'ಂ' {
            out.push(0xE0);
        } else if ch == 'ಃ' {
            out.push(0x2F);
        } else if ('೦'..='೯').contains(&ch) {
            out.push(0x30 + (ch as u32 - 0x0CE6) as u8);
        } else if ch == ',' {
            out.push(0xE4);
        } else if ch == '.' {
            out.push(0xE5);
        } else if matches!(ch, ' ' | '\t' | '\r' | '\n') || ch.is_ascii_digit() {
            out.push(ch as u8);
        } else if let Some(v) = vowel_name(ch) {
            let (l, r) = cons_vowel_parts(d, 'ಕ', v);
            out.extend(l.iter().skip(1));
            out.extend(r);
            unencodable.push((o, ch));
        } else if ch != '\u{200C}' && ch != '\u{200D}' {
            match windows_1252_byte(ch).filter(|b| !d.tokens.contains_key(b)) {
                Some(b) => out.push(b),
                None => unencodable.push((o, ch)),
            }
        }
        i += 1;
    }
    Conversion { text: out, unknown: Vec::new(), unencodable, malformed: Vec::new() }
}
