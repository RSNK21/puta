//! Legacy Devanagari bytes to Unicode.
//!
//! Ported from the `DevLegacy` converter of BV Mudrana (bv-legacy-converters.js,
//! by the repository owner): tokenise, join half forms and consonants into
//! clusters, attach signs to their cluster (moving the i-sign behind it and the
//! reph in front of it), then tidy vowel letters built from parts.

use unicode_normalization::UnicodeNormalization;

use super::layout::{Kind, Layout, NUKTA, VIRAMA};
use crate::{cp1252, Conversion};

#[derive(Clone, Copy, PartialEq, Eq)]
enum K {
    X,
    V,
    M,
    H,
    C,
    P,
    R,
    /// A syllable or cluster built from the above.
    S,
}

#[derive(Clone)]
struct Tok {
    k: K,
    s: String,
    reph: bool,
    half: bool,
    vowel: bool,
}

impl Tok {
    fn new(k: K, s: String) -> Tok {
        Tok {
            k,
            s,
            reph: false,
            half: false,
            vowel: false,
        }
    }
}

fn is_sign(c: char) -> bool {
    matches!(c, '\u{093E}'..='\u{094C}' | '\u{0962}' | '\u{0963}')
}

fn is_vowel_letter(s: &str) -> bool {
    s.chars().next().is_some_and(|c| {
        matches!(c, '\u{0904}'..='\u{0914}' | '\u{0960}' | '\u{0961}' | '\u{0972}'..='\u{0977}')
    })
}

fn is_join(s: &str) -> bool {
    matches!(s, "\u{093C}" | "\u{094D}\u{0930}" | "\u{094D}\u{092F}")
}

fn tokens(l: &Layout, bytes: &[u8], unknown: &mut Vec<(usize, u8)>) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let mut hit = None;
        for n in (1..=l.max_len.min(bytes.len() - i)).rev() {
            if let Some(e) = l.decode.get(&bytes[i..i + n]) {
                hit = Some((e, n));
                break;
            }
        }
        let Some((e, n)) = hit else {
            let b = bytes[i];
            if !matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                unknown.push((i, b));
            }
            out.push(Tok::new(K::X, cp1252::to_char(b).to_string()));
            i += 1;
            continue;
        };
        i += n;
        let k = match e.kind {
            Kind::C => K::C,
            Kind::H => K::H,
            Kind::V => K::V,
            Kind::M => K::M,
            Kind::P => K::P,
            Kind::R => K::R,
            Kind::X => K::X,
        };
        let mut t = Tok::new(k, e.text.clone());
        t.reph = e.reph;
        out.push(t);
    }
    out
}

/// Half forms, then a full consonant (a half form followed by the aa-sign is the
/// full letter), with its nukta, rakar and yaphala.
fn clusters(tk: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < tk.len() {
        if !matches!(tk[i].k, K::H | K::C) {
            out.push(tk[i].clone());
            i += 1;
            continue;
        }
        let mut s = String::new();
        let mut full = false;
        while i < tk.len() && matches!(tk[i].k, K::H | K::C) {
            let u = &tk[i];
            if u.k == K::C {
                // A conjunct with an explicit virama that joins the next consonant.
                let joins = matches!(
                    (tk.get(i + 1), tk.get(i + 2)),
                    (Some(v), Some(n)) if v.k == K::M
                        && v.s == "\u{094D}"
                        && matches!(n.k, K::C | K::H)
                );
                s.push_str(&u.s);
                if joins {
                    s.push(VIRAMA);
                    i += 2;
                    continue;
                }
                i += 1;
                full = true;
                break;
            }
            let aa = tk
                .get(i + 1)
                .is_some_and(|v| v.k == K::V && v.s == "\u{093E}");
            if aa {
                s.push_str(u.s.strip_suffix(VIRAMA).unwrap_or(&u.s));
                i += 2;
                full = true;
                break;
            }
            s.push_str(&u.s);
            i += 1;
        }
        if full {
            while i < tk.len() && tk[i].k == K::M && is_join(&tk[i].s) {
                s.push_str(&tk[i].s);
                i += 1;
            }
        }
        let mut t = Tok::new(K::S, s);
        t.half = !full;
        out.push(t);
    }
    out
}

