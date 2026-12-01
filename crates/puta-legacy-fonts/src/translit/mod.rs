//! Transliteration between Devanagari, Kannada, Telugu and the roman schemes
//! IAST, ISO 15919, ITRANS, Baraha and RTS, in any direction.
//!
//! The method follows sanscript.js (MIT): text is turned into a scheme-independent
//! pivot ([`data::Tok`], one token per Unicode letter, mark or sign) and written out
//! in the target scheme. Brahmic text maps to the pivot character by character, so
//! script-to-script conversion keeps every letter the target script has. Roman text
//! is parsed greedily, longest spelling first, with the inherent vowel and the
//! virama supplied wherever roman spelling leaves them out. The scheme tables are
//! in `roman.rs`, which also documents how short and long e/o are treated.
//!
//! Anything the source scheme does not recognise (spaces, punctuation, Latin text in
//! a script, characters from other scripts) passes through unchanged. Roman input
//! between `##` markers is not converted. Case is ignored for IAST and ISO 15919
//! input (output is lower case) and significant for ITRANS, Baraha and RTS.

mod data;
mod roman;

use data::{Brahmi, Tok};

/// A script or romanisation scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
    /// Devanagari script.
    Devanagari,
    /// Kannada script.
    Kannada,
    /// Telugu script.
    Telugu,
    /// IAST.
    Iast,
    /// ISO 15919.
    Iso15919,
    /// ITRANS.
    Itrans,
    /// Baraha phonetic input.
    Baraha,
    /// RTS (Rice Transliteration Standard) phonetic input for Telugu.
    Rts,
}

impl Scheme {
    /// Every scheme.
    pub const ALL: [Scheme; 8] = [
        Scheme::Devanagari,
        Scheme::Kannada,
        Scheme::Telugu,
        Scheme::Iast,
        Scheme::Iso15919,
        Scheme::Itrans,
        Scheme::Baraha,
        Scheme::Rts,
    ];

    /// True for the three Brahmic scripts, false for roman schemes.
    pub fn is_script(self) -> bool {
        self.script().is_some()
    }

    /// Lowercase name: `devanagari`, `kannada`, `telugu`, `iast`, `iso15919`,
    /// `itrans`, `baraha`, `rts`.
    pub fn name(self) -> &'static str {
        match self {
            Scheme::Devanagari => "devanagari",
            Scheme::Kannada => "kannada",
            Scheme::Telugu => "telugu",
            Scheme::Iast => "iast",
            Scheme::Iso15919 => "iso15919",
            Scheme::Itrans => "itrans",
            Scheme::Baraha => "baraha",
            Scheme::Rts => "rts",
        }
    }

    /// The scheme with this name (case, spaces, hyphens and `iso` / `iso 15919`
    /// spellings ignored).
    pub fn from_name(name: &str) -> Option<Scheme> {
        let n: String = name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        Scheme::ALL
            .into_iter()
            .find(|s| s.name() == n || (*s == Scheme::Iso15919 && n == "iso"))
    }

    fn script(self) -> Option<Brahmi> {
        match self {
            Scheme::Devanagari => Some(Brahmi::Devanagari),
            Scheme::Kannada => Some(Brahmi::Kannada),
            Scheme::Telugu => Some(Brahmi::Telugu),
            _ => None,
        }
    }

    fn roman(self) -> Option<&'static roman::Roman> {
        match self {
            Scheme::Iast => Some(&roman::IAST),
            Scheme::Iso15919 => Some(&roman::ISO15919),
            Scheme::Itrans => Some(&roman::ITRANS),
            Scheme::Baraha => Some(&roman::BARAHA),
            Scheme::Rts => Some(&roman::RTS),
            _ => None,
        }
    }
}

/// Converts `text` from one scheme to another.
pub fn transliterate(from: Scheme, to: Scheme, text: &str) -> String {
    if from == to {
        return text.to_string();
    }
    let dr = matches!(from, Scheme::Kannada | Scheme::Telugu)
        || matches!(to, Scheme::Kannada | Scheme::Telugu);
    let toks = match (from.script(), from.roman()) {
        (Some(b), _) => parse_brahmic(b, text),
        (None, Some(r)) => roman::parse(r, text, dr),
        (None, None) => return text.to_string(),
    };
    match (to.script(), to.roman()) {
        (Some(b), _) => render_brahmic(b, &toks),
        (None, Some(r)) => roman::render(r, &expand_om(&toks, !r.om.is_empty()), dr),
        (None, None) => text.to_string(),
    }
}

/// Without a spelling for ॐ, it is written as ō and an anusvara.
fn expand_om(toks: &[Tok], has_om: bool) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    for &t in toks {
        if t == Tok::Om && !has_om {
            out.extend([Tok::Vowel(data::V_O_LONG), Tok::Anusvara]);
        } else {
            out.push(t);
        }
    }
    out
}

fn parse_brahmic(b: Brahmi, text: &str) -> Vec<Tok> {
    use unicode_normalization::UnicodeNormalization;
    let map = data::char_map(b);
    let mut out: Vec<Tok> = Vec::with_capacity(text.len());
    for c in text.nfc() {
        match map.get(&c) {
            Some(&(Tok::Nukta, _)) if b == Brahmi::Devanagari => {
                // ऱ and ऴ are the Dravidian ṟ and ḻ.
                match out.last().copied() {
                    Some(Tok::Cons(data::C_R)) => {
                        out.pop();
                        out.push(Tok::Cons(data::C_RR));
                    }
                    Some(Tok::Cons(data::C_LL)) => {
                        out.pop();
                        out.push(Tok::Cons(data::C_LLL));
                    }
                    _ => out.push(Tok::Nukta),
                }
            }
            Some(&(tok, nukta)) => {
                out.push(tok);
                if nukta {
                    out.push(Tok::Nukta);
                }
            }
            None => out.push(Tok::Lit(c)),
        }
    }
    out
}

fn render_brahmic(b: Brahmi, toks: &[Tok]) -> String {
    let mut out = String::with_capacity(toks.len() * 3);
    // Letters a script lacks (the Devanagari candra vowels) become the short vowel.
    let fallback = |v: u8| match v {
        data::V_CANDRA_E => data::V_E_SHORT,
        data::V_CANDRA_O => data::V_O_SHORT,
        v => v,
    };
    for &t in toks {
        match t {
            Tok::Vowel(v) => out.extend(b.vowel(v).or_else(|| b.vowel(fallback(v)))),
            Tok::Sign(v) => out.extend(b.sign(v).or_else(|| b.sign(fallback(v)))),
            Tok::Cons(c) => out.push(b.cons(c)),
            Tok::Virama => out.push(b.virama()),
            Tok::Nukta => out.push(b.nukta()),
            Tok::Anusvara
            | Tok::Visarga
            | Tok::Candrabindu
            | Tok::Avagraha
            | Tok::Jihvamuliya
            | Tok::Upadhmaniya => {
                // Marks only Kannada has (jihvamuliya, upadhmaniya) keep their character.
                out.extend(b.mark(t).or_else(|| Brahmi::Kannada.mark(t)));
            }
            Tok::Om => {
                if b == Brahmi::Devanagari {
                    out.push(data::OM);
                } else {
                    out.extend(b.vowel(data::V_O_LONG));
                    out.extend(b.mark(Tok::Anusvara));
                }
            }
            Tok::Digit(d) => out.push(b.digit(d)),
            Tok::Danda => out.push(data::DANDA),
            Tok::DoubleDanda => out.push(data::DOUBLE_DANDA),
            Tok::Lit(c) => out.push(c),
        }
    }
    out
}
