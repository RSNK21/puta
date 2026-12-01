//! Unicode Devanagari to legacy glyph bytes.
//!
//! Ported from the `fromUnicode` of BV Mudrana's `DevLegacy` converter: split the
//! text into aksharas (consonant cluster, signs, marks), choose conjunct glyphs
//! (ready-made conjunct, then half forms, then consonant + virama), put the
//! i-sign before the cluster and the reph after it.

use super::layout::{canon_char, Kind, Layout, Rev, NUKTA, VIRAMA, ZWJ, ZWNJ};
use crate::{cp1252, Conversion};

/// A character with the byte offset in the input it came from.
type Pc = (char, usize);

struct Out<'a> {
    l: &'a Layout,
    bytes: Vec<u8>,
    unknown: Vec<(usize, char)>,
}

fn is_cons(c: char) -> bool {
    matches!(c, '\u{0915}'..='\u{0939}')
}

fn is_sign(c: char) -> bool {
    matches!(c, '\u{093E}'..='\u{094C}' | '\u{0962}' | '\u{0963}')
}

fn is_mark(c: char) -> bool {
    matches!(c, '\u{0901}'..='\u{0903}')
}

fn is_devanagari(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{097F}')
}

/// A consonant with its optional nukta, starting at `i`; returns the end.
fn cons_end(cs: &[Pc], i: usize) -> Option<usize> {
    if !cs.get(i).is_some_and(|&(c, _)| is_cons(c)) {
        return None;
    }
    Some(if cs.get(i + 1).is_some_and(|&(c, _)| c == '\u{093C}') {
        i + 2
    } else {
        i + 1
    })
}

/// A cluster `CONS (virama ZWJ? CONS)*` at `i`; returns where its last consonant ends.
fn cluster_end(cs: &[Pc], i: usize) -> Option<usize> {
    let mut end = cons_end(cs, i)?;
    while cs.get(end).map(|p| p.0) == Some(VIRAMA) {
        let mut j = end + 1;
        if cs.get(j).map(|p| p.0) == Some(ZWJ) {
            j += 1;
        }
        match cons_end(cs, j) {
            Some(e) => end = e,
            None => break,
        }
    }
    Some(end)
}

fn cat(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut v = a.to_vec();
    v.extend_from_slice(b);
    v
}

/// One step of a cluster: glyph bytes (`None` for a character with no glyph) and
/// the characters it covers.
type Step = (Option<Vec<u8>>, usize);

/// Cluster to glyphs, greedy: the longest conjunct the font has, else half forms.
fn cluster_glyphs(r: &Rev, cs: &[char]) -> Vec<Step> {
    let virama = VIRAMA.to_string();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let mut hit: Option<Step> = None;
        let mut n = r.max_c.min(cs.len() - i);
        while n >= 1 && hit.is_none() {
            let part: String = cs[i..i + n].iter().collect();
            let last = i + n == cs.len();
            let next_virama = cs.get(i + n) == Some(&VIRAMA);
            let half_key = format!("{part}{VIRAMA}");
            if let (true, Some(g)) = (last, r.c.get(&part)) {
                hit = Some((Some(g.clone()), n));
            } else if let (false, true, Some(g)) = (last, next_virama, r.h.get(&half_key)) {
                hit = Some((Some(g.clone()), n + 1));
            } else if let (true, Some(h), Some(aa)) = (last, r.h.get(&half_key), r.v.get("ा")) {
                hit = Some((Some(cat(h, aa)), n));
            } else if let (false, true, Some(c), Some(v)) =
                (last, next_virama, r.c.get(&part), r.m.get(&virama))
            {
                hit = Some((Some(cat(c, v)), n + 1));
            }
            n -= 1;
        }
        // A final consonant with a nukta and no glyph of its own: base + nukta glyph.
        if hit.is_none() && i + 2 == cs.len() && cs[i + 1] == NUKTA {
            let base = cs[i].to_string();
            let glyph =
                r.c.get(&base)
                    .cloned()
                    .or_else(|| Some(cat(r.h.get(&format!("{base}{VIRAMA}"))?, r.v.get("ा")?)));
            if let (Some(c), Some(n)) = (glyph, r.m.get(&NUKTA.to_string())) {
                hit = Some((Some(cat(&c, n)), 2));
            }
        }
        let Some((g, used)) = hit else {
            out.push((None, 1));
            i += 1;
            continue;
        };
        out.push((g, used));
        i += used;
        // Rakar and yaphala after a full consonant.
        if i + 2 == cs.len() && cs[i] == VIRAMA && (cs[i + 1] == 'र' || cs[i + 1] == 'य') {
            if let Some(m) = r.m.get(&format!("{VIRAMA}{}", cs[i + 1])) {
                out.push((Some(m.clone()), 2));
                i += 2;
            }
        }
    }
    out
}

