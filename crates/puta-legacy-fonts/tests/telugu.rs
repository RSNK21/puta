//! Telugu encodings: Anu Script 7 and 6, checked against the CC BY 4.0 test corpus of
//! unicodetononunicode.com (`tests/fixtures/te-corpus.tsv`) and known phrases.

use puta_legacy_fonts::{decode, detect_encoding, encode, encoding, Completeness, Script};

struct Line {
    unicode: String,
    anu7: Option<Vec<u8>>,
    anu6: Option<Vec<u8>>,
}

fn hex(s: &str) -> Option<Vec<u8>> {
    if s == "-" {
        return None;
    }
    s.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).ok())
        .collect()
}

fn corpus() -> Vec<Line> {
    include_str!("fixtures/te-corpus.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let mut c = l.split('\t');
            Line {
                unicode: c.next().unwrap_or("").to_string(),
                anu7: hex(c.next().unwrap_or("-")),
                anu6: hex(c.next().unwrap_or("-")),
            }
        })
        .collect()
}

fn show(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X} ")).collect()
}

fn cps(s: &str) -> String {
    s.chars().map(|c| format!("{:04X} ", c as u32)).collect()
}

fn rates(id: &str) -> (usize, usize, usize) {
    let enc = encoding(id).expect("encoding");
    let (mut total, mut enc_ok, mut dec_ok) = (0, 0, 0);
    let verbose = std::env::var("TE_VERBOSE").is_ok();
    for l in corpus() {
        let Some(bytes) = (if id == "anu7" { &l.anu7 } else { &l.anu6 }) else {
            continue;
        };
        total += 1;
        let e = encode(enc, &l.unicode);
        if e.text == *bytes {
            enc_ok += 1;
        } else if verbose {
            println!(
                "ENC {id} {}\n   want {}\n   got  {}",
                cps(&l.unicode),
                show(bytes),
                show(&e.text)
            );
        }
        let d = decode(enc, bytes);
        if d.text == l.unicode {
            dec_ok += 1;
        } else if verbose {
            println!(
                "DEC {id} {}\n   want {}\n   got  {}",
                show(bytes),
                cps(&l.unicode),
                cps(&d.text)
            );
        }
    }
    (total, enc_ok, dec_ok)
}

fn pct(n: usize, t: usize) -> f64 {
    100.0 * n as f64 / t as f64
}

fn check_corpus(id: &str, min_encode: f64, min_decode: f64) {
    let (t, e, d) = rates(id);
    println!(
        "{id}: {t} lines, encode exact {e} ({:.2}%), decode exact {d} ({:.2}%)",
        pct(e, t),
        pct(d, t)
    );
    assert!(t >= 1420, "corpus too small: {t}");
    assert!(pct(e, t) >= min_encode, "{id} encode {:.2}%", pct(e, t));
    assert!(pct(d, t) >= min_decode, "{id} decode {:.2}%", pct(d, t));
}

#[test]
fn anu7_corpus_accuracy() {
    check_corpus("anu7", 99.9, 99.0);
}

#[test]
fn anu6_corpus_accuracy() {
    check_corpus("anu6", 99.9, 99.5);
}

/// Phrase, Anu 7 bytes, Anu 6 bytes.
const PHRASES: [(&str, &str, &str); 6] = [
    ("తెలుగు", "D4 EE 5C 54 3E B7 54", "60 B3 81 B0 51 AE B0"),
    ("కృష్ణ", "BF A3 7F 77 9F 92", "48 9B 24 2B AC E2"),
    ("శ్రీ", "6C", "4E"),
    ("ప్రజా", "E7 7C 9F 43 B2", "E3 84 AC 2A EC"),
    ("స్త్రీ", "E7 64 D3 EF", "E3 8B D4 EB"),
    ("క్ష", "BF A3 8C", "48 9B C6"),
];

fn bytes(h: &str) -> Vec<u8> {
    hex(h).expect("hex")
}

#[test]
fn known_phrases_both_directions() {
    for (i, id) in ["anu7", "anu6"].into_iter().enumerate() {
        let enc = encoding(id).expect("encoding");
        for (text, a7, a6) in PHRASES {
            let want = bytes(if i == 0 { a7 } else { a6 });
            let e = encode(enc, text);
            assert!(e.is_clean(), "{id} {text}: {:?}", e.unknown);
            assert_eq!(e.text, want, "{id} encode {text}");
            let d = decode(enc, &want);
            assert!(d.is_clean(), "{id} {text}: {:?}", d.unknown);
            assert_eq!(d.text, text, "{id} decode {text}");
        }
    }
}

