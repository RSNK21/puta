//! Windows-1252, the code page legacy Indic fonts are typed in.
//!
//! Bytes 0x81, 0x8D, 0x8F, 0x90 and 0x9D are undefined in Windows-1252; they map
//! to the C1 control with the same value so every byte round-trips.

const HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// The character a byte stands for.
pub fn to_char(b: u8) -> char {
    match b {
        0x80..=0x9F => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

/// The byte for a character, if it is in Windows-1252.
pub fn to_byte(c: char) -> Option<u8> {
    let u = u32::from(c);
    if u < 0x80 || (0xA0..=0xFF).contains(&u) {
        return u8::try_from(u).ok();
    }
    HIGH.iter()
        .position(|&h| h == c)
        .and_then(|i| u8::try_from(i + 0x80).ok())
}

/// Bytes to a string, one character per byte.
pub fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| to_char(b)).collect()
}

/// A string of Windows-1252 characters back to bytes. Characters outside the code
/// page are returned as errors with their byte offset.
pub fn encode(text: &str) -> (Vec<u8>, Vec<(usize, char)>) {
    let mut out = Vec::with_capacity(text.len());
    let mut bad = Vec::new();
    for (i, c) in text.char_indices() {
        match to_byte(c) {
            Some(b) => out.push(b),
            None => bad.push((i, c)),
        }
    }
    (out, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_round_trips() {
        for b in 0..=255u8 {
            assert_eq!(to_byte(to_char(b)), Some(b), "{b:#x}");
        }
    }
}
