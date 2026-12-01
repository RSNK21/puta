//! Roman schemes: IAST, ISO 15919, ITRANS, Baraha and RTS.
//!
//! Each scheme lists how it writes every pivot letter (the "canonical" spelling used
//! for output) and which extra spellings it accepts on input. Parsing is greedy
//! longest-match over those spellings, in the manner of sanscript.js; an inherent
//! vowel is implied after a consonant and a virama is inserted wherever a
//! consonant is not followed by a vowel.
//!
//! # Short and long e/o
//!
//! Devanagari has one e and one o in Sanskrit, Kannada and Telugu have short and
//! long. IAST, ITRANS and ISO 15919 input is therefore read according to the other
//! end of the conversion (`dr` below): when the text goes to or comes from Kannada
//! or Telugu, a bare `e`/`o` is the *short* vowel and `ē`/`ō` (IAST, ISO) or `E`/`O`
//! (ITRANS) the long one; otherwise a bare `e`/`o` is the long vowel, and the short
//! vowel is written `ĕ`/`ŏ` (ITRANS `è`/`ò`). Baraha and RTS always use `e`/`o` for
//! short and `E`/`O` for long.
//!
//! # RTS
//!
//! The Rice Transliteration Standard as used for typing Telugu: vowels `a A i I u U
//! R RU e E ai o O au`; consonants `k kh g gh ~m c ch j jh ~n T Th D Dh N t th d dh
//! n p ph b bh m y r l v sh S s h L` with `~r` for ఱ and `zh` for ఴ; `M` anusvara,
//! `H` visarga, `~M` arasunna (candrabindu), `'` avagraha, `&` an explicit virama
//! (input only, since a virama is implied between consonants), and `ksh` for క్ష.

use std::collections::HashMap;
use std::sync::OnceLock;

use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

use super::data::*;

type EoIn = [(&'static [&'static str], &'static [&'static str]); 4];

