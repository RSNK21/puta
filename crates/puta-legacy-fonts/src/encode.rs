//! Unicode to legacy glyph codes, for glyph-table layouts.
//!
//! Text is split into aksharas; each is written with the layout's preferred glyph
//! spelling: the longest conjunct glyph the font has, half forms or subscripts for
//! the rest, the pre-base sign before the cluster, the reph after it, and signs
//! where typists stored them. A consonant with no subscript or half form falls
//! back to the consonant with a visible virama. Follows kannadi's
//! `legacy/encode.rs` (MIT OR Apache-2.0) and BV Mudrana's Devanagari writer.

use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use crate::cp1252::windows_1252_byte;
use crate::decode::Conversion;
use crate::script::{ascii_digit, class, unaspirated, Class, Script};
use crate::table::{Kind, Prefer, Table};

struct Choice {
    key: Vec<u8>,
    prefer: Prefer,
}

/// A table indexed by meaning.
#[derive(Default)]
pub(crate) struct Glyphs {
    letters: HashMap<String, Vec<u8>>,
    bases: HashMap<String, Vec<u8>>,
    halves: HashMap<String, Vec<u8>>,
    signs: HashMap<String, Vec<Choice>>,
    head_stroke: Option<Vec<u8>>,
    pre: HashMap<String, Vec<u8>>,
    ottus: HashMap<String, Vec<Choice>>,
    reph: Vec<(String, Choice)>,
    mods: HashMap<String, Vec<u8>>,
    nukta: Option<Vec<u8>>,
    aspirate: Vec<Choice>,
    literals: HashMap<String, Vec<u8>>,
    key_starts: HashSet<u8>,
}

impl Glyphs {
    pub(crate) fn build(table: &Table) -> Glyphs {
        let mut g = Glyphs::default();
        for row in &table.rows {
            if row.prefer == Prefer::Read {
                continue;
            }
            g.key_starts.extend(row.key.first());
            let key = row.key.clone();
            let value: String = row.value.nfc().collect();
            let choice = Choice { key: key.clone(), prefer: row.prefer.clone() };
            match row.kind {
                Kind::Letter => {
                    g.letters.entry(value).or_insert(key);
                }
                Kind::Base => {
                    g.bases.entry(value).or_insert(key);
                }
                Kind::Half => {
                    g.halves.entry(value).or_insert(key);
                }
                Kind::Sign if value.is_empty() => {
                    g.head_stroke.get_or_insert(key);
                }
                Kind::Sign => g.signs.entry(value).or_default().push(choice),
                Kind::Pre => {
                    g.pre.entry(value).or_insert(key);
                }
                Kind::Ottu => g.ottus.entry(value).or_default().push(choice),
                Kind::Reph => g.reph.push((value, choice)),
                Kind::Mod => {
                    g.mods.entry(value).or_insert(key);
                }
                Kind::Nukta => {
                    g.nukta.get_or_insert(key);
                }
                Kind::Aspirate => g.aspirate.push(choice),
                Kind::Literal => {
                    g.literals.entry(value).or_insert(key);
                }
                Kind::Ignore | Kind::Accent => {}
            }
        }
        g
    }
}

/// What a glyph's preference is checked against.
struct Context<'a> {
    consonant: Option<char>,
    signs: &'a [char],
    after_ottu: bool,
}

/// The first glyph whose preference holds, else the first with none.
fn choose<'a>(choices: &'a [Choice], cx: &Context) -> Option<&'a [u8]> {
    let holds = |p: &Prefer| match p {
        Prefer::On(cs) => cx.consonant.is_some_and(|c| cs.contains(c)),
        Prefer::With(cs) => cx.signs.iter().any(|&s| cs.contains(s)),
        Prefer::AfterOttu => cx.after_ottu,
        _ => false,
    };
    choices
        .iter()
        .find(|c| holds(&c.prefer))
        .or_else(|| choices.iter().find(|c| c.prefer == Prefer::Otherwise))
        .map(|c| c.key.as_slice())
}

/// Signs typists stored after the subscripts: vocalic r and the length marks.
const AFTER_SUBSCRIPTS: [char; 7] = ['ೃ', '\u{0CD5}', '\u{0CD6}', 'ృ', 'ౄ', '\u{0C55}', '\u{0C56}'];

