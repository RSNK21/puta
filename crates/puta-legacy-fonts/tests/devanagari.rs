//! Devanagari legacy encodings: agreement with the BV Mudrana converter, round
//! trips over a Sanskrit/Hindi word list, known phrases and font-name detection.
//!
//! The oracle fixtures (`fixtures/dv-oracle-*.tsv`) hold, for each word of the
//! list, the bytes BV Mudrana's `DevLegacy.fromUnicode` writes and the text its
//! `toUnicode` reads back from them.

use puta_legacy_fonts::{
    cp1252, decode, detect_encoding, encode, encoding, Completeness, Encoding,
};
use unicode_normalization::UnicodeNormalization;

const BV_CHANAKYA: &str = include_str!("fixtures/dv-oracle-chanakya.tsv");
const BV_CHANAKYA_MATH: &str = include_str!("fixtures/dv-oracle-chanakya-math.tsv");
const BV_WALKMAN: &str = include_str!("fixtures/dv-oracle-walkman-chanakya.tsv");

const IDS: [&str; 4] = [
    "chanakya",
    "chanakya-math",
    "walkman-chanakya-901",
    "krutidev",
];

struct Row {
    unicode: String,
    /// BV's legacy bytes; `None` when BV left a character it cannot encode.
    bv_bytes: Option<Vec<u8>>,
    bv_back: String,
}

fn fixture(src: &str) -> Vec<Row> {
    src.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let mut c = l.split('\t');
            let unicode = c.next().unwrap_or_default().to_string();
            let hex = c.next().unwrap_or_default();
            let bv_back = c.next().unwrap_or_default().to_string();
            let bv_bytes = (hex != "!").then(|| {
                (0..hex.len() / 2)
                    .filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
                    .collect()
            });
            Row {
                unicode,
                bv_bytes,
                bv_back,
            }
        })
        .collect()
}

fn enc(id: &str) -> &'static Encoding {
    encoding(id).unwrap_or_else(|| panic!("encoding {id} is not registered"))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn nfc(s: &str) -> String {
    s.nfc().collect()
}

/// Agreement with the oracle as `(encode agreeing, encode total, decode agreeing,
/// decode total)`, plus a line per disagreement. Rows for which `skip` is true
/// are left out.
fn oracle(
    id: &str,
    src: &str,
    skip: impl Fn(&str) -> bool,
) -> ((usize, usize, usize, usize), Vec<String>) {
    let e = enc(id);
    let (mut enc_ok, mut enc_n, mut dec_ok, mut dec_n) = (0, 0, 0, 0);
    let mut diffs = Vec::new();
    for row in fixture(src) {
        let Some(bv) = &row.bv_bytes else { continue };
        if skip(&row.unicode) {
            continue;
        }
        enc_n += 1;
        let ours = encode(e, &row.unicode);
        if ours.text == *bv {
            enc_ok += 1;
        } else {
            diffs.push(format!(
                "encode {}: ours {} bv {}",
                row.unicode,
                hex(&ours.text),
                hex(bv)
            ));
        }
        dec_n += 1;
        let back = decode(e, bv).text;
        if back == nfc(&row.bv_back) {
            dec_ok += 1;
        } else {
            diffs.push(format!(
                "decode {}: ours {back} bv {}",
                hex(bv),
                row.bv_back
            ));
        }
    }
    ((enc_ok, enc_n, dec_ok, dec_n), diffs)
}

#[test]
fn chanakya_agrees_with_bv() {
    for (id, src) in [
        ("chanakya", BV_CHANAKYA),
        ("chanakya-math", BV_CHANAKYA_MATH),
    ] {
        let ((eo, en, dobs, dn), diffs) = oracle(id, src, |_| false);
        assert!(en > 600, "{id}: oracle corpus too small ({en})");
        assert!(
            diffs.is_empty(),
            "{id}: {eo}/{en} encode, {dobs}/{dn} decode agree; {diffs:#?}"
        );
    }
}

/// Walkman-Chanakya keeps `,` and `?` at 0x5D and 0x5C; BV passes ASCII punctuation
/// through unchanged, which draws other glyphs in that font, so those words are
/// compared without the two characters.
#[test]
fn walkman_agrees_with_bv() {
    let ((eo, en, dobs, dn), diffs) = oracle("walkman-chanakya-901", BV_WALKMAN, |u| {
        u.contains(',') || u.contains('?')
    });
    assert!(en > 600, "oracle corpus too small ({en})");
    assert!(
        diffs.is_empty(),
        "{eo}/{en} encode, {dobs}/{dn} decode agree; {diffs:#?}"
    );
}

#[test]
fn walkman_punctuation_uses_its_own_glyphs() {
    let e = enc("walkman-chanakya-901");
    assert_eq!(encode(e, "?").text, vec![0x5C]);
    assert_eq!(encode(e, ",").text, vec![0x5D]);
    assert_eq!(decode(e, &[0x5C, 0x5D]).text, "?,");
}