#[test]
fn ra_vattu_is_drawn_before_the_base() {
    let enc = encoding("anu7").expect("anu7");
    // ప్ర: the ra-vattu (E7) precedes the base ప (7C 9F).
    assert_eq!(encode(enc, "ప్ర").text, bytes("E7 7C 9F"));
    assert_eq!(decode(enc, &bytes("E7 7C 9F")).text, "ప్ర");
    // Two such syllables in a row each keep their own ra-vattu.
    let w = "ఆంధ్రప్రదేశ్";
    let e = encode(enc, w);
    assert_eq!(decode(enc, &e.text).text, w);
    // A ya-vattu stays last: త్ర్య.
    let w = "స్వాతంత్ర్య";
    assert_eq!(decode(enc, &encode(enc, w).text).text, w);
}

#[test]
fn whitespace_digits_and_punctuation() {
    for id in ["anu7", "anu6"] {
        let enc = encoding(id).expect(id);
        let text = "తెలుగు తెలుగు\n౧౨౩ , .";
        let e = encode(enc, text);
        assert!(e.is_clean(), "{id}: {:?}", e.unknown);
        assert_eq!(decode(enc, &e.text).text, text, "{id}");
    }
}

#[test]
fn unmappable_input_is_reported() {
    let enc = encoding("anu7").expect("anu7");
    let e = encode(enc, "తె\u{4E2D}లు");
    assert_eq!(e.unknown, vec![("తె".len(), '\u{4E2D}')]);
    assert_eq!(decode(enc, &e.text).text, "తెలు");
    // Unmapped legacy codes survive as Windows-1252 characters and are reported.
    let d = decode(enc, &[0x47, 0x20]);
    assert_eq!(d.text, "G ");
    assert_eq!(d.unknown, vec![(0, 0x47)]);
}

/// Glyph codes that carry no meaning in the shipped tables, outside plain ASCII
/// punctuation (which stays punctuation). The tables are partial because of these.
#[test]
fn unknown_codes_are_listed() {
    const ANU7: &str = "47 49 52 60 81 8F A0 AA AD CA D1";
    const ANU6: &str = "7B 97 A0 A2 AB CA D0 D3 DD FE";
    for (id, listed) in [("anu7", ANU7), ("anu6", ANU6)] {
        let enc = encoding(id).expect(id);
        assert_eq!(enc.completeness, Completeness::Partial);
        let mut known = [false; 256];
        for l in enc
            .table
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            for t in l.split('\t').next().unwrap_or("").split_whitespace() {
                if let Ok(b) = u8::from_str_radix(t, 16) {
                    known[usize::from(b)] = true;
                }
            }
        }
        let unknown: Vec<String> = (0x80..=0xFFusize)
            .chain([0x47, 0x49, 0x52, 0x60, 0x7B])
            .filter(|&b| !known[b])
            .map(|b| format!("{b:02X}"))
            .collect();
        let mut want: Vec<&str> = listed.split(' ').collect();
        want.sort_unstable();
        let mut got: Vec<&str> = unknown.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, want, "{id}");
    }
}

#[test]
fn font_names_are_detected() {
    for (name, id) in [
        ("Anu Script 7", "anu7"),
        ("AnuScript7.0", "anu7"),
        ("Anu Script 6", "anu6"),
        ("Anu6", "anu6"),
        ("Hemalatha", "anu7"),
        ("Priyanka Bold", "anu7"),
        ("Padmini", "anu7"),
        ("Tikkana", "anu7"),
        ("Anupama Thin", "anu7"),
    ] {
        let e = detect_encoding(name).unwrap_or_else(|| panic!("{name} not detected"));
        assert_eq!(e.id, id, "{name}");
        assert_eq!(e.script, Script::Telugu);
    }
    assert!(detect_encoding("Pothana2000 Unicode").is_none());
}

#[test]
fn encodings_are_registered() {
    let a7 = encoding("anu7").expect("anu7");
    assert_eq!(a7.display_name, "Anu Script 7");
    assert_eq!(encoding("anu6").expect("anu6").display_name, "Anu Script 6");
}