pub(crate) fn encode_str(glyphs: &Glyphs, table: &Table, script: Script, text: &str) -> Conversion<Vec<u8>> {
    let nfc: String = text.nfc().collect();
    let chars: Vec<(usize, char)> = nfc.char_indices().collect();
    let mut w = Writer {
        g: glyphs,
        table,
        script,
        out: Vec::with_capacity(nfc.len()),
        unencodable: Vec::new(),
    };
    let mut malformed = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let end = akshara_end(&chars, i, script);
        let ak = &chars[i..end];
        let range = ak[0].0..chars.get(end).map_or(nfc.len(), |&(o, _)| o);
        match class(ak[0].1) {
            Class::Consonant => {
                let parts = Parts::of(ak, script);
                if parts.vowel_signs() > 1 || parts.stray {
                    malformed.push(range);
                }
                w.consonant(parts);
            }
            Class::Vowel => {
                if ak[1..].iter().any(|&(_, c)| matches!(class(c), Class::VowelSign | Class::Virama)) {
                    malformed.push(range);
                }
                w.vowel(ak);
            }
            c => {
                if c.is_mark() {
                    malformed.push(range);
                }
                w.single(ak[0]);
            }
        }
        i = end;
    }
    Conversion {
        text: w.out,
        unknown: Vec::new(),
        unencodable: w.unencodable,
        malformed,
    }
}

fn akshara_end(chars: &[(usize, char)], i: usize, script: Script) -> usize {
    let at = |j: usize| chars.get(j).map(|&(_, c)| c);
    let is = |j: usize, k: Class| at(j).is_some_and(|c| class(c) == k);
    let virama = script.virama();
    let mut j = i + 1;
    match class(chars[i].1) {
        Class::Consonant => {
            loop {
                while is(j, Class::Nukta) {
                    j += 1;
                }
                if at(j) == Some(virama) {
                    if is(j + 1, Class::Consonant) {
                        j += 2;
                        continue;
                    }
                    if is(j + 1, Class::Joiner) && is(j + 2, Class::Consonant) {
                        j += 3;
                        continue;
                    }
                }
                break;
            }
            while is(j, Class::VowelSign) || is(j, Class::Virama) || is(j, Class::Nukta) {
                j += 1;
            }
            while is(j, Class::Modifier) || is(j, Class::Joiner) {
                j += 1;
            }
        }
        Class::Vowel => {
            while is(j, Class::VowelSign) || is(j, Class::Modifier) || is(j, Class::Joiner) {
                j += 1;
            }
        }
        _ => {}
    }
    j
}

/// A consonant akshara taken apart.
#[derive(Clone)]
struct Parts {
    /// Each consonant with its nukta, if any; offsets of the first character.
    cons: Vec<(usize, String)>,
    virama: bool,
    signs: Vec<(usize, char)>,
    mods: Vec<(usize, char)>,
    /// A mark out of place, such as a second virama.
    stray: bool,
}

impl Parts {
    fn of(ak: &[(usize, char)], script: Script) -> Parts {
        let virama = script.virama();
        let mut p = Parts { cons: Vec::new(), virama: false, signs: Vec::new(), mods: Vec::new(), stray: false };
        let mut i = 0;
        while i < ak.len() {
            let (o, c) = ak[i];
            match class(c) {
                Class::Consonant if p.signs.is_empty() && !p.virama => p.cons.push((o, c.to_string())),
                Class::Nukta if p.signs.is_empty() && !p.virama => {
                    if let Some(last) = p.cons.last_mut() {
                        last.1.push(c);
                    }
                }
                Class::Virama => {
                    let joins = ak[i + 1..]
                        .iter()
                        .find(|&&(_, c)| class(c) != Class::Joiner)
                        .is_some_and(|&(_, c)| class(c) == Class::Consonant);
                    if !joins {
                        p.stray |= p.virama || !p.signs.is_empty();
                        p.virama = true;
                    }
                }
                Class::VowelSign => {
                    p.stray |= p.virama;
                    p.signs.push((o, c));
                }
                Class::Modifier => p.mods.push((o, c)),
                Class::Joiner => {}
                _ => p.stray = true,
            }
            let _ = virama;
            i += 1;
        }
        p
    }

    fn vowel_signs(&self) -> usize {
        let s: String = self.signs.iter().map(|&(_, c)| c).collect();
        s.nfc().count()
    }
}

