//! Telugu legacy encodings: Anu Script 7 and Anu Script 6.
//!
//! Both are table driven (`tables/te-anu7.tsv`, `tables/te-anu6.tsv`, built from the
//! CC BY 4.0 Anu mapping of unicodetononunicode.com) and share one engine.

mod engine;

use crate::{Codec, Completeness, Conversion, Encoding, Script};
use engine::Engine;

struct Anu(Engine);

impl Codec for Anu {
    fn decode(&self, bytes: &[u8]) -> Conversion {
        self.0.decode(bytes)
    }

    fn encode(&self, text: &str) -> Conversion<Vec<u8>, char> {
        self.0.encode(text)
    }
}

const ANU7_TABLE: &str = include_str!("../../tables/te-anu7.tsv");
const ANU6_TABLE: &str = include_str!("../../tables/te-anu6.tsv");

static ANU7: Anu = Anu(Engine::new(ANU7_TABLE));
static ANU6: Anu = Anu(Engine::new(ANU6_TABLE));

const ANU_SOURCE: &str = "unicodetononunicode.com Anu mapping table (CC BY 4.0)";

/// Anu face names. The same face name ships in both layouts, so a bare name defaults
/// to Anu 7 and only a name carrying `6` selects Anu 6. Script faces that draw the
/// ra-vattu on the right (Bapu, Ramana, ...) use a different order and are not listed.
const ANU7_NAMES: &[&str] = &[
    "anu*",
    "anuscript*",
    "hemalatha",
    "priyanka",
    "priyaanka",
    "padmini",
    "tikkana",
    "abhilasha",
    "ajantha",
    "akshara",
    "anjali",
    "apoorva",
];

const ANU6_NAMES: &[&str] = &["anu6*", "anuscript6*", "anuscript60*"];

pub(crate) fn encodings() -> Vec<Encoding> {
    vec![
        Encoding {
            id: "anu7",
            display_name: "Anu Script 7",
            script: Script::Telugu,
            font_names: ANU7_NAMES,
            completeness: Completeness::Partial,
            source: ANU_SOURCE,
            table: ANU7_TABLE,
            codec: &ANU7,
        },
        Encoding {
            id: "anu6",
            display_name: "Anu Script 6",
            script: Script::Telugu,
            font_names: ANU6_NAMES,
            completeness: Completeness::Partial,
            source: ANU_SOURCE,
            table: ANU6_TABLE,
            codec: &ANU6,
        },
    ]
}