/// Every word that encodes cleanly decodes back to itself; for the complete
/// tables every word of the list encodes cleanly.
#[test]
fn corpus_round_trips() {
    for id in IDS {
        let e = enc(id);
        let rows = fixture(BV_CHANAKYA);
        let mut clean = 0;
        for row in &rows {
            let want = nfc(&row.unicode);
            let bytes = encode(e, &want);
            if !bytes.unknown.is_empty() {
                assert_ne!(
                    e.completeness,
                    Completeness::Complete,
                    "{id}: {want} has no glyphs: {:?}",
                    bytes.unknown
                );
                continue;
            }
            clean += 1;
            let back = decode(e, &bytes.text);
            assert_eq!(back.text, want, "{id}: {want} -> {}", hex(&bytes.text));
            assert!(back.unknown.is_empty(), "{id}: {want}: {:?}", back.unknown);
        }
        assert!(
            clean >= 680,
            "{id}: only {clean}/{} words encode",
            rows.len()
        );
    }
}

#[test]
fn known_phrases_round_trip() {
    for id in IDS {
        let e = enc(id);
        for phrase in ["संस्कृतम्", "श्री", "कृष्ण", "क्षत्रिय", "हिन्दी"]
        {
            let bytes = encode(e, phrase);
            // Walkman-Chanakya's table lacks some letters (see its table header).
            if !bytes.unknown.is_empty() {
                assert_eq!(
                    id, "walkman-chanakya-901",
                    "{id}: {phrase}: {:?}",
                    bytes.unknown
                );
                continue;
            }
            assert_eq!(decode(e, &bytes.text).text, phrase, "{id}: {phrase}");
        }
        let bytes = encode(e, "संस्कृतम्");
        assert!(bytes.unknown.is_empty(), "{id}: संस्कृतम् must encode");
        assert_eq!(decode(e, &bytes.text).text, "संस्कृतम्");
        assert_eq!(decode(e, &encode(e, "श्री").text).text, "श्री");
    }
}

#[test]
fn chanakya_known_bytes() {
    let e = enc("chanakya");
    assert_eq!(encode(e, "श्री").text, vec![0x9F, 0xE6, 0xE8]);
    assert_eq!(
        encode(e, "संस्कृतम्").text,
        vec![0xE2, 0xA2, 0x53, 0xB7, 0xEB, 0xCC, 0xD7, 0xF7]
    );
    // The i-sign is typed before its consonant.
    assert_eq!(decode(e, &[0xE7, 0xB7]).text, "कि");
    // A reph is typed after the syllable.
    assert_eq!(decode(e, &[0xB7, 0xFC]).text, "र्क");
    assert_eq!(decode(e, &[0xE7, 0xB7, 0xFC]).text, "र्कि");
}

/// Kruti Dev text as typists see it (Windows-1252 characters).
fn legacy(s: &str) -> Vec<u8> {
    let (b, unknown) = cp1252::encode(s);
    assert!(unknown.is_empty(), "{s}");
    b
}

#[test]
fn krutidev_decodes_typed_text() {
    let e = enc("krutidev");
    for (typed, want) in [
        ("fgUnh", "हिन्दी"),
        ("Hkkjr", "भारत"),
        ("Jh", "श्री"),
        ("{kf=;", "क्षत्रिय"),
        ("Kku", "ज्ञान"),
        ("çkFkZuk", "प्रार्थना"),
        ("}U}", "द्वन्द्व"),
        ("laLÑre~", "संस्कृतम्"),
        ("i`Foh", "पृथ्वी"),
        ("vk/kqfud", "आधुनिक"),
        ("dZ", "र्क"),
        ("fdZ", "र्कि"),
        ("dkZ", "र्का"),
        ("d+", "क़"),
        ("vks", "ओ"),
        ("vkS", "औ"),
        ("bZ", "ई"),
        ("#i;k", "रुपया"),
        ("d`", "कृ"),
        ("jk\"Vª", "राष्ट्र"),
        ("A", "।"),
        ("AA", "॥"),
        ("åƒ„", "०१२"),
    ] {
        let got = decode(e, &legacy(typed));
        assert_eq!(got.text, nfc(want), "{typed}");
    }
}

#[test]
fn krutidev_encodes_like_typists() {
    let e = enc("krutidev");
    for (text, typed) in [
        ("हिन्दी", "fgUnh"),
        ("भारत", "Hkkjr"),
        ("श्री", "Jh"),
        ("क्षत्रिय", "{kf=;"),
        ("ज्ञान", "Kku"),
        ("प्रार्थना", "çkFkZuk"),
        ("आधुनिक", "vk/kqfud"),
        ("र्कि", "Æd"),
        ("रुपया", "#i;k"),
        ("ॐ", "vks¡"),
    ] {
        assert_eq!(encode(e, text).text, legacy(typed), "{text}");
    }
}

