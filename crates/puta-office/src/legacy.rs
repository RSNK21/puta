//! Detection of legacy 8-bit Indic fonts and recovery of their original byte codes.

use encoding_rs::Encoding;

/// Fonts known to be Unicode despite matching a legacy family prefix.
const UNICODE_EXCEPTIONS: &[&str] = &["pothana2000", "vemana2000", "anuphan", "nudiunicode"];

const LEGACY_PREFIXES: &[&str] = &[
    // Kannada
    "nudi",
    "brh",
    "baraha",
    "praja",
    "kaneng",
    "shreekan",
    "srikan",
    "akruti",
    // Telugu
    "anu",
    "hemalatha",
    "tikkana",
    "pothana",
    "priyanka",
    "padmini",
    "eenadu",
    "vaartha",
    "shreetel",
    "tlw",
    "telugulipi",
    // Devanagari
    "chanakya",
    "walkmanchanakya",
    "kruti",
    "kdev",
    "devlys",
    "dvtt",
    "dvwtt",
    "shivaji",
    "shusha",
    // Transliteration
    "nalanda",
];

fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// True when `name` looks like a legacy (glyph-coded, non-Unicode) Indic font such as
/// Nudi, Praja, Baraha, Chanakya, Kruti Dev, Anu, Shree-Tel or Nalanda.
pub fn is_legacy_font(name: &str) -> bool {
    let n = normalize(name);
    if n.is_empty() || UNICODE_EXCEPTIONS.iter().any(|e| n.starts_with(e)) {
        return false;
    }
    n == "rts" || LEGACY_PREFIXES.iter().any(|p| n.starts_with(p))
}

/// Windows-1252 0x80..=0x9F (undefined slots map to the C1 control of the same value).
const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

/// Map a character from a legacy-font run back to its 8-bit code: ASCII and Latin-1 map
/// directly, Windows-1252 punctuation to 0x80..0x9F and symbol-font PUA (U+F0xx) to its low byte.
pub fn legacy_byte_for_char(c: char) -> Option<u8> {
    let u = c as u32;
    match u {
        0..=0x7F | 0xA0..=0xFF => Some(u as u8),
        0xF000..=0xF0FF => Some((u & 0xFF) as u8),
        _ => CP1252_HIGH
            .iter()
            .position(|&v| v as u32 == u)
            .map(|i| 0x80 + i as u8),
    }
}

/// Re-encode one character with a single-byte source encoding, falling back to the
/// Windows-1252 mapping.
pub(crate) fn legacy_byte_with(c: char, enc: Option<&'static Encoding>) -> Option<u8> {
    if let Some(enc) = enc {
        if enc != encoding_rs::WINDOWS_1252 && enc.is_single_byte() {
            let mut buf = [0u8; 4];
            let (bytes, _, errors) = enc.encode(c.encode_utf8(&mut buf));
            if !errors && bytes.len() == 1 {
                return Some(bytes[0]);
            }
            return None;
        }
    }
    legacy_byte_for_char(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_legacy_names() {
        for n in [
            "Nudi Akshar-01",
            "NudiUni01k",
            "Praja",
            "BRH Kannada",
            "Baraha Kan",
            "Chanakya",
            "Kruti Dev 010",
            "Nalanda Gar",
            "Anu Script",
            "Hemalatha",
            "Shree-Tel-0900",
            "Eenadu",
            "Vaartha",
            "DV-TTSurekh",
        ] {
            assert!(is_legacy_font(n), "{n}");
        }
        for n in [
            "Times New Roman",
            "Mangal",
            "Tunga",
            "Pothana2000",
            "Noto Sans Kannada",
            "Nirmala UI",
            "Arial",
        ] {
            assert!(!is_legacy_font(n), "{n}");
        }
    }

    #[test]
    fn byte_mapping() {
        assert_eq!(legacy_byte_for_char('A'), Some(0x41));
        assert_eq!(legacy_byte_for_char('À'), Some(0xC0));
        assert_eq!(legacy_byte_for_char('€'), Some(0x80));
        assert_eq!(legacy_byte_for_char('\u{2019}'), Some(0x92));
        assert_eq!(legacy_byte_for_char('\u{F0E5}'), Some(0xE5));
        assert_eq!(legacy_byte_for_char('ಕ'), None);
        assert_eq!(
            legacy_byte_with('é', Some(encoding_rs::MACINTOSH)),
            Some(0x8E)
        );
    }
}
