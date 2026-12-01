//! Plain-text import with encoding detection.

use crate::builder::ParaBuilder;
use crate::model::{CharProps, ImportedText, SourceFormat};
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, WINDOWS_1252};

/// Decode text bytes: BOM, BOM-less UTF-16 heuristic, UTF-8, else Windows-1252.
/// Returns the text, a human-readable note, and the single-byte encoding if one was used.
pub(crate) fn decode(data: &[u8]) -> (String, String, Option<&'static Encoding>) {
    decode_with_fallback(data, WINDOWS_1252)
}

pub(crate) fn decode_with_fallback(
    data: &[u8],
    fallback: &'static Encoding,
) -> (String, String, Option<&'static Encoding>) {
    if data.starts_with(&[0xFF, 0xFE, 0, 0]) || data.starts_with(&[0, 0, 0xFE, 0xFF]) {
        let le = data[0] == 0xFF;
        let s = decode_utf32(&data[4..], le);
        let name = if le { "UTF-32LE" } else { "UTF-32BE" };
        return (s, format!("{name} (byte-order mark)"), None);
    }
    if let Some((enc, bom)) = Encoding::for_bom(data) {
        let (s, had_errors) = enc.decode_without_bom_handling(&data[bom..]);
        let mut note = format!("{} (byte-order mark)", enc.name());
        if had_errors {
            note.push_str("; invalid sequences replaced with U+FFFD");
        }
        return (s.into_owned(), note, None);
    }
    if let Some(enc) = guess_utf16(data) {
        let (s, _) = enc.decode_without_bom_handling(data);
        return (
            s.into_owned(),
            format!(
                "{} (no byte-order mark, detected from NUL pattern)",
                enc.name()
            ),
            None,
        );
    }
    if let Ok(s) = std::str::from_utf8(data) {
        let note = if s.is_ascii() { "ASCII" } else { "UTF-8" };
        return (s.to_string(), note.to_string(), None);
    }
    let (s, _) = fallback.decode_without_bom_handling(data);
    (
        s.into_owned(),
        format!("not valid UTF-8; decoded as {} (fallback)", fallback.name()),
        Some(fallback),
    )
}

fn decode_utf32(data: &[u8], le: bool) -> String {
    data.as_chunks::<4>()
        .0
        .iter()
        .map(|c| {
            let v = if le {
                u32::from_le_bytes([c[0], c[1], c[2], c[3]])
            } else {
                u32::from_be_bytes([c[0], c[1], c[2], c[3]])
            };
            char::from_u32(v).unwrap_or('\u{FFFD}')
        })
        .collect()
}

fn guess_utf16(data: &[u8]) -> Option<&'static Encoding> {
    let sample = &data[..data.len().min(4096) & !1];
    if sample.len() < 4 {
        return None;
    }
    let pairs = sample.len() / 2;
    let even_zero = sample.iter().step_by(2).filter(|&&b| b == 0).count();
    let odd_zero = sample
        .iter()
        .skip(1)
        .step_by(2)
        .filter(|&&b| b == 0)
        .count();
    if odd_zero * 10 >= pairs * 3 && even_zero * 20 < pairs {
        Some(UTF_16LE)
    } else if even_zero * 10 >= pairs * 3 && odd_zero * 20 < pairs {
        Some(UTF_16BE)
    } else {
        None
    }
}

/// Heuristic: NUL bytes or many control characters outside a UTF-16 pattern.
pub(crate) fn looks_binary(data: &[u8]) -> bool {
    if Encoding::for_bom(data).is_some() || guess_utf16(data).is_some() {
        return false;
    }
    let sample = &data[..data.len().min(4096)];
    let ctrl = sample
        .iter()
        .filter(|&&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C))
        .count();
    sample.contains(&0) || ctrl * 20 > sample.len().max(1)
}

/// Split text into paragraphs on CR, LF, CRLF and U+2029.
pub(crate) fn split_paragraphs(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(c, '\r' | '\n' | '\u{2029}') {
            out.push(&text[start..i]);
            start = i + c.len_utf8();
            if c == '\r' && it.peek().is_some_and(|&(_, n)| n == '\n') {
                it.next();
                start += 1;
            }
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

pub(crate) fn import(data: &[u8]) -> ImportedText {
    let (text, note, _) = decode(data);
    let mut out = ImportedText::new(SourceFormat::PlainText);
    out.encoding_note = Some(note);
    let props = CharProps::default();
    for line in split_paragraphs(text.trim_start_matches('\u{FEFF}')) {
        let mut b = ParaBuilder::new();
        b.push_raw(line, &props, None);
        out.paragraphs.push(b.take());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_mixed_newlines() {
        assert_eq!(split_paragraphs("a\r\nb\rc\nd\n"), vec!["a", "b", "c", "d"]);
        assert_eq!(split_paragraphs("a\n\nb"), vec!["a", "", "b"]);
    }

    #[test]
    fn utf16_without_bom() {
        let le: Vec<u8> = "hello world"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let (s, note, _) = decode(&le);
        assert_eq!(s, "hello world");
        assert!(note.contains("UTF-16LE"), "{note}");
        let be: Vec<u8> = "hello world"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        assert_eq!(decode(&be).0, "hello world");
    }

    #[test]
    fn cp1252_fallback() {
        let (s, note, enc) = decode(b"caf\xE9 \x93q\x94");
        assert_eq!(s, "café \u{201C}q\u{201D}");
        assert!(note.contains("fallback"));
        assert_eq!(enc, Some(WINDOWS_1252));
    }
}