#[test]
fn krutidev_smart_quotes_and_symbols() {
    let e = enc("krutidev");
    assert_eq!(encode(e, "'क' \"ख\"").text, legacy("^d* ß[kÞ"));
    assert_eq!(
        encode(e, "a").unknown.len(),
        1,
        "Latin letters have no glyph"
    );
    assert_eq!(encode(e, ".").text, legacy("-"));
    assert_eq!(decode(e, &legacy("-")).text, ".");
}

#[test]
fn unknown_bytes_and_characters_are_reported() {
    let e = enc("krutidev");
    let d = decode(e, &[0x66, 0x21, 0x20, 0x0A]);
    assert_eq!(d.unknown, vec![(1, 0x21)]);
    assert_eq!(d.text, "ि!\u{20}\n");
    let c = encode(e, "क a\n");
    assert_eq!(c.unknown, vec![(4, 'a')]);
    assert_eq!(c.text, vec![0x64, 0x20, 0x0A]);
    assert!(decode(e, &[]).text.is_empty());
    assert!(encode(e, "").text.is_empty());
}

fn unmapped(table: &str) -> Vec<u8> {
    let mut seen = [false; 256];
    for l in table.lines().filter(|l| !l.starts_with('#')) {
        let mut c = l.split('\t');
        let codes: Vec<&str> = c.next().unwrap_or("").split(' ').collect();
        let write_only = l.split('\t').nth(3).is_some_and(|n| n.contains("write"));
        if let ([code], false) = (codes.as_slice(), write_only) {
            if let Ok(b) = u8::from_str_radix(code, 16) {
                seen[usize::from(b)] = true;
            }
        }
    }
    (0x21..=0xFF).filter(|&b| !seen[usize::from(b)]).collect()
}

/// The codes the partial tables do not map yet; a table that grows must update
/// this list.
#[test]
fn partial_tables_list_their_unmapped_codes() {
    let walkman = enc("walkman-chanakya-901");
    assert_eq!(walkman.completeness, Completeness::Partial);
    let kruti = enc("krutidev");
    assert_eq!(kruti.completeness, Completeness::Partial);
    assert_eq!(
        unmapped(kruti.table),
        vec![
            0x21, 0x7F, 0x80, 0x81, 0x8D, 0x8E, 0x8F, 0x95, 0x98, 0x9A, 0x9B, 0x9C, 0x9D, 0x9E,
            0x9F, 0xA0, 0xA4, 0xA6, 0xA7, 0xA9, 0xAC, 0xAD, 0xAF, 0xB0, 0xB2, 0xB5, 0xB9, 0xC2,
            0xD0, 0xD5, 0xD7, 0xDA, 0xDB, 0xF0, 0xF2, 0xF5, 0xF6, 0xF8, 0xFA, 0xFB, 0xFC, 0xFD,
            0xFE, 0xFF,
        ]
    );
    // Walkman-Chanakya: letters such as ङ, ऊ, ऋ and the digits are not mapped.
    let walkman_unmapped = unmapped(walkman.table);
    assert_eq!(walkman_unmapped.len(), 87);
    assert!((0x80..=0x9F).all(|b| walkman_unmapped.contains(&b)));
    // The complete tables map every code but one of Chanakya Math.
    assert!(unmapped(enc("chanakya").table).is_empty());
    assert_eq!(unmapped(enc("chanakya-math").table), vec![0xCA]);
}

#[test]
fn font_names_are_detected() {
    for (name, id) in [
        ("Chanakya", "chanakya"),
        ("CHANAKYA", "chanakya"),
        ("Walkman-Chanakya-901", "walkman-chanakya-901"),
        ("Walkman Chanakya 905", "walkman-chanakya-901"),
        ("ChanakyaMath", "chanakya-math"),
        ("Chanakya Math", "chanakya-math"),
        ("Kruti Dev 010", "krutidev"),
        ("KrutiDev010", "krutidev"),
        ("Kruti Dev 010 Bold", "krutidev"),
        ("DevLys 010", "krutidev"),
        ("DevLys010", "krutidev"),
    ] {
        assert_eq!(detect_encoding(name).map(|e| e.id), Some(id), "{name}");
    }
    assert_eq!(detect_encoding("Arial"), None);
}

#[test]
fn metadata() {
    for (id, name) in [
        ("chanakya", "Chanakya"),
        ("chanakya-math", "Chanakya Math"),
        ("walkman-chanakya-901", "Walkman-Chanakya-901"),
        ("krutidev", "Kruti Dev 010 / DevLys 010"),
    ] {
        let e = enc(id);
        assert_eq!(e.display_name, name);
        assert_eq!(e.script, puta_legacy_fonts::Script::Devanagari);
        assert!(!e.source.is_empty());
    }
}
