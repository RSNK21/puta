//! Legacy Devanagari encodings: Chanakya, Chanakya Math, Walkman-Chanakya-901 and
//! Kruti Dev 010 / DevLys 010. One table-driven engine serves them all.

mod decode;
mod encode;
mod layout;

use std::sync::OnceLock;

use crate::{Codec, Completeness, Conversion, Encoding, Script};
use layout::Layout;

/// A layout loaded on first use from its table.
struct DevCodec {
    table: &'static str,
    /// Encode a consonant with one vowel sign as a single glyph when the font
    /// has one (Kruti Dev's रु, कृ).
    syllable_glyphs: bool,
    layout: OnceLock<Layout>,
}

impl DevCodec {
    const fn new(table: &'static str, syllable_glyphs: bool) -> DevCodec {
        DevCodec {
            table,
            syllable_glyphs,
            layout: OnceLock::new(),
        }
    }

    fn layout(&self) -> &Layout {
        self.layout.get_or_init(|| Layout::load(self.table))
    }
}

impl Codec for DevCodec {
    fn decode(&self, bytes: &[u8]) -> Conversion {
        decode::decode(self.layout(), bytes)
    }

    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        encode::encode(self.layout(), self.syllable_glyphs, text)
    }
}

const CHANAKYA_TABLE: &str = include_str!("../../tables/dv-chanakya.tsv");
const CHANAKYA_MATH_TABLE: &str = include_str!("../../tables/dv-chanakya-math.tsv");
const WALKMAN_TABLE: &str = include_str!("../../tables/dv-walkman-chanakya.tsv");
const KRUTIDEV_TABLE: &str = include_str!("../../tables/dv-krutidev.tsv");

static CHANAKYA: DevCodec = DevCodec::new(CHANAKYA_TABLE, false);
static CHANAKYA_MATH: DevCodec = DevCodec::new(CHANAKYA_MATH_TABLE, false);
static WALKMAN: DevCodec = DevCodec::new(WALKMAN_TABLE, false);
static KRUTIDEV: DevCodec = DevCodec::new(KRUTIDEV_TABLE, true);

const BV: &str = "BV Mudrana bv-legacy-converters.js (repository owner), tables matched glyph by glyph against the fonts";
const UTN: &str = "Unicode to Non Unicode (unicodetononunicode.com) hindi-mapping.json, CC BY 4.0";

pub(crate) fn encodings() -> Vec<Encoding> {
    vec![
        Encoding {
            id: "chanakya",
            display_name: "Chanakya",
            script: Script::Devanagari,
            font_names: &["chanakya*"],
            completeness: Completeness::Complete,
            source: BV,
            table: CHANAKYA_TABLE,
            codec: &CHANAKYA,
        },
        Encoding {
            id: "chanakya-math",
            display_name: "Chanakya Math",
            script: Script::Devanagari,
            font_names: &["chanakyamath*"],
            completeness: Completeness::Complete,
            source: BV,
            table: CHANAKYA_MATH_TABLE,
            codec: &CHANAKYA_MATH,
        },
        Encoding {
            id: "walkman-chanakya-901",
            display_name: "Walkman-Chanakya-901",
            script: Script::Devanagari,
            font_names: &["walkmanchanakya*"],
            completeness: Completeness::Partial,
            source: BV,
            table: WALKMAN_TABLE,
            codec: &WALKMAN,
        },
        Encoding {
            id: "krutidev",
            display_name: "Kruti Dev 010 / DevLys 010",
            script: Script::Devanagari,
            font_names: &["krutidev*", "devlys*"],
            completeness: Completeness::Partial,
            source: UTN,
            table: KRUTIDEV_TABLE,
            codec: &KRUTIDEV,
        },
    ]
}
