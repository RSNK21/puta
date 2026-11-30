//! Windows-1252, the code page PageMaker, Word and web pages store legacy-font text in.

const HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{8D}', '\u{017D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{9D}', '\u{017E}', '\u{0178}',
];

/// The character Windows-1252 shows for `byte`; the 5 undefined bytes map to the C1
/// control with the same number.
pub fn windows_1252_char(byte: u8) -> char {
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Bytes to the characters Windows-1252 shows for them.
pub fn decode_windows_1252(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| windows_1252_char(b)).collect()
}

/// The legacy glyph code of a character from text that was read as Windows-1252 or
/// Latin-1, or that a Word symbol font stored in the private use area (U+F000 to
/// U+F0FF). None for any other character.
pub fn windows_1252_byte(c: char) -> Option<u8> {
    let u = c as u32;
    if let Ok(b) = u8::try_from(u) {
        return Some(b);
    }
    if (0xF000..=0xF0FF).contains(&u) {
        return u8::try_from(u - 0xF000).ok();
    }
    if c == '\u{2219}' {
        // PageMaker writes the bullet operator for 0xB7 in some fonts.
        return Some(0xB7);
    }
    HIGH.iter()
        .position(|&h| h == c)
        .and_then(|i| u8::try_from(0x80 + i).ok())
}

/// Text as glyph codes; characters with no code stay as they are.
pub(crate) fn units(text: &str) -> Vec<(usize, Unit)> {
    text.char_indices()
        .map(|(i, c)| {
            let unit = match windows_1252_byte(c) {
                Some(b) => Unit::Byte(b),
                None => Unit::Char(c),
            };
            (i, unit)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Byte(u8),
    Char(char),
}

impl Unit {
    pub(crate) fn byte(self) -> Option<u8> {
        match self {
            Unit::Byte(b) => Some(b),
            Unit::Char(_) => None,
        }
    }

    pub(crate) fn char(self) -> char {
        match self {
            Unit::Byte(b) => windows_1252_char(b),
            Unit::Char(c) => c,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_byte() {
        for b in 0..=255u8 {
            assert_eq!(windows_1252_byte(windows_1252_char(b)), Some(b));
        }
        assert_eq!(windows_1252_byte('\u{F0C0}'), Some(0xC0));
        assert_eq!(windows_1252_byte('ಕ'), None);
    }
}
