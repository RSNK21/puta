//! puta-legacy-fonts: text typed in legacy 8-bit ("ASCII") Indic fonts to Unicode
//! and back.
//!
//! - [`decode`] / [`decode_bytes`]: legacy glyph codes to Unicode.
//! - [`encode`]: Unicode to legacy glyph codes.
//! - [`detect_encoding`]: the layout of a font, from its name.
//! - [`transliterate`]: IAST, ISO 15919, ITRANS, Baraha and RTS to and from
//!   Devanagari, Kannada and Telugu.
//! - [`metrics::suggest_size`] and [`convert_document_text`] for "smart open".
//!
//! Encodings and the completeness of their tables are listed in [`ENCODINGS`]; see
//! `THIRD_PARTY.md` for where each table comes from.

mod cp1252;
mod decode;
mod document;
mod encode;
mod encodings;
pub mod metrics;
mod nalanda;
mod praja;
mod script;
pub mod table;
mod translit;

pub use cp1252::{decode_windows_1252, windows_1252_byte, windows_1252_char};
pub use decode::{Conversion, DecodeOptions};
pub use document::{convert_document_text, FontDefaults, LegacyRun, UnicodeRun};
pub use encodings::{detect_encoding, encoding, normalize_font_name, Encoding, TableSource, ENCODINGS};
pub use script::Script;
pub use table::Completeness;
pub use translit::{transliterate, Scheme};

/// Errors from this crate.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The encoding is recognised but no table ships for it.
    #[error("no conversion table ships for {0}")]
    Unavailable(&'static str),
    /// A glyph table could not be read.
    #[error("{file}:{line}: {why}")]
    Table { file: String, line: usize, why: String },
}

/// Converts legacy text to Unicode. `text` is the text as stored, read as
/// Windows-1252 (or Latin-1, or symbol-font U+F0xx); characters that are not glyph
/// codes, such as Unicode text already in the run, pass through. `unknown` offsets
/// are byte offsets into `text`.
///
/// ```
/// use puta_legacy_fonts::{decode, encoding};
/// let nudi = encoding("nudi").unwrap();
/// assert_eq!(decode(nudi, "PÀ£ÀßqÀ").unwrap().text, "ಕನ್ನಡ");
/// ```
pub fn decode(encoding: &Encoding, text: &str) -> Result<Conversion, Error> {
    let options = DecodeOptions {
        zero_as_anusvara: encoding.zero_as_anusvara,
        ..DecodeOptions::default()
    };
    decode_with(encoding, text, &options)
}

/// [`decode`] with explicit options.
pub fn decode_with(encoding: &Encoding, text: &str, options: &DecodeOptions) -> Result<Conversion, Error> {
    match &encoding.table {
        TableSource::Unavailable => Err(Error::Unavailable(encoding.id)),
        TableSource::Praja => Ok(praja::decode_str(text)),
        TableSource::Nalanda => {
            let c = encoding.compiled().ok_or(Error::Unavailable(encoding.id))?;
            Ok(nalanda::decode_str(&c.table, text))
        }
        TableSource::Glyphs { .. } => {
            let c = encoding.compiled().ok_or(Error::Unavailable(encoding.id))?;
            Ok(decode::decode_str(&c.table, encoding.script, text, options))
        }
    }
}

/// [`decode`] for raw bytes; `unknown` offsets are indexes into `bytes`.
pub fn decode_bytes(encoding: &Encoding, bytes: &[u8]) -> Result<Conversion, Error> {
    let text = decode_windows_1252(bytes);
    let mut c = decode(encoding, &text)?;
    // Map byte offsets in the decoded string back to indexes into `bytes`.
    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    for u in &mut c.unknown {
        u.0 = starts.binary_search(&u.0).unwrap_or(u.0);
    }
    Ok(c)
}

/// Converts Unicode text to the glyph codes of `encoding`. Characters with no glyph
/// are left out and listed in `unencodable`; ASCII text passes through where the
/// layout does not use its codes.
///
/// ```
/// use puta_legacy_fonts::{encode, encoding, decode_windows_1252};
/// let nudi = encoding("nudi").unwrap();
/// let bytes = encode(nudi, "ಕನ್ನಡ").unwrap().text;
/// assert_eq!(decode_windows_1252(&bytes), "PÀ£ÀßqÀ");
/// ```
pub fn encode(encoding: &Encoding, text: &str) -> Result<Conversion<Vec<u8>>, Error> {
    match &encoding.table {
        TableSource::Unavailable => Err(Error::Unavailable(encoding.id)),
        TableSource::Praja => Ok(praja::encode_str(text)),
        TableSource::Nalanda => {
            let c = encoding.compiled().ok_or(Error::Unavailable(encoding.id))?;
            Ok(nalanda::encode_str(&c.table, text))
        }
        TableSource::Glyphs { .. } => {
            let c = encoding.compiled().ok_or(Error::Unavailable(encoding.id))?;
            Ok(encode::encode_str(&c.glyphs, &c.table, encoding.script, text))
        }
    }
}
