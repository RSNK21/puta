//! Text measurement for matching legacy-font text sizes ("smart open").

use crate::fonts::{FaceId, FontSystem};
use crate::shape::shape_simple;
use crate::TextError;

/// Advance width in points of `text` set in `face` at `size`, shaped with
/// OpenType defaults (kerning, ligatures, Indic conjuncts) and no fallback.
pub fn measure_text(
    fonts: &FontSystem,
    face: FaceId,
    size: f64,
    text: &str,
) -> Result<f64, TextError> {
    let font = crate::fonts::ResolvedFont {
        face,
        synthetic_bold: false,
        synthetic_italic: false,
    };
    Ok(shape_simple(fonts, font, size, text, 0)?
        .iter()
        .map(|r| r.width())
        .sum())
}

/// Size at which `text` in `face` is `target_width` points wide (width is
/// linear in size). `None` when the text has no advance.
pub fn size_for_width(
    fonts: &FontSystem,
    face: FaceId,
    text: &str,
    target_width: f64,
) -> Result<Option<f64>, TextError> {
    let w = measure_text(fonts, face, 100.0, text)?;
    Ok((w > 0.0).then(|| 100.0 * target_width / w))
}
