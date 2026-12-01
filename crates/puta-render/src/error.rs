//! Errors for rasterising and PDF export.

use thiserror::Error;

/// Failure while rendering a display list.
#[derive(Debug, Error)]
pub enum RenderError {
    /// The requested pixmap has no pixels or is too large.
    #[error("invalid pixmap size {0}x{1}")]
    PixmapSize(u32, u32),
    /// An image could not be decoded.
    #[error("image decode failed: {0}")]
    Image(String),
    /// A font could not be parsed or subset.
    #[error("font error: {0}")]
    Font(String),
    /// The PDF options or input are unusable.
    #[error("pdf error: {0}")]
    Pdf(String),
}
