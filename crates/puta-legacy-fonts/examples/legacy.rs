//! Converts a few phrases with every shipped encoding and prints the results.
//!
//! `cargo run -p puta-legacy-fonts --example legacy`

use puta_legacy_fonts::{decode, encode, encodings, transliterate, Scheme, Script};

fn main() {
    for enc in encodings() {
        let phrases: &[&str] = match enc.script {
            Script::Kannada => &["ಕನ್ನಡ", "ಪ್ರಜಾವಾಣಿ"],
            Script::Devanagari => &["संस्कृतम्", "श्री"],
            Script::Telugu => &["తెలుగు", "కృష్ణ"],
            Script::Latin => &["saṃskṛtam", "Śrī Kṛṣṇa"],
        };
        for p in phrases {
            let bytes = encode(enc, p);
            let back = decode(enc, &bytes.text);
            let hex: Vec<String> = bytes.text.iter().map(|b| format!("{b:02X}")).collect();
            println!(
                "{:22} {:?} {:<12} -> [{}] -> {}{}",
                enc.id,
                enc.completeness,
                p,
                hex.join(" "),
                back.text,
                if back.text == *p { "" } else { "  (differs)" }
            );
        }
    }
    for (from, to, text) in [
        (Scheme::Devanagari, Scheme::Iast, "संस्कृतम्"),
        (Scheme::Devanagari, Scheme::Iso15919, "संस्कृतम्"),
        (Scheme::Devanagari, Scheme::Itrans, "संस्कृतम्"),
        (Scheme::Kannada, Scheme::Telugu, "ಕನ್ನಡ"),
        (Scheme::Telugu, Scheme::Rts, "తెలుగు"),
        (Scheme::Kannada, Scheme::Baraha, "ಪ್ರಜಾವಾಣಿ"),
        (Scheme::Iast, Scheme::Devanagari, "deva"),
        (Scheme::Iast, Scheme::Kannada, "deva"),
        (Scheme::Iso15919, Scheme::Kannada, "dēva"),
    ] {
        println!(
            "{from:?} -> {to:?}: {text} -> {}",
            transliterate(from, to, text)
        );
    }
}