struct Writer<'a> {
    g: &'a Glyphs,
    table: &'a Table,
    script: Script,
    out: Vec<u8>,
    unencodable: Vec<(usize, char)>,
}

impl Writer<'_> {
    fn bad(&mut self, o: usize, s: &str) {
        self.unencodable.extend(s.chars().map(|c| (o, c)));
    }

    fn consonant(&mut self, mut p: Parts) {
        let ra = self.script.ra().to_string();
        let reph = !self.g.reph.is_empty() && p.cons.len() >= 2 && p.cons[0].1 == ra;
        if reph {
            p.cons.remove(0);
        }
        if self.script.half_forms() {
            self.north(p, reph);
        } else {
            // A subscript the layout cannot draw: end the akshara before it with a
            // visible virama and start again.
            let missing = (1..p.cons.len()).find(|&j| !self.can_subscript(&p.cons[j].1));
            if let Some(j) = missing {
                let first = Parts {
                    cons: p.cons[..j].to_vec(),
                    virama: true,
                    signs: Vec::new(),
                    mods: Vec::new(),
                    stray: false,
                };
                let rest = Parts { cons: p.cons[j..].to_vec(), ..p };
                self.south(first, reph);
                self.consonant(rest);
                return;
            }
            self.south(p, reph);
        }
    }

    fn can_subscript(&self, c: &str) -> bool {
        self.g.ottus.contains_key(c)
    }

    fn join(&self, cons: &[(usize, String)]) -> String {
        let v = self.script.virama().to_string();
        cons.iter().map(|(_, c)| c.as_str()).collect::<Vec<_>>().join(&v)
    }

    // ---------------------------------------------------------------- Devanagari

    fn north(&mut self, p: Parts, mut reph: bool) {
        let g = self.g;
        let virama = self.script.virama();
        let first = p.cons[0].0;
        let mut signs: Vec<(usize, char)> = p.signs.clone();
        let mut mods: String = p.mods.iter().map(|&(_, c)| c).collect();
        let mut pre: Vec<u8> = Vec::new();
        if let Some(at) = signs.iter().position(|&(_, c)| c == '\u{093F}') {
            let (o, i) = signs.remove(at);
            let r = format!("{}{virama}", self.script.ra());
            let mut options = Vec::new();
            if reph && !mods.is_empty() {
                options.push((format!("{r}{i}{mods}"), true, true));
            }
            if reph {
                options.push((format!("{r}{i}"), true, false));
            }
            if !mods.is_empty() {
                options.push((format!("{i}{mods}"), false, true));
            }
            options.push((i.to_string(), false, false));
            match options.iter().find_map(|(v, r, m)| g.pre.get(v).map(|k| (k, *r, *m))) {
                Some((key, r, m)) => {
                    pre = key.clone();
                    reph &= !r;
                    if m {
                        mods.clear();
                    }
                }
                None => match g.signs.get(&i.to_string()) {
                    Some(c) => pre = c[0].key.clone(),
                    None => self.bad(o, &i.to_string()),
                },
            }
        }
        self.out.extend(&pre);
        let sign_text: String = signs.iter().map(|&(_, c)| c).collect();
        let consumed = self.north_cluster(&p.cons, &sign_text);
        if !consumed {
            for &(o, s) in &signs {
                self.north_sign(o, s);
            }
        }
        if p.virama {
            match g.signs.get(&virama.to_string()) {
                Some(c) => self.out.extend(&c[0].key),
                None => self.bad(first, &virama.to_string()),
            }
        }
        if reph {
            let with_mods = g.reph.iter().find(|(v, _)| !mods.is_empty() && *v == mods);
            match with_mods {
                Some((_, c)) => {
                    self.out.extend(&c.key);
                    mods.clear();
                }
                None => {
                    let plain = g.reph.iter().find(|(v, _)| v.is_empty()).or(g.reph.first());
                    if let Some((_, c)) = plain {
                        self.out.extend(&c.key);
                    }
                }
            }
        }
        for m in mods.chars() {
            self.modifier(first, m);
        }
    }

    fn north_sign(&mut self, o: usize, s: char) {
        let g = self.g;
        if let Some(c) = g.signs.get(&s.to_string()) {
            self.out.extend(&c[0].key);
            return;
        }
        let parts: &[char] = match s {
            '\u{094B}' => &['\u{093E}', '\u{0947}'],
            '\u{094C}' => &['\u{093E}', '\u{0948}'],
            '\u{0949}' => &['\u{093E}', '\u{0945}'],
            _ => &[],
        };
        if !parts.is_empty() && parts.iter().all(|p| g.signs.contains_key(&p.to_string())) {
            for p in parts {
                if let Some(c) = g.signs.get(&p.to_string()) {
                    self.out.extend(&c[0].key);
                }
            }
        } else {
            self.bad(o, &s.to_string());
        }
    }

    /// Writes the consonants; true if the vowel sign was drawn with them.
    fn north_cluster(&mut self, cons: &[(usize, String)], signs: &str) -> bool {
        let g = self.g;
        let v = self.script.virama().to_string();
        let aa = g.signs.get("\u{093E}").map(|c| c[0].key.clone());
        let vir = g.signs.get(&v).map(|c| c[0].key.clone());
        let n = cons.len();
        let mut consumed = false;
        let mut i = 0;
        while i < n {
            let mut hit: Option<(Vec<u8>, usize)> = None;
            for k in (1..=n - i).rev() {
                let part = self.join(&cons[i..i + k]);
                let last = i + k == n;
                let full = g.letters.get(&part).cloned().or_else(|| {
                    g.halves.get(&format!("{part}{v}")).zip(aa.as_ref()).map(|(h, a)| [h.as_slice(), a].concat())
                });
                if last && !signs.is_empty() {
                    if let Some(key) = g.letters.get(&format!("{part}{signs}")) {
                        consumed = true;
                        hit = Some((key.clone(), k));
                        break;
                    }
                }
                if last {
                    if let Some(key) = &full {
                        hit = Some((key.clone(), k));
                        break;
                    }
                }
                if i + k == n - 1 {
                    if let (Some(key), Some(ottu)) = (&full, g.ottus.get(&cons[n - 1].1)) {
                        hit = Some(([key.as_slice(), &ottu[0].key].concat(), k + 1));
                        break;
                    }
                }
                if !last {
                    if let Some(key) = g.halves.get(&format!("{part}{v}")) {
                        hit = Some((key.clone(), k));
                        break;
                    }
                    if let (Some(key), Some(vk)) = (g.letters.get(&part), &vir) {
                        hit = Some(([key.as_slice(), vk].concat(), k));
                        break;
                    }
                }
            }
            match hit {
                Some((key, k)) => {
                    self.out.extend(key);
                    i += k;
                }
                None => {
                    // A consonant with a nukta the font has no letter for: the letter,
                    // then the nukta glyph.
                    let (o, c) = &cons[i];
                    let plain: String = c.chars().filter(|&ch| class(ch) != Class::Nukta).collect();
                    let last = i + 1 == n;
                    let shape = if last {
                        g.letters.get(&plain).cloned()
                    } else {
                        g.halves.get(&format!("{plain}{v}")).cloned()
                    };
                    match (shape, &g.nukta, plain.len() < c.len()) {
                        (Some(key), Some(nk), true) => {
                            self.out.extend(key);
                            self.out.extend(nk);
                        }
                        _ => match g.letters.get(&plain) {
                            // No half form: the full letter and a visible virama.
                            Some(key) if !last => {
                                self.out.extend(key.clone());
                                match &vir {
                                    Some(vk) => self.out.extend(vk),
                                    None => self.bad(*o, &v),
                                }
                            }
                            _ => self.bad(*o, c),
                        },
                    }
                    i += 1;
                }
            }
        }
        consumed
    }

    // ---------------------------------------------------------- Kannada, Telugu

    fn south(&mut self, p: Parts, reph: bool) {
        let g = self.g;
        let virama = self.script.virama();
        let first = p.cons[0].0;
        let mut sign_text: String = p.signs.iter().map(|&(_, c)| c).collect::<String>().nfc().collect();
        if p.virama {
            sign_text.push(virama);
        }
        let parts: Vec<char> = sign_text.nfd().collect();
        let consonant = p.cons[0].1.chars().next();
        let n = p.cons.len();

        // The consonant shape: a glyph with the sign drawn in, a letter, a base.
        let mut head: Option<(Vec<u8>, usize, bool, bool)> = None; // key, consonants, sign drawn, is base
        if !sign_text.is_empty() {
            head = (1..=n).rev().find_map(|k| {
                g.letters.get(&format!("{}{sign_text}", self.join(&p.cons[..k]))).map(|key| (key.clone(), k, true, false))
            });
        }
        if head.is_none() && sign_text.is_empty() {
            head = (1..=n).rev().find_map(|k| g.letters.get(&self.join(&p.cons[..k])).map(|key| (key.clone(), k, false, false)));
        }
        if head.is_none() {
            head = (1..=n).rev().find_map(|k| g.bases.get(&self.join(&p.cons[..k])).map(|key| (key.clone(), k, false, true)));
        }
        if head.is_none() {
            head = (1..=n).rev().find_map(|k| g.letters.get(&self.join(&p.cons[..k])).map(|key| (key.clone(), k, false, false)));
        }
        let mut aspirate = None;
        if head.is_none() {
            // An aspirate drawn as the plain letter with a tick.
            if let Some(plain) = consonant.and_then(unaspirated) {
                let cx = Context { consonant, signs: &parts, after_ottu: false };
                let tick = choose(&self.g.aspirate, &cx).map(<[u8]>::to_vec);
                let plain = plain.to_string();
                let shape = if sign_text.is_empty() {
                    g.letters.get(&plain).map(|k| (k.clone(), false)).or_else(|| g.bases.get(&plain).map(|k| (k.clone(), true)))
                } else {
                    g.letters
                        .get(&format!("{plain}{sign_text}"))
                        .map(|k| (k.clone(), false))
                        .or_else(|| g.bases.get(&plain).map(|k| (k.clone(), true)))
                };
                if let (Some(t), Some((key, is_base))) = (tick, shape) {
                    let drawn = !is_base && !sign_text.is_empty();
                    aspirate = Some(t);
                    head = Some((key, 1, drawn, is_base));
                }
            }
        }
        let Some((mut key, k, drawn, is_base)) = head else {
            self.bad(first, &p.cons[0].1);
            let rest = Parts { cons: p.cons[1..].to_vec(), ..p };
            if !rest.cons.is_empty() {
                self.south(rest, reph);
            }
            return;
        };
        if let Some(t) = aspirate {
            key.extend(t);
        }

        // Signs drawn separately.
        let mut before = Vec::new();
        let mut after = Vec::new();
        if !drawn {
            if sign_text.is_empty() {
                if is_base {
                    match &g.head_stroke {
                        Some(h) => before.extend(h),
                        None => self.bad(first, ""),
                    }
                }
            } else {
                let cx = Context { consonant, signs: &parts, after_ottu: false };
                let whole = g.signs.get(&sign_text).and_then(|c| choose(c, &cx)).map(<[u8]>::to_vec);
                match whole {
                    Some(w) if !parts.iter().any(|c| AFTER_SUBSCRIPTS.contains(c)) || n == k => before.extend(w),
                    _ => {
                        for &s in &parts {
                            let target = if AFTER_SUBSCRIPTS.contains(&s) && n > k { &mut after } else { &mut before };
                            match g.signs.get(&s.to_string()).and_then(|c| choose(c, &cx)) {
                                Some(glyph) => target.push(glyph.to_vec()),
                                None => self.unencodable.push((first, s)),
                            }
                        }
                    }
                }
            }
        }

        // Subscripts.
        let mut subs: Vec<u8> = Vec::new();
        let mut after_ottu = false;
        let mut j = k;
        let mut after_signs: Vec<Vec<u8>> = after;
        while j < n {
            let cx = Context { consonant, signs: &parts, after_ottu };
            let pair = (j + 1 < n)
                .then(|| g.ottus.get(&format!("{}{}", p.cons[j].1, p.cons[j + 1].1)))
                .flatten()
                .and_then(|c| choose(c, &cx));
            if let Some(glyph) = pair {
                subs.extend(glyph);
                j += 2;
                after_ottu = true;
                continue;
            }
            // The last subscript drawn with the sign that follows it.
            if j + 1 == n && after_signs.len() == 1 {
                let with = parts.iter().find(|c| AFTER_SUBSCRIPTS.contains(c));
                if let Some(s) = with {
                    if let Some(glyph) = g.ottus.get(&format!("{}{s}", p.cons[j].1)).and_then(|c| choose(c, &cx)) {
                        subs.extend(glyph);
                        after_signs.clear();
                        j += 1;
                        continue;
                    }
                }
            }
            match g.ottus.get(&p.cons[j].1).and_then(|c| choose(c, &cx)) {
                Some(glyph) => subs.extend(glyph),
                None => self.bad(p.cons[j].0, &p.cons[j].1),
            }
            after_ottu = true;
            j += 1;
        }

        // Write: forms with tails take the subscripts inside them.
        let tail = if drawn && !subs.is_empty() {
            sign_text.chars().next().and_then(|s| self.table.tails.get(&s)).copied().unwrap_or(0)
        } else {
            0
        };
        let split = key.len().saturating_sub(tail);
        self.out.extend(&key[..split]);
        self.out.extend(before.concat());
        let tail_bytes: Vec<u8> = key[split..]
            .iter()
            .map(|b| self.table.after_ottu.get(b).copied().unwrap_or(*b))
            .collect();
        self.out.extend(&subs);
        self.out.extend(tail_bytes);
        self.out.extend(after_signs.concat());
        if reph {
            let cx = Context { consonant, signs: &parts, after_ottu: !subs.is_empty() };
            let choices: Vec<Choice> = g
                .reph
                .iter()
                .map(|(_, c)| Choice { key: c.key.clone(), prefer: c.prefer.clone() })
                .collect();
            if let Some(glyph) = choose(&choices, &cx) {
                self.out.extend(glyph);
            }
        }
        for &(o, m) in &p.mods {
            self.modifier(o, m);
        }
    }

    fn modifier(&mut self, o: usize, m: char) {
        match self.g.mods.get(&m.to_string()) {
            Some(k) => self.out.extend(k.clone()),
            None => self.unencodable.push((o, m)),
        }
    }

    fn vowel(&mut self, ak: &[(usize, char)]) {
        let g = self.g;
        let (o, v) = ak[0];
        let rest: Vec<(usize, char)> = ak[1..].to_vec();
        let signs: String = rest.iter().filter(|&&(_, c)| class(c) == Class::VowelSign).map(|&(_, c)| c).collect();
        let letter = format!("{v}{signs}");
        if let Some(k) = g.letters.get(&letter) {
            self.out.extend(k.clone());
        } else if let Some(k) = g.letters.get(&v.to_string()) {
            self.out.extend(k.clone());
            for s in signs.chars() {
                self.north_sign(o, s);
            }
        } else {
            // Vowel letters the font builds from parts.
            let parts: Option<(&str, &str)> = match v {
                '\u{0906}' => Some(("\u{0905}", "\u{093E}")),
                '\u{0913}' => Some(("\u{0905}", "\u{094B}")),
                '\u{0914}' => Some(("\u{0905}", "\u{094C}")),
                '\u{0910}' => Some(("\u{090F}", "\u{0947}")),
                '\u{0911}' => Some(("\u{0905}", "\u{0949}")),
                _ => None,
            };
            let ii_reph = v == '\u{0908}' && g.letters.contains_key("\u{0907}") && !g.reph.is_empty();
            if let Some((l, s)) = parts.filter(|(l, _)| g.letters.contains_key(*l)) {
                self.out.extend(g.letters[l].clone());
                for c in s.chars() {
                    self.north_sign(o, c);
                }
            } else if ii_reph {
                self.out.extend(g.letters["\u{0907}"].clone());
                if let Some((_, c)) = g.reph.iter().find(|(v, _)| v.is_empty()) {
                    self.out.extend(c.key.clone());
                }
            } else {
                self.unencodable.push((o, v));
            }
        }
        for &(o, c) in &rest {
            if class(c) == Class::Modifier {
                self.modifier(o, c);
            }
        }
    }

    fn single(&mut self, (o, c): (usize, char)) {
        let g = self.g;
        if class(c) == Class::Joiner {
            return;
        }
        if let Some(k) = g.literals.get(&c.to_string()) {
            self.out.extend(k.clone());
            return;
        }
        if let Some(k) = g.mods.get(&c.to_string()) {
            self.out.extend(k.clone());
            return;
        }
        let c = ascii_digit(c).unwrap_or(c);
        match windows_1252_byte(c) {
            Some(b) if c.is_whitespace() || (c as u32) < 0x100 && !g.key_starts.contains(&b) => self.out.push(b),
            _ => self.unencodable.push((o, c)),
        }
    }
}
