//! Kannada encodings: the kannadi-derived layouts (Nudi/Baraha, Nudi-B, Akruti,
//! Shree-Lipi, Kan-Eng) and Prajavani's Praja.

use crate::kannada::{self as k, Layout, Options};
use crate::{cp1252, Codec, Completeness, Conversion, Encoding, Script};

struct Kannadi(Layout);

impl Codec for Kannadi {
    fn decode(&self, bytes: &[u8]) -> Conversion {
        let text = cp1252::decode(bytes);
        let r = k::to_unicode(&text, self.0, &Options::default());
        // kannadi reports UTF-8 offsets into the decoded string; map them back to
        // byte indexes (one character per byte).
        let mut starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        starts.push(text.len());
        let unknown = r
            .unknown
            .iter()
            .filter_map(|u| {
                let idx = starts.binary_search(&u.offset).ok()?;
                Some((idx, cp1252::to_byte(u.glyph)?))
            })
            .collect();
        Conversion {
            text: r.text,
            unknown,
        }
    }

    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        let r = k::from_unicode(text, self.0);
        let mut unknown: Vec<(usize, char)> = r
            .unencodable
            .iter()
            .map(|u| (u.offset, u.character))
            .collect();
        // Characters kannadi kept unencoded and that are not in Windows-1252 are
        // dropped; the ones already reported keep kannadi's input offset.
        let mut out = Vec::with_capacity(r.text.len());
        for c in r.text.chars() {
            match cp1252::to_byte(c) {
                Some(b) => out.push(b),
                None => {
                    if !unknown.iter().any(|&(_, u)| u == c) {
                        let off = text.find(c).unwrap_or(0);
                        unknown.push((off, c));
                    }
                }
            }
        }
        unknown.sort_by_key(|&(o, _)| o);
        Conversion { text: out, unknown }
    }
}

static NUDI: Kannadi = Kannadi(Layout::Nudi);
static NUDI_B: Kannadi = Kannadi(Layout::NudiB);
static AKRUTI: Kannadi = Kannadi(Layout::Akruti);
static SHREE: Kannadi = Kannadi(Layout::ShreeLipi);
static KAN_ENG: Kannadi = Kannadi(Layout::KanEng);

const KANNADI: &str = "kannadi (openkannada/kannadi), MIT OR Apache-2.0";

pub(crate) fn encodings() -> Vec<Encoding> {
    let mut v = vec![
        Encoding {
            id: "nudi",
            display_name: "Nudi / Baraha",
            script: Script::Kannada,
            font_names: &[
                "nudi0*",
                "nudi1*",
                "nudiakshar*",
                "nudi",
                "brh*",
                "baraha*",
                "praja0*",
            ],
            completeness: Completeness::Complete,
            source: KANNADI,
            table: include_str!("../tables/kn-nudi.tsv"),
            codec: &NUDI,
        },
        Encoding {
            id: "nudi-b",
            display_name: "Nudi B-Akshara",
            script: Script::Kannada,
            font_names: &["nudibakshar*", "nudib*"],
            completeness: Completeness::Complete,
            source: KANNADI,
            table: include_str!("../tables/kn-nudi-b.tsv"),
            codec: &NUDI_B,
        },
        Encoding {
            id: "akruti-kannada",
            display_name: "Akruti Kannada",
            script: Script::Kannada,
            font_names: &["akrutiknd*", "akrutikannada*"],
            completeness: Completeness::Complete,
            source: KANNADI,
            table: include_str!("../tables/kn-akruti.tsv"),
            codec: &AKRUTI,
        },
        Encoding {
            id: "shree-kan",
            display_name: "Shree-Lipi Kannada (Shree-Kan)",
            script: Script::Kannada,
            font_names: &["shreekan*", "shreelipikannada*"],
            completeness: Completeness::Complete,
            source: KANNADI,
            table: include_str!("../tables/kn-shree-lipi.tsv"),
            codec: &SHREE,
        },
        Encoding {
            id: "kan-eng",
            display_name: "Kan-Eng",
            script: Script::Kannada,
            font_names: &["kaneng*"],
            completeness: Completeness::Complete,
            source: KANNADI,
            table: include_str!("../tables/kn-kan-eng.tsv"),
            codec: &KAN_ENG,
        },
    ];
    v.extend(crate::praja::encoding());
    v
}

/// Font-name rules a pattern cannot express: BV Mudrana treats `Praja01`…`Praja08`
/// (optionally spaced, no hyphen) as the Praja design in the Nudi layout, and
/// `Praja`, `Praja-…`, `Praja_Bold`, … as Prajavani's own layout.
pub(crate) fn special_font(name: &str) -> Option<&'static str> {
    let n = name.trim().to_ascii_lowercase();
    let rest = n.strip_prefix("praja")?;
    let digits = rest.trim_start().trim_start_matches('0');
    if digits.len() == 1 && matches!(digits.as_bytes()[0], b'1'..=b'8') {
        return Some("nudi");
    }
    if n.contains("unicode") {
        return None;
    }
    (rest.is_empty() || rest.starts_with([' ', '_', '-'])).then_some("praja")
}