fn lookup_lone(r: &Rev, s: &str) -> Option<Vec<u8>> {
    r.x.get(s)
        .or_else(|| r.m.get(s))
        .or_else(|| r.v.get(s))
        .cloned()
}

fn vowel_parts(c: char) -> Option<&'static str> {
    Some(match c {
        'आ' => "अा",
        'ओ' => "अो",
        'औ' => "अौ",
        'ऐ' => "एे",
        'ऑ' => "अॉ",
        'ऍ' => "एॅ",
        _ => return None,
    })
}

/// A vowel sign, or the two signs an o / au sign is built from.
fn sign_glyphs(r: &Rev, ch: char) -> Option<Vec<u8>> {
    let s = ch.to_string();
    if let Some(g) = r.v.get(&s) {
        return Some(g.clone());
    }
    let second = match ch {
        'ो' => "े",
        'ौ' => "ै",
        _ => return lookup_lone(r, &s),
    };
    Some(cat(r.v.get("ा")?, r.v.get(second)?))
}

impl Out<'_> {
    fn push(&mut self, b: &[u8]) {
        self.bytes.extend_from_slice(b);
    }

    /// A character outside any akshara: independent vowels, digits, punctuation,
    /// stray signs.
    fn lone(&mut self, c: char, off: usize, prev: Option<char>) {
        let r = &self.l.rev;
        let s = c.to_string();
        // A character that sits at its own code point in the font keeps it.
        if !is_devanagari(c) {
            if let Some(b) = cp1252::to_byte(c) {
                let own = self
                    .l
                    .decode
                    .get([b].as_slice())
                    .is_some_and(|e| e.kind == Kind::X && e.text == s);
                if own {
                    self.bytes.push(b);
                    return;
                }
            }
        }
        if let Some(b) = lookup_lone(r, &s) {
            self.push(&b);
            return;
        }
        if let Some(parts) = vowel_parts(c) {
            let glyphs: Option<Vec<Vec<u8>>> = parts
                .chars()
                .map(|p| {
                    let ps = p.to_string();
                    r.x.get(&ps).cloned().or_else(|| sign_glyphs(r, p))
                })
                .collect();
            if let Some(g) = glyphs {
                self.push(&g.concat());
                return;
            }
        }
        if c == '\'' || c == '"' {
            let opening = prev.is_none_or(|p| p.is_whitespace() || "([{".contains(p));
            let q = match (c, opening) {
                ('\'', true) => "‘",
                ('\'', false) => "’",
                (_, true) => "“",
                (_, false) => "”",
            };
            if let Some(b) = r.x.get(q) {
                self.push(&b.clone());
                return;
            }
        }
        if matches!(c, ' ' | '\t' | '\n' | '\r') {
            self.bytes.push(c as u8);
        } else if c != ZWJ && c != ZWNJ {
            self.unknown.push((off, c));
        }
    }
}

/// Splits the input so the matcher sees base + nukta for precomposed nukta
/// letters, each character keeping the byte offset it came from.
fn prepare(text: &str) -> Vec<Pc> {
    let mut v = Vec::with_capacity(text.len());
    for (off, c) in text.char_indices() {
        canon_char(c, &mut |d| v.push((d, off)));
    }
    v
}

pub(super) fn encode(l: &Layout, syllable_glyphs: bool, text: &str) -> Conversion<Vec<u8>, char> {
    let r = &l.rev;
    let cs = prepare(text);
    let mut out = Out {
        l,
        bytes: Vec::with_capacity(text.len()),
        unknown: Vec::new(),
    };
    let mut i = 0;
    while i < cs.len() {
        let Some(cend) = cluster_end(&cs, i) else {
            let (c, off) = cs[i];
            match (r.x.get("इ"), r.r.get("")) {
                (Some(x), Some(rf)) if c == 'ई' => out.push(&cat(x, rf)),
                _ => {
                    let prev = i.checked_sub(1).map(|p| cs[p].0);
                    out.lone(c, off, prev);
                }
            }
            i += 1;
            continue;
        };
        let mut j = cend;
        let vir = cs.get(j).map(|p| p.0) == Some(VIRAMA);
        if vir {
            j += 1;
        }
        let sg_start = j;
        while cs.get(j).is_some_and(|&(c, _)| is_sign(c)) {
            j += 1;
        }
        let mk_start = j;
        while cs.get(j).is_some_and(|&(c, _)| is_mark(c)) {
            j += 1;
        }
        let ak = Akshara {
            cluster: cs[i..cend].iter().copied().filter(|p| p.0 != ZWJ).collect(),
            vir,
            signs: cs[sg_start..mk_start].to_vec(),
            marks: cs[mk_start..j].to_vec(),
        };
        i = j;
        emit_akshara(&mut out, ak, syllable_glyphs);
    }
    Conversion {
        text: out.bytes,
        unknown: out.unknown,
    }
}

