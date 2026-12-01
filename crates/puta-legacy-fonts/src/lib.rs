//! Legacy 8-bit ("ASCII") Indic font text to Unicode and back.
//!
//! Before Unicode, Kannada, Devanagari and Telugu were typed in fonts that draw
//! Indic glyphs at Windows-1252 code points. Each font family has its own glyph
//! layout, an [`Encoding`]. [`decode`] turns legacy bytes into Unicode text,
//! [`encode`] turns Unicode back into the bytes a legacy font expects, and
//! [`detect_encoding`] picks the layout from a font name.
//!
//! The public API takes and returns plain strings and bytes; it does not depend on
//! the document model. [`convert_runs`] converts `(font name, bytes)` runs as they
//! come out of a PageMaker or InDesign reader and suggests a Unicode font for each.
//!
//! [`transliterate`] converts between Indic scripts and romanisation schemes, and
//! [`metrics::suggest_size`] scales the replacement font so line breaks survive.

pub mod cp1252;
mod devanagari;
#[allow(dead_code, unused_imports)]
mod kannada;
mod kn;
pub mod metrics;
mod nalanda;
mod praja;
mod registry;
mod runs;
mod table;
mod telugu;
pub mod translit;

pub use registry::{detect_encoding, encoding, encodings, font_def_encoding, normalize_font_name};
pub use runs::{convert_runs, RunOptions, UnicodeRun};
pub use translit::{transliterate, Scheme};

/// The writing system an encoding's glyphs belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Script {
    /// Kannada (U+0C80–U+0CFF).
    Kannada,
    /// Devanagari (U+0900–U+097F).
    Devanagari,
    /// Telugu (U+0C00–U+0C7F).
    Telugu,
    /// Latin, for romanised (IAST) fonts such as Nalanda.
    Latin,
}

/// How much of a layout's glyph repertoire the shipped table covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Completeness {
    /// Every glyph of the font is mapped, and Unicode text round-trips.
    Complete,
    /// Common glyphs are mapped; some codes are unknown. The encoding's tests list
    /// the codes that are not mapped yet.
    Partial,
}

/// The result of [`decode`] (`Conversion<String, u8>`) or [`encode`]
/// (`Conversion<Vec<u8>, char>`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Conversion<T = String, U = u8> {
    /// The converted text or bytes.
    pub text: T,
    /// What could not be converted, with its byte offset in the input: legacy bytes
    /// with no meaning in the layout when decoding, Unicode characters with no glyph
    /// when encoding. Unknown bytes are kept in the output as their Windows-1252
    /// character; unencodable characters are dropped from the output.
    pub unknown: Vec<(usize, U)>,
}

impl<T, U> Conversion<T, U> {
    /// True if everything was converted.
    pub fn is_clean(&self) -> bool {
        self.unknown.is_empty()
    }
}

/// One direction-pair converter for a layout.
pub(crate) trait Codec: Sync + Send {
    fn decode(&self, bytes: &[u8]) -> Conversion;
    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char>;
}

/// A legacy font glyph layout.
pub struct Encoding {
    /// Stable lowercase identifier, e.g. `nudi`, `chanakya`, `anu7`.
    pub id: &'static str,
    /// Human-readable name, e.g. `Nudi / Baraha`.
    pub display_name: &'static str,
    /// Script of the Unicode text this layout decodes to.
    pub script: Script,
    /// Font-name patterns, matched after [`normalize_font_name`]. A trailing `*`
    /// matches any suffix; the longest matching pattern over all encodings wins.
    pub font_names: &'static [&'static str],
    /// How much of the layout the table covers.
    pub completeness: Completeness,
    /// Where the mapping comes from (see `THIRD_PARTY.md`).
    pub source: &'static str,
    /// The glyph table (TSV, see `tables/README.md`).
    pub table: &'static str,
    pub(crate) codec: &'static dyn Codec,
}

impl std::fmt::Debug for Encoding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encoding")
            .field("id", &self.id)
            .field("script", &self.script)
            .field("completeness", &self.completeness)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Encoding {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Legacy bytes to Unicode, in NFC.
pub fn decode(encoding: &Encoding, bytes: &[u8]) -> Conversion {
    encoding.codec.decode(bytes)
}

/// Unicode to legacy glyph codes. Characters with no glyph are reported in
/// `unknown` and left out of the output.
pub fn encode(encoding: &Encoding, text: &str) -> Conversion<Vec<u8>, char> {
    encoding.codec.encode(text)
}
