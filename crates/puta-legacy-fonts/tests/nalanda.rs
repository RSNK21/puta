//! Nalanda / Nalandagar (IAST): checked against the BV Mudrana converter's output
//! (`tests/fixtures/nalanda-oracle.tsv`, generated from `bv-legacy-converters.js`).

use puta_legacy_fonts::{decode, detect_encoding, encode, encoding, Encoding};

fn nalanda() -> &'static Encoding {
    encoding("nalanda").expect("nalanda is registered")
}

fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).expect("hex byte"))
        .collect()
}

fn show(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X} ")).collect()
}

/// (kind, input, bytes, expected) rows of the oracle fixture.
fn rows() -> Vec<(&'static str, &'static str, Vec<u8>, &'static str)> {
    include_str!("fixtures/nalanda-oracle.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let mut c = l.split('\t');
            let kind = c.next().unwrap_or("");
            let input = c.next().unwrap_or("");
            let bytes = hex(c.next().unwrap_or(""));
            let expected = c.next().unwrap_or("");
            (kind, input, bytes, expected)
        })
        .collect()
}

#[test]
fn encodes_like_the_oracle() {
    let e = nalanda();
    let mut n = 0;
    for (kind, input, bytes, _) in rows() {
        if kind != "enc" {
            continue;
        }
        let r = encode(e, input);
        assert_eq!(
            r.text,
            bytes,
            "encode {input:?}: got {} want {}",
            show(&r.text),
            show(&bytes)
        );
        assert!(r.is_clean(), "{input:?}: unknown {:?}", r.unknown);
        n += 1;
    }
    assert!(n > 100, "only {n} corpus words");
}

#[test]
fn decodes_like_the_oracle() {
    let e = nalanda();
    let mut n = 0;
    for (kind, _, bytes, expected) in rows() {
        let r = decode(e, &bytes);
        assert_eq!(r.text, expected, "decode {}", show(&bytes));
        n += 1;
        // Only whole-word rows promise a clean round trip to the input.
        if kind == "enc" {
            assert!(r.is_clean(), "{}: {:?}", show(&bytes), r.unknown);
        }
    }
    assert!(n > 800, "only {n} rows");
}

#[test]
fn corpus_round_trips() {
    use unicode_normalization::UnicodeNormalization;
    let e = nalanda();
    for (kind, input, bytes, _) in rows() {
        if kind != "enc" {
            continue;
        }
        let back = decode(e, &encode(e, input).text).text;
        let want: String = input.nfc().collect();
        assert_eq!(back, want, "{input:?} via {}", show(&bytes));
    }
}

#[test]
fn every_letter_glyph_round_trips() {
    let e = nalanda();
    for line in e.table.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = line.split('\t').collect();
        if c.len() < 4 || c[1] != "letter" || c[3] == "read" {
            continue;
        }
        let b = u8::from_str_radix(c[0], 16).expect("hex");
        let text = decode(e, &[b]).text;
        assert_eq!(encode(e, &text).text, vec![b], "code {:02X} = {text:?}", b);
    }
}

#[test]
fn known_phrases() {
    let e = nalanda();
    let d = |s: &[u8]| decode(e, s).text;
    // ṛ, ṃ, ś, ṣ and long vowels are single glyphs; the dot-below dead key comes first.
    assert_eq!(d(b"sa\xC3sk\xBEtam"), "saṃskṛtam");
    assert_eq!(d(b"\xDCr\xB6"), "śrī");
    assert_eq!(d(b"k\xA6\xA6\x6E\x61"), "kṣṣna");
    assert_eq!(d(b"\xA4Rgveda"), "Ṛgveda");
    assert_eq!(encode(e, "Śrī").text, b"\xDDr\xB6");
    assert_eq!(encode(e, "Ṭīkā").text, b"\xA4T\xB6k\x8C");
}

#[test]
fn accents_on_a_zero_width_pending_state() {
    let e = nalanda();
    // The empty spacer takes a pending accent (as BV does); a trailing accent is kept.
    assert_eq!(decode(e, &[0x5E, 0xCA, 0x61]).text, "\u{301}a");
    assert_eq!(decode(e, &[0x61, 0x5E]).text, "á");
    // Two stacked dead keys land on the same letter.
    assert_eq!(decode(e, &[0xA4, 0x5E, 0x72]).text, "ṛ́");
}

#[test]
fn glyph_less_text_is_reported() {
    let e = nalanda();
    let r = encode(e, "a~b\u{4E2D}ṁ");
    // '~' is a dead key in this font and the Chinese character has no glyph;
    // ṁ has a glyph (0xC5).
    assert_eq!(r.text, vec![b'a', b'b', 0xC5]);
    assert_eq!(r.unknown, vec![(1, '~'), (3, '\u{4E2D}')]);
    // Controls and whitespace pass through unchanged.
    let t = encode(e, "a\tb\r\n");
    assert_eq!(t.text, b"a\tb\r\n");
    assert!(t.is_clean());
}

#[test]
fn unmapped_marks_are_reported_not_invented() {
    let e = nalanda();
    // r with ring below (ISO vocalic r): the ring has no dead key.
    let r = encode(e, "kr\u{0325}");
    assert_eq!(r.text, vec![b'k', b'r']);
    assert_eq!(r.unknown, vec![(2, '\u{0325}')]);
}

#[test]
fn unmapped_control_bytes_pass_through() {
    let e = nalanda();
    let r = decode(e, b"a\x01\x09b");
    assert_eq!(r.text, "a\u{1}\tb");
    assert!(r.is_clean());
}

#[test]
fn detects_font_names() {
    for name in [
        "Nalanda",
        "NALANDA",
        "Nalanda Bold",
        "Nalandagar",
        "NalandaGar-Italic",
        "Nalanda 01",
    ] {
        assert_eq!(
            detect_encoding(name).map(|e| e.id),
            Some("nalanda"),
            "{name}"
        );
    }
    assert!(detect_encoding("BV Nanda").is_none());
}

#[test]
fn encoding_metadata() {
    let e = nalanda();
    assert_eq!(e.display_name, "Nalanda (IAST)");
    assert_eq!(e.script, puta_legacy_fonts::Script::Latin);
    assert_eq!(e.completeness, puta_legacy_fonts::Completeness::Complete);
}
