//! Brahmic script data: the pivot token type and the Unicode characters of
//! Devanagari, Kannada and Telugu, indexed by the same letter numbers.

use std::collections::HashMap;
use std::sync::OnceLock;

/// One unit of the pivot form. Brahmic text maps to it one character at a time;
/// roman text is parsed into it. Consonants carry their inherent vowel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tok {
    /// Independent vowel (index into [`VOWELS`]).
    Vowel(u8),
    /// Dependent vowel sign (`Sign(0)`, the inherent a, is never produced).
    Sign(u8),
    /// Consonant (index into the 36 consonants, `k` = 0 … `h` = 35).
    Cons(u8),
    Virama,
    Nukta,
    Anusvara,
    Visarga,
    Candrabindu,
    Avagraha,
    Jihvamuliya,
    Upadhmaniya,
    Om,
    Danda,
    DoubleDanda,
    Digit(u8),
    Lit(char),
}

/// Vowel indexes. Short and long e/o are separate vowels.
pub(crate) const V_E_SHORT: u8 = 10;
pub(crate) const V_E_LONG: u8 = 11;
pub(crate) const V_O_SHORT: u8 = 13;
pub(crate) const V_O_LONG: u8 = 14;
pub(crate) const V_CANDRA_E: u8 = 16;
pub(crate) const V_CANDRA_O: u8 = 17;
pub(crate) const NVOWELS: usize = 18;
pub(crate) const NCONS: usize = 36;

pub(crate) const C_K: u8 = 0;
pub(crate) const C_KH: u8 = 1;
pub(crate) const C_G: u8 = 2;
pub(crate) const C_J: u8 = 7;
pub(crate) const C_DD: u8 = 12;
pub(crate) const C_DDH: u8 = 13;
pub(crate) const C_N: u8 = 19;
pub(crate) const C_PH: u8 = 21;
pub(crate) const C_Y: u8 = 25;
pub(crate) const C_R: u8 = 26;
pub(crate) const C_RR: u8 = 27;
pub(crate) const C_LL: u8 = 29;
pub(crate) const C_LLL: u8 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Brahmi {
    Devanagari,
    Kannada,
    Telugu,
}

/// Independent vowels: a ā i ī u ū ṛ ṝ ḷ ḹ e ē ai o ō au ê ô (0 = none).
const DEV_V: [u32; NVOWELS] = [
    0x905, 0x906, 0x907, 0x908, 0x909, 0x90A, 0x90B, 0x960, 0x90C, 0x961, 0x90E, 0x90F, 0x910,
    0x912, 0x913, 0x914, 0x90D, 0x911,
];
const DEV_S: [u32; NVOWELS] = [
    0, 0x93E, 0x93F, 0x940, 0x941, 0x942, 0x943, 0x944, 0x962, 0x963, 0x946, 0x947, 0x948, 0x94A,
    0x94B, 0x94C, 0x945, 0x949,
];
const KN_V: [u32; NVOWELS] = [
    0xC85, 0xC86, 0xC87, 0xC88, 0xC89, 0xC8A, 0xC8B, 0xCE0, 0xC8C, 0xCE1, 0xC8E, 0xC8F, 0xC90,
    0xC92, 0xC93, 0xC94, 0, 0,
];
const KN_S: [u32; NVOWELS] = [
    0, 0xCBE, 0xCBF, 0xCC0, 0xCC1, 0xCC2, 0xCC3, 0xCC4, 0xCE2, 0xCE3, 0xCC6, 0xCC7, 0xCC8, 0xCCA,
    0xCCB, 0xCCC, 0, 0,
];
const TE_V: [u32; NVOWELS] = [
    0xC05, 0xC06, 0xC07, 0xC08, 0xC09, 0xC0A, 0xC0B, 0xC60, 0xC0C, 0xC61, 0xC0E, 0xC0F, 0xC10,
    0xC12, 0xC13, 0xC14, 0, 0,
];
const TE_S: [u32; NVOWELS] = [
    0, 0xC3E, 0xC3F, 0xC40, 0xC41, 0xC42, 0xC43, 0xC44, 0xC62, 0xC63, 0xC46, 0xC47, 0xC48, 0xC4A,
    0xC4B, 0xC4C, 0, 0,
];

fn ch(u: u32) -> Option<char> {
    if u == 0 {
        None
    } else {
        char::from_u32(u)
    }
}