/// A roman scheme's spellings.
pub(crate) struct Roman {
    /// Input is lower-cased before matching (IAST, ISO 15919).
    pub lowercase: bool,
    /// Spellings are matched in decomposed (NFD) form.
    pub nfd: bool,
    /// Independent vowels by pivot index; the e/o slots are in `eo_out`.
    pub vowels: [&'static str; NVOWELS],
    /// Output for short e, long e, short o, long o: `[non-Dravidian, Dravidian]`.
    pub eo_out: [[&'static str; 2]; 4],
    /// Input spellings of those four vowels: `(non-Dravidian, Dravidian)`.
    pub eo_in: EoIn,
    pub cons: [&'static str; NCONS],
    /// Consonant + nukta written as one letter.
    pub nukta_cons: &'static [(u8, &'static str)],
    /// Spelling of a nukta after a consonant (empty: dropped).
    pub nukta: &'static str,
    /// Anusvara, visarga, candrabindu, avagraha, jihvamuliya, upadhmaniya.
    pub marks: [&'static str; 6],
    pub om: &'static str,
    /// Explicit virama (input only).
    pub virama_in: &'static str,
    /// ZWJ and ZWNJ.
    pub joiners: [&'static str; 2],
    /// Written between two letters that would otherwise read as one.
    pub sep: char,
    /// Extra input spellings: (alias, canonical spelling).
    pub aliases: &'static [(&'static str, &'static str)],
}

const IAST_CONS: [&str; NCONS] = [
    "k", "kh", "g", "gh", "ṅ", "c", "ch", "j", "jh", "ñ", "ṭ", "ṭh", "ḍ", "ḍh", "ṇ", "t", "th",
    "d", "dh", "n", "p", "ph", "b", "bh", "m", "y", "r", "ṟ", "l", "ḷ", "ḻ", "v", "ś", "ṣ", "s",
    "h",
];

const IAST_EO_OUT: [[&str; 2]; 4] = [["ĕ", "e"], ["e", "ē"], ["ŏ", "o"], ["o", "ō"]];
const IAST_EO_IN: EoIn = [
    (&["ĕ"], &["e", "ĕ"]),
    (&["e", "ē"], &["ē"]),
    (&["ŏ"], &["o", "ŏ"]),
    (&["o", "ō"], &["ō"]),
];

pub(crate) static IAST: Roman = Roman {
    lowercase: true,
    nfd: true,
    vowels: [
        "a", "ā", "i", "ī", "u", "ū", "ṛ", "ṝ", "l̥", "l̥̄", "", "", "ai", "", "", "au", "ê", "ô",
    ],
    eo_out: IAST_EO_OUT,
    eo_in: IAST_EO_IN,
    cons: IAST_CONS,
    nukta_cons: &[],
    nukta: "\u{323}",
    marks: ["ṃ", "ḥ", "m̐", "'", "ẖ", "ḫ"],
    om: "",
    virama_in: "",
    joiners: ["", ""],
    sep: ':',
    aliases: &[("ṁ", "ṃ"), ("r̥", "ṛ"), ("r̥̄", "ṝ"), ("ḹ", "l̥̄")],
};

pub(crate) static ISO15919: Roman = Roman {
    lowercase: true,
    nfd: true,
    vowels: [
        "a", "ā", "i", "ī", "u", "ū", "r̥", "r̥̄", "l̥", "l̥̄", "", "", "ai", "", "", "au", "ê", "ô",
    ],
    eo_out: [["ĕ", "e"], ["ē", "ē"], ["ŏ", "o"], ["ō", "ō"]],
    eo_in: IAST_EO_IN,
    cons: IAST_CONS,
    nukta_cons: &[],
    nukta: "\u{323}",
    marks: ["ṁ", "ḥ", "m̐", "'", "ẖ", "ḫ"],
    om: "",
    virama_in: "",
    joiners: ["", ""],
    sep: ':',
    aliases: &[("ṃ", "ṁ"), ("ṛ", "r̥"), ("ṝ", "r̥̄"), ("ḹ", "l̥̄")],
};

pub(crate) static ITRANS: Roman = Roman {
    lowercase: false,
    nfd: false,
    vowels: [
        "a", "A", "i", "I", "u", "U", "RRi", "RRI", "LLi", "LLI", "", "", "ai", "", "", "au", "",
        "",
    ],
    eo_out: [["è", "e"], ["e", "E"], ["ò", "o"], ["o", "O"]],
    eo_in: [
        (&["è"], &["e", "è"]),
        (&["e", "E"], &["E"]),
        (&["ò"], &["o", "ò"]),
        (&["o", "O"], &["O"]),
    ],
    cons: [
        "k", "kh", "g", "gh", "~N", "ch", "Ch", "j", "jh", "~n", "T", "Th", "D", "Dh", "N", "t",
        "th", "d", "dh", "n", "p", "ph", "b", "bh", "m", "y", "r", "r2", "l", "L", "zh", "v", "sh",
        "Sh", "s", "h",
    ],
    nukta_cons: &[
        (C_K, "q"),
        (C_KH, "K"),
        (C_G, "G"),
        (C_J, "z"),
        (C_DD, ".D"),
        (C_DDH, ".Dh"),
        (C_PH, "f"),
        (C_Y, "Y"),
    ],
    nukta: "",
    marks: ["M", "H", ".N", ".a", "", ""],
    om: "OM",
    virama_in: "",
    joiners: ["", ""],
    sep: '_',
    aliases: &[
        ("aa", "A"),
        ("ii", "I"),
        ("ee", "I"),
        ("uu", "U"),
        ("oo", "U"),
        ("R^i", "RRi"),
        ("R^I", "RRI"),
        ("L^i", "LLi"),
        ("L^I", "LLI"),
        ("Ri", "RRi"),
        ("RI", "RRI"),
        ("R", "RRi"),
        ("RR", "RRI"),
        (".m", "M"),
        (".n", "M"),
        ("N^", "~N"),
        ("c", "ch"),
        ("C", "Ch"),
        ("chh", "Ch"),
        ("JN", "~n"),
        ("w", "v"),
        ("S", "Sh"),
        ("x", "kSh"),
        ("GY", "j~n"),
        ("dny", "j~n"),
        ("AUM", "OM"),
    ],
};

pub(crate) static BARAHA: Roman = Roman {
    lowercase: false,
    nfd: false,
    vowels: [
        "a", "A", "i", "I", "u", "U", "~ru", "~rU", "~lu", "~lU", "", "", "ai", "", "", "au", "",
        "",
    ],
    eo_out: [["e", "e"], ["E", "E"], ["o", "o"], ["O", "O"]],
    eo_in: [
        (&["e"], &["e"]),
        (&["E"], &["E"]),
        (&["o"], &["o"]),
        (&["O"], &["O"]),
    ],
    cons: [
        "k", "kh", "g", "gh", "~g", "ch", "Ch", "j", "jh", "~j", "T", "Th", "D", "Dh", "N", "t",
        "th", "d", "dh", "n", "p", "ph", "b", "bh", "m", "y", "r", "rx", "l", "L", "Lx", "v", "sh",
        "Sh", "s", "h",
    ],
    nukta_cons: &[(C_J, "z"), (C_PH, "f")],
    nukta: "x",
    marks: ["M", "H", "~M", "&", "", ""],
    om: "OM",
    virama_in: "",
    joiners: ["^", "^^"],
    sep: '_',
    aliases: &[
        ("aa", "A"),
        ("ee", "I"),
        ("oo", "U"),
        ("ou", "au"),
        ("Ru", "~ru"),
        ("RU", "~rU"),
        ("K", "kh"),
        ("G", "gh"),
        ("c", "ch"),
        ("C", "Ch"),
        ("J", "jh"),
        ("P", "ph"),
        ("B", "bh"),
        ("w", "v"),
        ("S", "sh"),
        ("R", "rx"),
        ("~h", "h"),
        ("jx", "z"),
        ("Px", "f"),
    ],
};

pub(crate) static RTS: Roman = Roman {
    lowercase: false,
    nfd: false,
    vowels: [
        "a", "A", "i", "I", "u", "U", "R", "RU", "~lu", "~lU", "", "", "ai", "", "", "au", "", "",
    ],
    eo_out: [["e", "e"], ["E", "E"], ["o", "o"], ["O", "O"]],
    eo_in: [
        (&["e"], &["e"]),
        (&["E"], &["E"]),
        (&["o"], &["o"]),
        (&["O"], &["O"]),
    ],
    cons: [
        "k", "kh", "g", "gh", "~m", "c", "ch", "j", "jh", "~n", "T", "Th", "D", "Dh", "N", "t",
        "th", "d", "dh", "n", "p", "ph", "b", "bh", "m", "y", "r", "~r", "l", "L", "zh", "v", "sh",
        "S", "s", "h",
    ],
    nukta_cons: &[],
    nukta: "",
    marks: ["M", "H", "~M", "'", "", ""],
    om: "OM",
    virama_in: "&",
    joiners: ["", ""],
    sep: '_',
    aliases: &[
        ("aa", "A"),
        ("ii", "I"),
        ("ee", "I"),
        ("uu", "U"),
        ("oo", "U"),
        ("Ru", "R"),
        ("RRU", "RU"),
        ("chh", "ch"),
        ("Ch", "ch"),
        ("Sh", "S"),
        ("w", "v"),
        ("ksh", "kS"),
    ],
};

fn norm(r: &Roman, s: &str) -> String {
    let lowered;
    let s = if r.lowercase {
        lowered = s.to_lowercase();
        lowered.as_str()
    } else {
        s
    };
    if r.nfd {
        s.nfd().collect()
    } else {
        s.nfc().collect()
    }
}

/// Builds pivot tokens from parsed units, adding the viramas and vowel signs
/// that roman spelling leaves implicit.
#[derive(Default)]
struct Builder {
    out: Vec<Tok>,
    after_cons: bool,
}

impl Builder {
    fn push(&mut self, t: Tok) {
        match t {
            Tok::Vowel(v) => {
                if self.after_cons {
                    if v != 0 {
                        self.out.push(Tok::Sign(v));
                    }
                } else {
                    self.out.push(t);
                }
                self.after_cons = false;
            }
            Tok::Cons(_) => {
                if self.after_cons {
                    self.out.push(Tok::Virama);
                }
                self.out.push(t);
                self.after_cons = true;
            }
            Tok::Nukta => self.out.push(t),
            Tok::Virama => {
                self.out.push(t);
                self.after_cons = false;
            }
            _ => {
                if self.after_cons {
                    self.out.push(Tok::Virama);
                }
                self.out.push(t);
                self.after_cons = false;
            }
        }
    }

    fn finish(mut self) -> Vec<Tok> {
        if self.after_cons {
            self.out.push(Tok::Virama);
        }
        self.out
    }
}

struct Entry {
    chars: Vec<char>,
    toks: Vec<Tok>,
    /// The spelling ends in a letter (a separator may follow it).
    alpha_end: bool,
}

struct Table {
    by_first: HashMap<char, Vec<Entry>>,
    /// Every spelling, for the ambiguity check when writing.
    all: Vec<Vec<char>>,
}

fn tokenize_primary(map: &HashMap<String, Vec<Tok>>, text: &str) -> Vec<Tok> {
    let chars: Vec<char> = text.chars().collect();
    let max = map.keys().map(|k| k.chars().count()).max().unwrap_or(1);
    let mut b = Builder::default();
    let mut i = 0;
    while i < chars.len() {
        let hit = (1..=max.min(chars.len() - i)).rev().find_map(|n| {
            let s: String = chars[i..i + n].iter().collect();
            map.get(&s).map(|t| (t, n))
        });
        match hit {
            Some((toks, n)) => {
                for &t in toks {
                    b.push(t);
                }
                i += n;
            }
            None => {
                b.push(Tok::Lit(chars[i]));
                i += 1;
            }
        }
    }
    // The result is a complete unit: no trailing virama.
    b.out
}

fn build_table(r: &Roman, dr: bool) -> Table {
    let mut m: HashMap<String, Vec<Tok>> = HashMap::new();
    let add = |m: &mut HashMap<String, Vec<Tok>>, s: &str, toks: Vec<Tok>| {
        if !s.is_empty() {
            m.entry(norm(r, s)).or_insert(toks);
        }
    };
    // Dravidian-column spellings of e/o first so they win over the other column.
    let eo_toks = [V_E_SHORT, V_E_LONG, V_O_SHORT, V_O_LONG];
    for (k, &v) in eo_toks.iter().enumerate() {
        let (nodr, drs) = r.eo_in[k];
        for s in if dr { drs } else { nodr } {
            add(&mut m, s, vec![Tok::Vowel(v)]);
        }
    }
    for (v, s) in r.vowels.iter().enumerate() {
        add(&mut m, s, vec![Tok::Vowel(v as u8)]);
    }
    for (c, s) in r.cons.iter().enumerate() {
        add(&mut m, s, vec![Tok::Cons(c as u8)]);
    }
    for &(c, s) in r.nukta_cons {
        add(&mut m, s, vec![Tok::Cons(c), Tok::Nukta]);
    }
    add(&mut m, r.nukta, vec![Tok::Nukta]);
    let marks = [
        Tok::Anusvara,
        Tok::Visarga,
        Tok::Candrabindu,
        Tok::Avagraha,
        Tok::Jihvamuliya,
        Tok::Upadhmaniya,
    ];
    for (t, s) in marks.iter().zip(r.marks) {
        add(&mut m, s, vec![*t]);
    }
    add(&mut m, r.om, vec![Tok::Om]);
    add(&mut m, "|", vec![Tok::Danda]);
    add(&mut m, "||", vec![Tok::DoubleDanda]);
    add(&mut m, r.virama_in, vec![Tok::Virama]);
    add(&mut m, r.joiners[0], vec![Tok::Lit('\u{200D}')]);
    add(&mut m, r.joiners[1], vec![Tok::Lit('\u{200C}')]);
    // The other column's e/o spellings, unless they mean something else already.
    for (k, &v) in eo_toks.iter().enumerate() {
        let (nodr, drs) = r.eo_in[k];
        let second = if dr { nodr } else { drs };
        for s in second {
            add(&mut m, s, vec![Tok::Vowel(v)]);
        }
    }
    let primary = m.clone();
    for &(alias, target) in r.aliases {
        let toks = tokenize_primary(&primary, &norm(r, target));
        if !alias.is_empty() {
            m.entry(norm(r, alias)).or_insert(toks);
        }
    }
    let mut by_first: HashMap<char, Vec<Entry>> = HashMap::new();
    let mut all = Vec::new();
    for (s, toks) in m {
        let chars: Vec<char> = s.chars().collect();
        let alpha_end = chars.last().is_some_and(|c| c.is_alphabetic());
        all.push(chars.clone());
        if let Some(&first) = chars.first() {
            by_first.entry(first).or_default().push(Entry {
                chars,
                toks,
                alpha_end,
            });
        }
    }
    for v in by_first.values_mut() {
        v.sort_by_key(|e| std::cmp::Reverse(e.chars.len()));
    }
    Table { by_first, all }
}

fn table(r: &'static Roman, dr: bool) -> &'static Table {
    static TABLES: [OnceLock<Table>; 10] = [const { OnceLock::new() }; 10];
    let idx = [&IAST, &ISO15919, &ITRANS, &BARAHA, &RTS]
        .iter()
        .position(|x| std::ptr::eq(*x, r))
        .unwrap_or(0);
    TABLES[idx * 2 + usize::from(dr)].get_or_init(|| build_table(r, dr))
}

fn is_letterish(c: char) -> bool {
    c.is_alphabetic() || canonical_combining_class(c) != 0
}

/// Roman text to pivot tokens.
pub(crate) fn parse(r: &'static Roman, text: &str, dr: bool) -> Vec<Tok> {
    let t = table(r, dr);
    let chars: Vec<char> = norm(r, text).chars().collect();
    let mut b = Builder::default();
    let mut i = 0;
    let mut prev_alpha = false;
    while i < chars.len() {
        let c = chars[i];
        // ##…## passes through untouched.
        if c == '#' && chars.get(i + 1) == Some(&'#') {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1))
                .find(|&j| chars[j] == '#' && chars[j + 1] == '#')
            {
                for &l in &chars[i + 2..end] {
                    b.push(Tok::Lit(l));
                }
                i = end + 2;
                prev_alpha = false;
                continue;
            }
        }
        let hit = t.by_first.get(&c).and_then(|es| {
            es.iter()
                .find(|e| chars[i..].starts_with(&e.chars))
                .map(|e| (&e.toks, e.chars.len(), e.alpha_end))
        });
        if let Some((toks, n, alpha)) = hit {
            for &tok in toks {
                b.push(tok);
            }
            i += n;
            prev_alpha = alpha;
            continue;
        }
        if c == r.sep && prev_alpha && chars.get(i + 1).is_some_and(|&n| is_letterish(n)) {
            i += 1;
            continue;
        }
        if let Some(d) = c.to_digit(10).filter(|_| c.is_ascii_digit()) {
            b.push(Tok::Digit(d as u8));
        } else {
            b.push(Tok::Lit(c));
        }
        i += 1;
        prev_alpha = false;
    }
    b.finish()
}

fn vowel_str(r: &Roman, v: u8, dr: bool) -> &'static str {
    let d = usize::from(dr);
    match v {
        V_E_SHORT => r.eo_out[0][d],
        V_E_LONG => r.eo_out[1][d],
        V_O_SHORT => r.eo_out[2][d],
        V_O_LONG => r.eo_out[3][d],
        V_CANDRA_E | V_CANDRA_O => {
            let s = r.vowels[usize::from(v)];
            if s.is_empty() {
                vowel_str(
                    r,
                    if v == V_CANDRA_E {
                        V_E_SHORT
                    } else {
                        V_O_SHORT
                    },
                    dr,
                )
            } else {
                s
            }
        }
        _ => r.vowels[usize::from(v)],
    }
}

/// Writes pieces, inserting the scheme's separator where two neighbouring
/// pieces would read back as one different letter.
struct Writer<'a> {
    r: &'static Roman,
    table: &'a Table,
    out: String,
    last: Option<Vec<char>>,
}

impl Writer<'_> {
    fn ambiguous(&self, last: &[char], next: &[char]) -> bool {
        let joined: Vec<char> = last.iter().chain(next).copied().collect();
        self.table
            .all
            .iter()
            .any(|t| t.len() > last.len() && t.starts_with(last) && joined.starts_with(t))
    }

