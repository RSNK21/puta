//! Converting runs of legacy text as they come out of a document reader.

use std::collections::HashMap;

use crate::{cp1252, decode, detect_encoding, Script};

/// Which Unicode font replaces each script's legacy fonts.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOptions {
    /// Replacement family per script. Missing scripts keep the original font.
    pub fonts: HashMap<Script, String>,
}

impl Default for RunOptions {
    fn default() -> Self {
        let fonts = [
            (Script::Kannada, "Noto Sans Kannada"),
            (Script::Devanagari, "Noto Sans Devanagari"),
            (Script::Telugu, "Noto Sans Telugu"),
            (Script::Latin, "Noto Serif"),
        ]
        .into_iter()
        .map(|(s, f)| (s, f.to_string()))
        .collect();
        RunOptions { fonts }
    }
}

/// A converted run.
#[derive(Clone, Debug, PartialEq)]
pub struct UnicodeRun {
    /// Unicode text.
    pub text: String,
    /// Font to set the text in: the suggested Unicode font for converted runs,
    /// the original font otherwise.
    pub font_name: String,
    /// The original legacy font name when the run was converted (store it in
    /// `CharFormat.legacy_font`), `None` for runs left as they were.
    pub legacy_font: Option<String>,
    /// Id of the encoding used, if any.
    pub encoding: Option<&'static str>,
    /// Script of the converted text, if converted.
    pub script: Option<Script>,
    /// Byte offsets (within this run) and values of bytes that could not be
    /// converted.
    pub unknown: Vec<(usize, u8)>,
}

/// Converts runs whose font is a known legacy layout and passes the others
/// through as Windows-1252 text in their original font. Each run is
/// `(font name, 8-bit text)`.
pub fn convert_runs(runs: &[(&str, &[u8])], options: &RunOptions) -> Vec<UnicodeRun> {
    runs.iter()
        .map(|&(font, bytes)| match detect_encoding(font) {
            Some(enc) => {
                let c = decode(enc, bytes);
                UnicodeRun {
                    text: c.text,
                    font_name: options
                        .fonts
                        .get(&enc.script)
                        .cloned()
                        .unwrap_or_else(|| font.to_string()),
                    legacy_font: Some(font.to_string()),
                    encoding: Some(enc.id),
                    script: Some(enc.script),
                    unknown: c.unknown,
                }
            }
            None => UnicodeRun {
                text: cp1252::decode(bytes),
                font_name: font.to_string(),
                legacy_font: None,
                encoding: None,
                script: None,
                unknown: Vec::new(),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_only_legacy_runs() {
        let nudi: Vec<u8> = "PÀ£ÀßqÀ".chars().filter_map(cp1252::to_byte).collect();
        let runs: [(&str, &[u8]); 2] = [("Nudi 01 e", &nudi), ("Times New Roman", b"Hello")];
        let mut opts = RunOptions::default();
        opts.fonts.insert(Script::Kannada, "BV Matanga".into());
        let out = convert_runs(&runs, &opts);
        assert_eq!(out[0].text, "ಕನ್ನಡ");
        assert_eq!(out[0].font_name, "BV Matanga");
        assert_eq!(out[0].legacy_font.as_deref(), Some("Nudi 01 e"));
        assert_eq!(out[1].text, "Hello");
        assert_eq!(out[1].legacy_font, None);
    }
}