struct Akshara {
    cluster: Vec<Pc>,
    vir: bool,
    signs: Vec<Pc>,
    marks: Vec<Pc>,
}

fn emit_akshara(out: &mut Out<'_>, mut ak: Akshara, syllable_glyphs: bool) {
    let l = out.l;
    let r = &l.rev;
    let mut reph = false;
    if ak.cluster.len() > 2 && ak.cluster[0].0 == 'र' && ak.cluster[1].0 == VIRAMA {
        reph = true;
        ak.cluster.drain(..2);
    }
    let cluster: Vec<char> = ak.cluster.iter().map(|p| p.0).collect();
    let mut signs: Vec<char> = ak.signs.iter().map(|p| p.0).collect();
    let mut mk: String = ak.marks.iter().map(|p| p.0).collect();
    let off = ak.cluster.first().map_or(0, |p| p.1);

    // A consonant and one sign drawn as a single glyph (रु, कृ).
    if syllable_glyphs && !reph && !ak.vir && signs.len() == 1 && !cluster.contains(&VIRAMA) {
        let key: String = cluster.iter().chain(&signs).collect();
        if let Some(g) = r.c.get(&key) {
            out.push(g);
            for &(ch, o) in &ak.marks {
                match r.m.get(&ch.to_string()) {
                    Some(g) => out.push(g),
                    None => out.unknown.push((o, ch)),
                }
            }
            return;
        }
    }

    let mut pre: &[u8] = &[];
    let mut plain_pre = false;
    if let Some(p) = signs.iter().position(|&c| c == 'ि') {
        signs.remove(p);
        if let (true, true, "ं", Some(g)) = (reph, signs.is_empty(), mk.as_str(), r.pr.get("ं"))
        {
            pre = g;
            reph = false;
            mk.clear();
        } else if let (true, Some(g)) = (reph, r.pr.get("")) {
            pre = g;
            reph = false;
        } else if let Some(g) = r.p.get("") {
            pre = g;
            plain_pre = true;
        }
    }
    if let (true, "ं", true, Some(g)) = (plain_pre, mk.as_str(), signs.is_empty(), r.p.get("ं"))
    {
        pre = g;
        mk.clear();
    }

    let mut post: Vec<u8> = Vec::new();
    let mut tail: &[u8] = &[];
    // Glyphs that carry a sign with a mark, or a sign with a reph (ीं, र्की).
    if signs.len() == 1 && !reph && !mk.is_empty() {
        if let Some(g) = r.v.get(&format!("{}{}", signs[0], mk)) {
            post.extend_from_slice(g);
            signs.clear();
            mk.clear();
        }
    }
    if let (1, true, true, Some(g)) = (
        signs.len(),
        reph,
        mk.is_empty(),
        signs.first().and_then(|s| r.r.get(&s.to_string())),
    ) {
        tail = g;
        signs.clear();
        reph = false;
    }
    for &ch in &signs {
        match sign_glyphs(r, ch) {
            Some(g) => post.extend_from_slice(&g),
            None => out.unknown.push((off, ch)),
        }
    }
    if ak.vir {
        if let Some(g) = r.m.get(&VIRAMA.to_string()) {
            post.extend_from_slice(g);
        }
    }
    if reph {
        if let (true, Some(g)) = (mk == "ं", r.r.get("ं")) {
            tail = g;
            mk.clear();
        } else if let Some(g) = r.r.get("") {
            tail = g;
        }
    }
    for ch in mk.chars() {
        match r.m.get(&ch.to_string()) {
            Some(g) => post.extend_from_slice(g),
            None => out.unknown.push((off, ch)),
        }
    }

    out.push(pre);
    let mut k = 0;
    for (g, used) in cluster_glyphs(r, &cluster) {
        match g {
            Some(g) => out.push(&g),
            None => {
                let c = cluster[k];
                match lookup_lone(r, &c.to_string()) {
                    Some(b) => out.push(&b),
                    None => out.unknown.push((ak.cluster[k].1, c)),
                }
            }
        }
        k += used;
    }
    out.push(&post);
    out.push(tail);
}
