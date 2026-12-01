//! Errors.

/// Text engine error.
#[derive(Debug, thiserror::Error)]
pub enum TextError {
    /// A face id that the font database does not know.
    #[error("unknown font face")]
    UnknownFace,
    /// Font data that `ttf-parser` cannot parse.
    #[error("cannot parse font face {0}")]
    BadFace(String),
    /// No font at all is available for text.
    #[error("no font available for {0:?}")]
    NoFont(String),
    /// I/O error while loading fonts.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