    fn piece(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let chars: Vec<char> = norm(self.r, s).chars().collect();
        if let Some(last) = &self.last {
            if self.ambiguous(last, &chars) {
                self.out.push(self.r.sep);
            }
        }
        self.out.extend(chars.iter());
        self.last = Some(chars);
    }

    fn raw(&mut self, c: char) {
        self.out.push(c);
        self.last = None;
    }
}

/// Pivot tokens to roman text (NFC).
pub(crate) fn render(r: &'static Roman, toks: &[Tok], dr: bool) -> String {
    let mut w = Writer {
        r,
        table: table(r, dr),
        out: String::new(),
        last: None,
    };
    let mut pending_a = false;
    let mut i = 0;
    while i < toks.len() {
        let tok = toks[i];
        i += 1;
        if pending_a {
            match tok {
                Tok::Nukta => {}
                Tok::Sign(_) | Tok::Virama => pending_a = false,
                _ => {
                    w.piece(r.vowels[0]);
                    pending_a = false;
                }
            }
        }
        match tok {
            Tok::Vowel(v) | Tok::Sign(v) => w.piece(vowel_str(r, v, dr)),
            Tok::Cons(c) => {
                let joined = if toks.get(i) == Some(&Tok::Nukta) {
                    r.nukta_cons.iter().find(|&&(k, _)| k == c).map(|&(_, s)| s)
                } else {
                    None
                };
                match joined {
                    Some(s) => {
                        i += 1;
                        w.piece(s);
                    }
                    None => w.piece(r.cons[usize::from(c)]),
                }
                pending_a = true;
            }
            Tok::Nukta => w.piece(r.nukta),
            Tok::Virama => {}
            Tok::Anusvara => mark(&mut w, 0, '\u{0902}'),
            Tok::Visarga => mark(&mut w, 1, '\u{0903}'),
            Tok::Candrabindu => mark(&mut w, 2, '\u{0901}'),
            Tok::Avagraha => mark(&mut w, 3, '\u{093D}'),
            Tok::Jihvamuliya => mark(&mut w, 4, '\u{0CF1}'),
            Tok::Upadhmaniya => mark(&mut w, 5, '\u{0CF2}'),
            Tok::Om => w.piece(r.om),
            Tok::Danda => w.piece("|"),
            Tok::DoubleDanda => w.piece("||"),
            Tok::Digit(d) => w.raw(char::from(b'0' + d)),
            Tok::Lit('\u{200D}') if !r.joiners[0].is_empty() => w.piece(r.joiners[0]),
            Tok::Lit('\u{200C}') if !r.joiners[1].is_empty() => w.piece(r.joiners[1]),
            Tok::Lit(c) => w.raw(c),
        }
    }
    if pending_a {
        w.piece(r.vowels[0]);
    }
    w.out.nfc().collect()
}

/// A mark the scheme has no spelling for keeps its original character.
fn mark(w: &mut Writer, slot: usize, native: char) {
    let s = w.r.marks[slot];
    if s.is_empty() {
        w.raw(native);
    } else {
        w.piece(s);
    }
}