impl Brahmi {
    fn vowels(self) -> &'static [u32; NVOWELS] {
        match self {
            Brahmi::Devanagari => &DEV_V,
            Brahmi::Kannada => &KN_V,
            Brahmi::Telugu => &TE_V,
        }
    }

    fn signs(self) -> &'static [u32; NVOWELS] {
        match self {
            Brahmi::Devanagari => &DEV_S,
            Brahmi::Kannada => &KN_S,
            Brahmi::Telugu => &TE_S,
        }
    }

    /// Code point of the letter `k`.
    fn cons_base(self) -> u32 {
        match self {
            Brahmi::Devanagari => 0x915,
            Brahmi::Kannada => 0xC95,
            Brahmi::Telugu => 0xC15,
        }
    }

    /// Independent vowel `v`, if the script has it.
    pub(crate) fn vowel(self, v: u8) -> Option<char> {
        ch(*self.vowels().get(usize::from(v))?)
    }

    /// Dependent vowel sign `v`, if the script has it.
    pub(crate) fn sign(self, v: u8) -> Option<char> {
        ch(*self.signs().get(usize::from(v))?)
    }

    /// Consonant `c` (0–35).
    pub(crate) fn cons(self, c: u8) -> char {
        let i = u32::from(c);
        let u = if i < 20 {
            self.cons_base() + i
        } else if i < 25 {
            // Skips the unassigned slot between n and p (Devanagari: ऩ).
            self.cons_base() + i + 1
        } else if self == Brahmi::Kannada && c == C_LLL {
            0xCDE
        } else {
            self.cons_base() + 0x1A + (i - 25)
        };
        char::from_u32(u).unwrap_or('\u{FFFD}')
    }

    pub(crate) fn virama(self) -> char {
        match self {
            Brahmi::Devanagari => '\u{94D}',
            Brahmi::Kannada => '\u{CCD}',
            Brahmi::Telugu => '\u{C4D}',
        }
    }

    pub(crate) fn nukta(self) -> char {
        match self {
            Brahmi::Devanagari => '\u{93C}',
            Brahmi::Kannada => '\u{CBC}',
            Brahmi::Telugu => '\u{C3C}',
        }
    }

    /// Anusvara, visarga, candrabindu, avagraha, jihvamuliya, upadhmaniya.
    pub(crate) fn mark(self, tok: Tok) -> Option<char> {
        let (a, v, c, av, j, u) = match self {
            Brahmi::Devanagari => (0x902, 0x903, 0x901, 0x93D, 0, 0),
            Brahmi::Kannada => (0xC82, 0xC83, 0xC81, 0xCBD, 0xCF1, 0xCF2),
            Brahmi::Telugu => (0xC02, 0xC03, 0xC01, 0xC3D, 0, 0),
        };
        ch(match tok {
            Tok::Anusvara => a,
            Tok::Visarga => v,
            Tok::Candrabindu => c,
            Tok::Avagraha => av,
            Tok::Jihvamuliya => j,
            Tok::Upadhmaniya => u,
            _ => 0,
        })
    }

    fn digit_base(self) -> u32 {
        match self {
            Brahmi::Devanagari => 0x966,
            Brahmi::Kannada => 0xCE6,
            Brahmi::Telugu => 0xC66,
        }
    }

    pub(crate) fn digit(self, n: u8) -> char {
        char::from_u32(self.digit_base() + u32::from(n)).unwrap_or('\u{FFFD}')
    }
}

pub(crate) const OM: char = '\u{950}';
pub(crate) const DANDA: char = '\u{964}';
pub(crate) const DOUBLE_DANDA: char = '\u{965}';

/// Character → token; the flag asks for a nukta after the token (precomposed
/// Devanagari nukta letters such as क़).
type CharMap = HashMap<char, (Tok, bool)>;

pub(crate) fn char_map(b: Brahmi) -> &'static CharMap {
    static MAPS: [OnceLock<CharMap>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let slot = match b {
        Brahmi::Devanagari => 0,
        Brahmi::Kannada => 1,
        Brahmi::Telugu => 2,
    };
    MAPS[slot].get_or_init(|| build_map(b))
}

fn build_map(b: Brahmi) -> CharMap {
    let mut m = CharMap::new();
    for v in 0..NVOWELS as u8 {
        if let Some(c) = b.vowel(v) {
            m.insert(c, (Tok::Vowel(v), false));
        }
        if let Some(c) = b.sign(v) {
            m.insert(c, (Tok::Sign(v), false));
        }
    }
    for c in 0..NCONS as u8 {
        m.insert(b.cons(c), (Tok::Cons(c), false));
    }
    for t in [
        Tok::Anusvara,
        Tok::Visarga,
        Tok::Candrabindu,
        Tok::Avagraha,
        Tok::Jihvamuliya,
        Tok::Upadhmaniya,
    ] {
        if let Some(c) = b.mark(t) {
            m.insert(c, (t, false));
        }
    }
    m.insert(b.virama(), (Tok::Virama, false));
    m.insert(b.nukta(), (Tok::Nukta, false));
    for n in 0..10u8 {
        m.insert(b.digit(n), (Tok::Digit(n), false));
    }
    m.insert(OM, (Tok::Om, false));
    m.insert(DANDA, (Tok::Danda, false));
    m.insert(DOUBLE_DANDA, (Tok::DoubleDanda, false));
    if b == Brahmi::Devanagari {
        // क़ ख़ ग़ ज़ ड़ ढ़ फ़ य़ and ऩ.
        for (u, c) in [
            (0x958, C_K),
            (0x959, C_KH),
            (0x95A, C_G),
            (0x95B, C_J),
            (0x95C, C_DD),
            (0x95D, C_DDH),
            (0x95E, C_PH),
            (0x95F, C_Y),
            (0x929, C_N),
        ] {
            if let Some(c0) = char::from_u32(u) {
                m.insert(c0, (Tok::Cons(c), true));
            }
        }
    }
    m
}
