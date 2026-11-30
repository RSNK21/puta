//! The legacy encodings this crate knows, and font-name detection.

use std::sync::OnceLock;

use crate::encode::Glyphs;
use crate::script::Script;
use crate::table::{Completeness, Table};

/// How an encoding is converted.
#[derive(Debug)]
pub enum TableSource {
    /// A glyph table in the generic format (`tables/<file>`).
    Glyphs { file: &'static str, source: &'static str },
    /// Praja's own assembler and tables (`tables/praja.tsv`).
    Praja,
    /// Nalanda's dead-key accent converter (`tables/nalanda.tsv`).
    Nalanda,
    /// No permissively licensed table exists; the font is only recognised.
    Unavailable,
}

/// A legacy 8-bit font layout.
#[derive(Debug)]
pub struct Encoding {
    /// Stable identifier, such as `nudi` or `kruti-dev-010`.
    pub id: &'static str,
    pub display_name: &'static str,
    pub script: Script,
    /// Font family names set in this layout, as found in documents (matched after
    /// normalisation by [`detect_encoding`]).
    pub font_names: &'static [&'static str],
    pub table: TableSource,
    /// Where the table comes from and under which licence.
    pub source: &'static str,
    /// Decoding reads a zero between letters as an anusvara (Kannada habit).
    pub(crate) zero_as_anusvara: bool,
}

macro_rules! glyphs {
    ($file:literal) => {
        TableSource::Glyphs { file: $file, source: include_str!(concat!("../tables/", $file)) }
    };
}

const KANNADI: &str = "openkannada/kannadi (MIT OR Apache-2.0)";
const BV: &str = "BV Mudrana bv-legacy-converters.js (repository owner)";
const NO_TABLE: &str = "none: only GPL tables (Padma) exist; not shipped";