fn syllables(tk: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    while i < tk.len() {
        let t = &tk[i];
        i += 1;
        if t.k == K::P {
            // The i-sign is written before the cluster it follows in Unicode.
            let mut s = String::new();
            if let Some(n) = tk.get(i).filter(|n| n.k == K::S) {
                s.push_str(&n.s);
                i += 1;
            }
            s.push('\u{093F}');
            s.push_str(&t.s);
            let mut u = Tok::new(K::S, s);
            u.reph = t.reph;
            out.push(u);
            continue;
        }
        if t.k == K::X && is_vowel_letter(&t.s) {
            let mut u = Tok::new(K::S, t.s.clone());
            u.vowel = true;
            out.push(u);
            continue;
        }
        if t.k == K::S {
            let mut u = Tok::new(K::S, t.s.clone());
            u.half = t.half;
            out.push(u);
            continue;
        }
        if let Some(last) = out.last_mut().filter(|l| l.k == K::S) {
            if !last.half && matches!(t.k, K::V | K::M) {
                last.s.push_str(&t.s);
                continue;
            }
            if t.k == K::R {
                last.reph = true;
                last.s.push_str(&t.s);
                continue;
            }
        }
        if t.k == K::R {
            out.push(Tok::new(K::X, format!("र्{}", t.s)));
        } else {
            out.push(t.clone());
        }
    }
    out
}

fn replace_all(s: &mut String, from: &str, to: &str) {
    if s.contains(from) {
        *s = s.replace(from, to);
    }
}

fn tidy(syl: &Tok) -> String {
    let mut s = syl.s.clone();
    if syl.reph {
        if syl.vowel && s.starts_with('इ') {
            s = format!("ई{}", &s['इ'.len_utf8()..]);
        } else {
            s.insert_str(0, "र्");
        }
    }
    // Vowel letters built from parts.
    for (from, to) in [
        ("अा", "आ"),
        ("आे", "ओ"),
        ("आै", "औ"),
        ("अो", "ओ"),
        ("अौ", "औ"),
        ("एे", "ऐ"),
        ("अॉ", "ऑ"),
        ("अॅ", "ऑ"),
        ("एॅ", "ऍ"),
    ] {
        replace_all(&mut s, from, to);
    }
    // The o and au signs built from aa + e / ai.
    for (from, to) in [("ाे", "ो"), ("ेा", "ो"), ("ाै", "ौ"), ("ैा", "ौ"), ("ाॅ", "ॉ")]
    {
        replace_all(&mut s, from, to);
    }
    let mut cs: Vec<char> = s.chars().collect();
    // The nukta goes before the vowel signs.
    let mut out = Vec::with_capacity(cs.len());
    let mut i = 0;
    while i < cs.len() {
        if is_sign(cs[i]) {
            let mut j = i;
            while j < cs.len() && is_sign(cs[j]) {
                j += 1;
            }
            if cs.get(j) == Some(&NUKTA) {
                out.push(NUKTA);
                out.extend_from_slice(&cs[i..j]);
                i = j + 1;
                continue;
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    cs = out;
    // Anusvara, candrabindu and visarga come after the vowel signs.
    for _ in 0..3 {
        let mut out = Vec::with_capacity(cs.len());
        let mut i = 0;
        while i < cs.len() {
            if matches!(cs[i], 'ँ' | 'ं' | 'ः') && cs.get(i + 1).is_some_and(|&c| is_sign(c))
            {
                out.push(cs[i + 1]);
                out.push(cs[i]);
                i += 2;
            } else {
                out.push(cs[i]);
                i += 1;
            }
        }
        cs = out;
    }
    cs.into_iter().collect()
}

pub(super) fn decode(l: &Layout, bytes: &[u8]) -> Conversion {
    let mut unknown = Vec::new();
    let tk = tokens(l, bytes, &mut unknown);
    let text: String = syllables(clusters(tk))
        .iter()
        .map(|t| if t.k == K::S { tidy(t) } else { t.s.clone() })
        .collect();
    Conversion {
        text: text.nfc().collect(),
        unknown,
    }
}
