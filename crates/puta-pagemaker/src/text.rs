//! Story text decoding.
//!
//! Story bytes are decoded one byte → one `char`, so character/paragraph run
//! offsets (which count bytes) index the decoded text directly. Raw bytes are
//! kept alongside for legacy 8-bit fonts (Praja, Nudi, Anu…), whose glyphs
//! reuse ASCII/Latin-1 code points and must be converted per font later.

use crate::model::TextEncoding;
use std::sync::OnceLock;

/// Meaning of a PageMaker control byte inside story text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    Tab,
    ParagraphEnd,
    /// Automatic page-number marker (prints the current page number).
    PageNumber,
    DiscretionaryHyphen,
    EmSpace,
    EnSpace,
    ThinSpace,
    EnDash,
    EmDash,
    /// Unassigned control byte; PageMaker viewers render it as a space.
    Unknown(u8),
}

/// `(byte, meaning, char emitted in decoded text)`.
///
/// Sources: tab/CR from libpagemaker; the rest from the Old File Viewer
/// format notes (PM4+; 0x17 also PM3). Line break, non-breaking space and
/// non-breaking hyphen bytes are not documented anywhere public; 0xA0 decodes
/// to U+00A0 through the code page anyway.
pub const CONTROL_MAP: &[(u8, Special, char)] = &[
    (0x05, Special::EnDash, '\u{2013}'),
    (0x06, Special::EmDash, '\u{2014}'),
    (0x09, Special::Tab, '\t'),
    (0x0D, Special::ParagraphEnd, '\n'),
    (0x15, Special::DiscretionaryHyphen, '\u{AD}'),
    (0x16, Special::DiscretionaryHyphen, '\u{AD}'),
    (0x17, Special::DiscretionaryHyphen, '\u{AD}'),
    // U+E000 (private use) stands in for the page number so callers can
    // substitute it; the Special enum is the authoritative meaning.
    (0x18, Special::PageNumber, '\u{E000}'),
    (0x19, Special::EmSpace, '\u{2003}'),
    (0x1A, Special::EnSpace, '\u{2002}'),
    (0x1B, Special::ThinSpace, '\u{2009}'),
];

/// Placeholder emitted for [`Special::PageNumber`].
pub const PAGE_NUMBER_CHAR: char = '\u{E000}';

/// Classifies a byte below 0x20; `None` for ordinary characters.
pub fn special(b: u8) -> Option<Special> {
    if b >= 0x20 {
        return None;
    }
    Some(
        CONTROL_MAP
            .iter()
            .find(|(c, _, _)| *c == b)
            .map_or(Special::Unknown(b), |(_, s, _)| *s),
    )
}

fn table(enc: TextEncoding) -> &'static [char; 256] {
    static CP1252: OnceLock<[char; 256]> = OnceLock::new();
    static MACROMAN: OnceLock<[char; 256]> = OnceLock::new();
    let (cell, codec) = match enc {
        TextEncoding::Windows1252 => (&CP1252, encoding_rs::WINDOWS_1252),
        TextEncoding::MacRoman => (&MACROMAN, encoding_rs::MACINTOSH),
    };
    cell.get_or_init(|| {
        let mut t = ['\u{FFFD}'; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let byte = [i as u8];
            let (s, _) = codec.decode_without_bom_handling(&byte);
            if let Some(c) = s.chars().next() {
                *slot = c;
            }
        }
        for &(b, _, c) in CONTROL_MAP {
            t[b as usize] = c;
        }
        // Undocumented control bytes read as spaces, matching PageMaker viewers.
        for (i, slot) in t.iter_mut().enumerate().take(0x20) {
            if !CONTROL_MAP.iter().any(|(b, _, _)| *b as usize == i) {
                *slot = ' ';
            }
        }
        t
    })
}

/// Decodes story bytes, one `char` per byte.
pub fn decode(raw: &[u8], enc: TextEncoding) -> String {
    let t = table(enc);
    raw.iter().map(|&b| t[b as usize]).collect()
}

/// Decodes a NUL-terminated name (font, colour, style…) without the control map.
pub fn decode_name(raw: &[u8], enc: TextEncoding) -> String {
    let codec = match enc {
        TextEncoding::Windows1252 => encoding_rs::WINDOWS_1252,
        TextEncoding::MacRoman => encoding_rs::MACINTOSH,
    };
    codec
        .decode_without_bom_handling(raw)
        .0
        .trim_end()
        .to_string()
}

/// Characters `start..start+len` of a decoded story (char-indexed).
pub fn char_slice(text: &str, start: usize, len: usize) -> String {
    text.chars().skip(start).take(len).collect()
}