/// Every encoding, in priority order.
pub static ENCODINGS: &[Encoding] = &[
    // Kannada
    Encoding {
        id: "nudi",
        display_name: "Nudi / Baraha (ANSI)",
        script: Script::Kannada,
        font_names: &["Nudi 01 e", "Nudi 01 k", "Nudi Akshara", "BRH Kannada", "Baraha Kannada"],
        table: glyphs!("nudi.tsv"),
        source: KANNADI,
        zero_as_anusvara: true,
    },
    Encoding {
        id: "nudi-b",
        display_name: "Nudi B-Akshara",
        script: Script::Kannada,
        font_names: &["NudiB-Akshar", "Nudi B-Akshara"],
        table: glyphs!("nudi-b.tsv"),
        source: KANNADI,
        zero_as_anusvara: true,
    },
    Encoding {
        id: "praja",
        display_name: "Praja (Prajavani)",
        script: Script::Kannada,
        font_names: &["Praja", "Praja01", "Praja02", "Praja03", "Praja04", "Praja05", "Praja06", "Praja07", "Praja08", "Praja Medium", "Praja Demi", "Praja Light"],
        table: TableSource::Praja,
        source: BV,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "shree-lipi-kannada",
        display_name: "Shree-Lipi Kannada (ShreeKan 0850)",
        script: Script::Kannada,
        font_names: &["Shree-Kan-0850", "SHREE-KAN-0850"],
        table: glyphs!("shree-lipi-kannada.tsv"),
        source: KANNADI,
        zero_as_anusvara: true,
    },
    Encoding {
        id: "akruti-kannada",
        display_name: "Akruti Kannada (AkrutiKndPadma)",
        script: Script::Kannada,
        font_names: &["AkrutiKndPadma", "AkrutiKndPadmaDemi"],
        table: glyphs!("akruti-kannada.tsv"),
        source: KANNADI,
        zero_as_anusvara: true,
    },
    Encoding {
        id: "kan-eng",
        display_name: "Kan-Eng",
        script: Script::Kannada,
        font_names: &["Kan-EngPraja", "Kan-EngDeepa", "Kan-EngKarn", "Kan-EngVani"],
        table: glyphs!("kan-eng.tsv"),
        source: KANNADI,
        zero_as_anusvara: true,
    },
    // Devanagari
    Encoding {
        id: "chanakya",
        display_name: "Chanakya",
        script: Script::Devanagari,
        font_names: &["Chanakya", "Hindi Chanakya"],
        table: glyphs!("chanakya.tsv"),
        source: BV,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "chanakya-math",
        display_name: "Chanakya Math",
        script: Script::Devanagari,
        font_names: &["Chanakyamath", "Chanakya Math"],
        table: glyphs!("chanakya-math.tsv"),
        source: BV,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "walkman-chanakya-901",
        display_name: "Walkman-Chanakya-901",
        script: Script::Devanagari,
        font_names: &["Walkman-Chanakya-901", "Walkman-Chanakya-902", "Walkman-Chanakya-905"],
        table: glyphs!("walkman-chanakya-901.tsv"),
        source: BV,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "kruti-dev-010",
        display_name: "Kruti Dev 010",
        script: Script::Devanagari,
        font_names: &["Kruti Dev 010", "Kruti Dev 011", "Kruti Dev 016", "KrutiDev010"],
        table: glyphs!("kruti-dev-010.tsv"),
        source: "indic_transliteration krutidev2unicode.py (MIT)",
        zero_as_anusvara: false,
    },
    Encoding {
        id: "shusha",
        display_name: "Shusha",
        script: Script::Devanagari,
        font_names: &["Shusha", "Shusha02"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "shivaji",
        display_name: "Shivaji",
        script: Script::Devanagari,
        font_names: &["Shivaji01", "Shivaji02", "Shivaji05"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "dv-ttyogesh",
        display_name: "DV-TTYogesh",
        script: Script::Devanagari,
        font_names: &["DV-TTYogesh", "DV-TTSurekh"],
        table: TableSource::Unavailable,
        source: "none: no open table found (ISFOC)",
        zero_as_anusvara: false,
    },
    Encoding {
        id: "aps",
        display_name: "APS (Apex) Devanagari",
        script: Script::Devanagari,
        font_names: &["APS-DV-Priyanka", "APS-C-DV-Prakash"],
        table: TableSource::Unavailable,
        source: "none: no open table found",
        zero_as_anusvara: false,
    },
    // Telugu
    Encoding {
        id: "anu7",
        display_name: "Anu 7 (Hemalatha, Priyanka, Padmini, Tikkana, Pothana)",
        script: Script::Telugu,
        font_names: &["Hemalatha", "Priyanka", "Padmini", "Tikkana", "Pothana", "Anu7"],
        table: glyphs!("anu7.tsv"),
        source: "unicodetononunicode.com Anu mapping table (CC BY 4.0)",
        zero_as_anusvara: false,
    },
    Encoding {
        id: "anu6",
        display_name: "Anu 6",
        script: Script::Telugu,
        font_names: &["Anu6", "Hemalatha 6", "Priyanka 6"],
        table: glyphs!("anu6.tsv"),
        source: "unicodetononunicode.com Anu mapping table (CC BY 4.0)",
        zero_as_anusvara: false,
    },
    Encoding {
        id: "shree-tel-0900",
        display_name: "Shree-Tel 0900",
        script: Script::Telugu,
        font_names: &["SHREE-TEL-0900"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "shree-tel-0902",
        display_name: "Shree-Tel 0902",
        script: Script::Telugu,
        font_names: &["SHREE-TEL-0902"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "eenadu",
        display_name: "Eenadu",
        script: Script::Telugu,
        font_names: &["Eenadu", "EenaduWeb"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "vaartha",
        display_name: "Vaartha",
        script: Script::Telugu,
        font_names: &["Vaartha", "VaarthaText"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "telugu-lipi",
        display_name: "TeluguLipi (TLW-TT)",
        script: Script::Telugu,
        font_names: &["TeluguLipi", "TLW-TTHemalatha"],
        table: TableSource::Unavailable,
        source: NO_TABLE,
        zero_as_anusvara: false,
    },
    Encoding {
        id: "suguna",
        display_name: "Suguna",
        script: Script::Telugu,
        font_names: &["Suguna"],
        table: TableSource::Unavailable,
        source: "none: no open table found",
        zero_as_anusvara: false,
    },
    Encoding {
        id: "godavari",
        display_name: "Godavari",
        script: Script::Telugu,
        font_names: &["Godavari"],
        table: TableSource::Unavailable,
        source: "none: no open table found",
        zero_as_anusvara: false,
    },
    // IAST
    Encoding {
        id: "nalanda",
        display_name: "Nalanda / Nalandagar (IAST)",
        script: Script::Latin,
        font_names: &["Nalanda", "Nalandagar", "NalandaTim", "NalandaPala"],
        table: TableSource::Nalanda,
        source: BV,
        zero_as_anusvara: false,
    },
];

pub(crate) struct Compiled {
    pub table: Table,
    pub glyphs: Glyphs,
}

impl Encoding {
    /// How much of the font the shipped table covers.
    pub fn completeness(&self) -> Completeness {
        match &self.table {
            TableSource::Unavailable => Completeness::Unavailable,
            TableSource::Praja => Completeness::Complete,
            _ => self.compiled().map_or(Completeness::Unavailable, |c| c.table.completeness),
        }
    }

    pub(crate) fn compiled(&self) -> Option<&'static Compiled> {
        static ALL: OnceLock<Vec<Option<Compiled>>> = OnceLock::new();
        let all = ALL.get_or_init(|| {
            ENCODINGS
                .iter()
                .map(|e| {
                    let (file, source) = match &e.table {
                        TableSource::Glyphs { file, source } => (*file, *source),
                        TableSource::Nalanda => ("nalanda.tsv", include_str!("../tables/nalanda.tsv")),
                        _ => return None,
                    };
                    match Table::parse(source, file) {
                        Ok(table) => {
                            let glyphs = Glyphs::build(&table);
                            Some(Compiled { table, glyphs })
                        }
                        Err(e) => {
                            log::error!("{e}");
                            None
                        }
                    }
                })
                .collect()
        });
        let i = ENCODINGS.iter().position(|e| std::ptr::eq(e, self))?;
        all.get(i)?.as_ref()
    }
}

/// The encoding with identifier `id`.
pub fn encoding(id: &str) -> Option<&'static Encoding> {
    ENCODINGS.iter().find(|e| e.id == id)
}

/// A font name in comparable form: lower case, no spaces, hyphens or style words.
pub fn normalize_font_name(name: &str) -> String {
    let mut n: String = name
        .trim()
        .trim_matches('"')
        .split(',')
        .next()
        .unwrap_or_default()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    const STYLES: [&str; 16] = [
        "bolditalic", "italic", "oblique", "bold", "regular", "normal", "demibold", "demib", "demi", "light", "medium",
        "narrow", "wide", "condensed", "itl", "bld",
    ];
    loop {
        let before = n.len();
        for s in STYLES {
            if n.len() > s.len() + 2 {
                if let Some(rest) = n.strip_suffix(s) {
                    n = rest.to_string();
                }
            }
        }
        if n.len() == before {
            break;
        }
    }
    n
}

/// The legacy encoding of text set in font `font_name`, if it is a known legacy font.
///
/// ```
/// use puta_legacy_fonts::detect_encoding;
/// assert_eq!(detect_encoding("Nudi 01 e").map(|e| e.id), Some("nudi"));
/// assert_eq!(detect_encoding("Praja-03").map(|e| e.id), Some("praja"));
/// assert_eq!(detect_encoding("SHREE-TEL-0900").map(|e| e.id), Some("shree-tel-0900"));
/// assert_eq!(detect_encoding("Arial"), None);
/// ```
pub fn detect_encoding(font_name: &str) -> Option<&'static Encoding> {
    let k = normalize_font_name(font_name);
    if k.is_empty() || k.contains("unicode") || k.contains("uni0") || k.starts_with("bv") || k.starts_with("noto") {
        return None;
    }
    let id = if k.starts_with("walkmanchanakya") {
        "walkman-chanakya-901"
    } else if k.starts_with("chanakyamath") {
        "chanakya-math"
    } else if k.contains("chanakya") {
        "chanakya"
    } else if k.starts_with("krutidev") {
        "kruti-dev-010"
    } else if k.starts_with("shusha") {
        "shusha"
    } else if k.starts_with("shivaji") {
        "shivaji"
    } else if k.starts_with("dvtt") {
        "dv-ttyogesh"
    } else if k.starts_with("aps") && k.contains("dv") {
        "aps"
    } else if k.starts_with("nudibakshar") {
        "nudi-b"
    } else if k.starts_with("kaneng") {
        "kan-eng"
    } else if k.starts_with("akrutiknd") {
        "akruti-kannada"
    } else if k.starts_with("shreekan") || k.starts_with("srikan") {
        "shree-lipi-kannada"
    } else if k.starts_with("praja") || k.starts_with("prajavani") {
        "praja"
    } else if k.starts_with("brh") || k.starts_with("baraha") {
        if k.contains("kannada") || k.starts_with("brh") {
            "nudi"
        } else {
            return None;
        }
    } else if let Some(rest) = k.strip_prefix("nudi") {
        if rest.starts_with(|c: char| c.is_ascii_digit()) || rest.starts_with("akshar") {
            "nudi"
        } else {
            return None;
        }
    } else if k.starts_with("shreetel0900") {
        "shree-tel-0900"
    } else if k.starts_with("shreetel0902") || k.starts_with("shreetel") {
        "shree-tel-0902"
    } else if k.starts_with("tlw") || k.starts_with("telugulipi") {
        "telugu-lipi"
    } else if k.starts_with("eenadu") {
        "eenadu"
    } else if k.starts_with("vaartha") {
        "vaartha"
    } else if k.starts_with("suguna") {
        "suguna"
    } else if k.starts_with("godavari") {
        "godavari"
    } else if ["anu", "hemalatha", "priyanka", "padmini", "tikkana", "pothana"].iter().any(|p| k.starts_with(p)) {
        if k.ends_with('6') || k.contains("anu6") {
            "anu6"
        } else {
            "anu7"
        }
    } else if k.starts_with("nalanda") {
        "nalanda"
    } else {
        return None;
    };
    encoding(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_table_parses() {
        for e in ENCODINGS {
            match e.table {
                TableSource::Unavailable => assert_eq!(e.completeness(), Completeness::Unavailable),
                TableSource::Praja => {}
                _ => {
                    let c = e.compiled().unwrap_or_else(|| panic!("{} does not parse", e.id));
                    assert!(c.table.rows.len() > 100, "{}", e.id);
                    assert_eq!(c.table.completeness, Completeness::Complete, "{}", e.id);
                }
            }
        }
    }

    #[test]
    fn detects_font_names() {
        let cases = [
            ("Nudi 01 e", "nudi"),
            ("Nudi 05 k", "nudi"),
            ("BRH Kannada", "nudi"),
            ("BRHKannada-Bold", "nudi"),
            ("NudiB-Akshar", "nudi-b"),
            ("Nudi B-Akshara", "nudi-b"),
            ("Praja-03", "praja"),
            ("Praja01", "praja"),
            ("Praja Medium", "praja"),
            ("Praja Bld Itl", "praja"),
            ("Kan-EngPraja", "kan-eng"),
            ("Shree-Kan-0850", "shree-lipi-kannada"),
            ("AkrutiKndPadmaDemi", "akruti-kannada"),
            ("Chanakya", "chanakya"),
            ("Chanakya Bold", "chanakya"),
            ("Chanakyamath", "chanakya-math"),
            ("Walkman-Chanakya-901", "walkman-chanakya-901"),
            ("Walkman-Chanakya-901 Bold", "walkman-chanakya-901"),
            ("Kruti Dev 010", "kruti-dev-010"),
            ("Shivaji01", "shivaji"),
            ("DV-TTYogesh", "dv-ttyogesh"),
            ("Hemalatha", "anu7"),
            ("Priyanka Bold", "anu7"),
            ("Pothana", "anu7"),
            ("SHREE-TEL-0900", "shree-tel-0900"),
            ("Eenadu", "eenadu"),
            ("TLW-TTHemalatha", "telugu-lipi"),
            ("Nalanda", "nalanda"),
            ("Nalandagar Italic", "nalanda"),
        ];
        for (name, id) in cases {
            assert_eq!(detect_encoding(name).map(|e| e.id), Some(id), "{name}");
        }
        for name in ["Arial", "Nudi Parijatha", "Nudi Unicode 01", "Noto Sans Kannada", "BV Chitkala", ""] {
            assert!(detect_encoding(name).is_none(), "{name}");
        }
    }
}
