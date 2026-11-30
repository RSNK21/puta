//! Character classes for the Brahmic blocks this crate handles.
//!
//! Devanagari (U+0900), Telugu (U+0C00) and Kannada (U+0C80) share the ISCII
//! layout, so a character's class follows from its offset inside its block.

use serde::{Deserialize, Serialize};

/// A writing system a legacy encoding produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Script {
    Kannada,
    Devanagari,
    Telugu,
    /// Latin letters with diacritics (IAST).
    Latin,
}

impl Script {
    /// First code point of the script's Unicode block, for the Brahmic scripts.
    pub fn block(self) -> Option<u32> {
        match self {
            Script::Devanagari => Some(0x0900),
            Script::Telugu => Some(0x0C00),
            Script::Kannada => Some(0x0C80),
            Script::Latin => None,
        }
    }

    /// The script whose Brahmic block holds `c`.
    pub fn of(c: char) -> Option<Script> {
        match c as u32 {
            0x0900..=0x097F => Some(Script::Devanagari),
            0x0C00..=0x0C7F => Some(Script::Telugu),
            0x0C80..=0x0CFF => Some(Script::Kannada),
            _ => None,
        }
    }

    pub(crate) fn char_at(self, offset: u32) -> Option<char> {
        self.block().and_then(|b| char::from_u32(b + offset))
    }

    pub(crate) fn virama(self) -> char {
        self.char_at(0x4D).unwrap_or('\u{094D}')
    }

    pub(crate) fn ra(self) -> char {
        self.char_at(0x30).unwrap_or('\u{0930}')
    }

    pub(crate) fn nukta(self) -> char {
        self.char_at(0x3C).unwrap_or('\u{093C}')
    }

    /// Devanagari draws conjuncts with half forms beside the full consonant; Kannada
    /// and Telugu draw subscripts below it.
    pub(crate) fn half_forms(self) -> bool {
        self == Script::Devanagari
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    Vowel,
    Consonant,
    VowelSign,
    Virama,
    Nukta,
    /// Anusvara, visarga, candrabindu and Vedic accents.
    Modifier,
    Digit,
    Joiner,
    Other,
}

impl Class {
    pub(crate) fn is_mark(self) -> bool {
        matches!(
            self,
            Class::VowelSign | Class::Virama | Class::Nukta | Class::Modifier
        )
    }
}

pub(crate) fn class(c: char) -> Class {
    if c == '\u{200C}' || c == '\u{200D}' {
        return Class::Joiner;
    }
    let Some(script) = Script::of(c) else {
        return Class::Other;
    };
    let o = c as u32 - script.block().unwrap_or(0);
    match o {
        0x00..=0x03 => Class::Modifier,
        0x04..=0x14 | 0x60 | 0x61 => Class::Vowel,
        0x15..=0x39 | 0x58..=0x5F => Class::Consonant,
        0x3A | 0x3B | 0x3E..=0x4C | 0x4E | 0x4F | 0x55..=0x57 | 0x62 | 0x63 => Class::VowelSign,
        0x3C => Class::Nukta,
        0x4D => Class::Virama,
        0x51..=0x54 if script == Script::Devanagari => Class::Modifier,
        0x66..=0x6F => Class::Digit,
        0x72..=0x77 if script == Script::Devanagari => Class::Vowel,
        0x79..=0x7F if script == Script::Devanagari => Class::Consonant,
        _ => Class::Other,
    }
}

/// The script's digit for an ASCII digit.
pub(crate) fn native_digit(script: Script, c: char) -> char {
    match (script.char_at(0x66), c.to_digit(10)) {
        (Some(zero), Some(d)) => char::from_u32(zero as u32 + d).unwrap_or(c),
        _ => c,
    }
}

/// The ASCII digit for a Brahmic digit.
pub(crate) fn ascii_digit(c: char) -> Option<char> {
    if class(c) != Class::Digit {
        return None;
    }
    let script = Script::of(c)?;
    let d = c as u32 - script.block()? - 0x66;
    char::from_digit(d, 10)
}

/// Aspirated partner of a Kannada (or Telugu/Devanagari) stop, for legacy fonts that
/// draw the aspirate as a tick on the plain letter.
pub(crate) fn aspirated(c: char) -> Option<char> {
    let script = Script::of(c)?;
    let o = c as u32 - script.block()?;
    // ka ga ca ja Ta Da ta da pa ba -> the next letter
    matches!(o, 0x15 | 0x17 | 0x1A | 0x1C | 0x1F | 0x21 | 0x24 | 0x26 | 0x2A | 0x2C)
        .then(|| script.char_at(o + 1))
        .flatten()
}

pub(crate) fn unaspirated(c: char) -> Option<char> {
    let script = Script::of(c)?;
    let o = c as u32 - script.block()?;
    matches!(o, 0x16 | 0x18 | 0x1B | 0x1D | 0x20 | 0x22 | 0x25 | 0x27 | 0x2B | 0x2D)
        .then(|| script.char_at(o - 1))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes() {
        assert_eq!(class('ಕ'), Class::Consonant);
        assert_eq!(class('क'), Class::Consonant);
        assert_eq!(class('క'), Class::Consonant);
        assert_eq!(class('ಿ'), Class::VowelSign);
        assert_eq!(class('्'), Class::Virama);
        assert_eq!(class('ం'), Class::Modifier);
        assert_eq!(class('అ'), Class::Vowel);
        assert_eq!(class('೭'), Class::Digit);
        assert_eq!(class('\u{0CD5}'), Class::VowelSign);
        assert_eq!(class('a'), Class::Other);
    }

    #[test]
    fn digits_and_aspirates() {
        assert_eq!(native_digit(Script::Telugu, '3'), '౩');
        assert_eq!(ascii_digit('೯'), Some('9'));
        assert_eq!(aspirated('ಪ'), Some('ಫ'));
        assert_eq!(unaspirated('ధ'), Some('ద'));
        assert_eq!(aspirated('ಮ'), None);
    }
}
