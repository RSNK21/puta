//! Font-size suggestions for "smart open": when a legacy run is replaced by a
//! Unicode font, scale the new font so the text keeps roughly the same width and
//! line breaks survive.

use crate::Script;

/// Smallest and largest scale [`suggest_size`] applies to the old size.
pub const SCALE_RANGE: (f64, f64) = (0.8, 1.2);

/// Suggested point size for the Unicode replacement font.
///
/// `legacy_text_width` and `unicode_text_width` are the widths of the same text
/// set at `old_size` in the legacy font and in the Unicode font (any unit, as long
/// as both use the same one). The scale is clamped to [`SCALE_RANGE`] and the
/// result rounded to the nearest 0.5 pt. Non-positive or non-finite inputs return
/// `old_size` unchanged.
pub fn suggest_size(old_size: f64, legacy_text_width: f64, unicode_text_width: f64) -> f64 {
    let valid = |x: f64| x.is_finite() && x > 0.0;
    if !valid(old_size) || !valid(legacy_text_width) || !valid(unicode_text_width) {
        return old_size;
    }
    let scale = (legacy_text_width / unicode_text_width).clamp(SCALE_RANGE.0, SCALE_RANGE.1);
    ((old_size * scale) * 2.0).round() / 2.0
}

/// Average advance width, in em, of running text in a legacy encoding's fonts,
/// measured per Unicode character of the decoded text.
///
/// These are estimates for when the legacy font file is not available: they
/// average the common fonts of each family on ordinary prose. Returns `None` for
/// unknown encodings.
pub fn average_advance(encoding_id: &str) -> Option<f64> {
    let v = match encoding_id {
        "nudi" | "nudi-b" | "kan-eng" | "praja" => 0.36,
        "akruti-kannada" | "shree-kan" => 0.37,
        "chanakya" | "chanakya-math" | "walkman-chanakya-901" => 0.33,
        "krutidev" => 0.34,
        "anu7" | "anu6" => 0.38,
        "nalanda" => 0.47,
        _ => return None,
    };
    Some(v)
}

/// Average advance width, in em per character, of the default Noto Unicode fonts
/// for a script on running text (estimates, see [`average_advance`]).
pub fn unicode_average_advance(script: Script) -> f64 {
    match script {
        Script::Kannada => 0.40,
        Script::Devanagari => 0.37,
        Script::Telugu => 0.42,
        Script::Latin => 0.50,
    }
}

/// [`suggest_size`] using the estimated advances when neither font can be
/// measured.
pub fn estimate_size(encoding_id: &str, script: Script, old_size: f64) -> f64 {
    match average_advance(encoding_id) {
        Some(legacy) => suggest_size(old_size, legacy, unicode_average_advance(script)),
        None => old_size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_rounds() {
        assert_eq!(suggest_size(12.0, 100.0, 100.0), 12.0);
        assert_eq!(suggest_size(12.0, 100.0, 50.0), 14.5); // 1.2 clamp: 14.4 -> 14.5
        assert_eq!(suggest_size(12.0, 50.0, 100.0), 9.5); // 0.8 clamp: 9.6 -> 9.5
        assert_eq!(suggest_size(11.0, 95.0, 100.0), 10.5); // 10.45 -> 10.5
        assert_eq!(suggest_size(12.0, 0.0, 100.0), 12.0);
        assert_eq!(suggest_size(12.0, 100.0, f64::NAN), 12.0);
    }

    #[test]
    fn estimates() {
        let s = estimate_size("nudi", Script::Kannada, 12.0);
        assert!((9.5..=14.5).contains(&s));
        assert_eq!(estimate_size("unknown", Script::Kannada, 12.0), 12.0);
    }
}
