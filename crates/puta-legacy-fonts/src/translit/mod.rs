//! Transliteration between Indic scripts and romanisation schemes (stub).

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

/// Converts `text` from one scheme to another.
pub fn transliterate(from: Scheme, to: Scheme, text: &str) -> String {
    let _ = (from, to);
    text.to_string()
}
