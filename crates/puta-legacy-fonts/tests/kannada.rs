use puta_legacy_fonts::{decode, detect_encoding, encode, encoding, Completeness, Script};

const KANNADA_IDS: [&str; 5] = ["nudi", "nudi-b", "akruti-kannada", "shree-kan", "kan-eng"];

fn fixture() -> Vec<(String, Vec<u8>)> {
    include_str!("fixtures/kn-nudi-bv.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (word, hex) = l.split_once('\t').expect("fixture line");
            let bytes = hex
                .split_whitespace()
                .map(|h| u8::from_str_radix(h, 16).expect("hex"))
                .collect();
            (word.to_string(), bytes)
        })
        .collect()
}

#[test]
fn known_phrases_round_trip_in_every_kannada_layout() {
    for id in KANNADA_IDS {
        let enc = encoding(id).expect(id);
        assert_eq!(enc.script, Script::Kannada);
        for phrase in ["ಕನ್ನಡ", "ಪ್ರಜಾವಾಣಿ", "ಕರ್ನಾಟಕ ಸರ್ಕಾರ", "ಶ್ರೀ ಕೃಷ್ಣ"]
        {
            let bytes = encode(enc, phrase);
            assert!(bytes.is_clean(), "{id}: {phrase}: {:?}", bytes.unknown);
            let back = decode(enc, &bytes.text);
            assert!(back.is_clean(), "{id}: {phrase}: {:?}", back.unknown);
            assert_eq!(back.text, phrase, "{id}");
        }
    }
}

#[test]
fn nudi_known_bytes() {
    let nudi = encoding("nudi").unwrap();
    let bytes = [0x50, 0xC0, 0xA3, 0xC0, 0xDF, 0x71, 0xC0]; // PÀ£ÀßqÀ
    assert_eq!(decode(nudi, &bytes).text, "ಕನ್ನಡ");
    assert_eq!(encode(nudi, "ಕನ್ನಡ").text, bytes);
}

#[test]
fn complete_layouts_round_trip_the_word_list() {
    for id in KANNADA_IDS {
        let enc = encoding(id).unwrap();
        if enc.completeness == Completeness::Complete {
            assert_eq!(id, "nudi");
        }
        for (word, _) in fixture() {
            // Kannada digits are written as the ASCII digits the "e" fonts draw.
            if word
                .chars()
                .any(|c| (0x0CE6..=0x0CEF).contains(&u32::from(c)))
            {
                continue;
            }
            let bytes = encode(enc, &word);
            if !bytes.is_clean() {
                assert_ne!(enc.completeness, Completeness::Complete, "{id}: {word}");
                continue;
            }
            assert_eq!(decode(enc, &bytes.text).text, word, "{id}");
        }
    }
}

/// BV Mudrana's Nudi writer and kannadi's agree on how Nudi reads: every byte
/// string BV writes decodes back to its word.
#[test]
fn nudi_reads_bv_mudrana_output() {
    let nudi = encoding("nudi").unwrap();
    let words = fixture();
    let mut same_bytes = 0;
    for (word, bv) in &words {
        let d = decode(nudi, bv);
        assert!(d.is_clean(), "{word}: {:?}", d.unknown);
        let want: String = word
            .chars()
            .map(|c| match u32::from(c) {
                0x0CE6..=0x0CEF => char::from_u32(u32::from(c) - 0x0CE6 + 0x30).unwrap_or(c),
                _ => c,
            })
            .collect();
        assert_eq!(d.text, want);
        if &encode(nudi, word).text == bv {
            same_bytes += 1;
        }
    }
    // Both writers produce valid Nudi; they may pick different spellings of the
    // same glyphs for a few words.
    assert!(
        same_bytes * 100 >= words.len() * 90,
        "{same_bytes}/{}",
        words.len()
    );
}

#[test]
fn detects_kannada_fonts() {
    let cases = [
        ("Nudi 01 e", Some("nudi")),
        ("NUDI 05 K Bold", Some("nudi")),
        ("Nudi Akshar-01", Some("nudi")),
        ("BRH Kannada", Some("nudi")),
        ("Baraha Kan", Some("nudi")),
        ("Praja03", Some("nudi")),
        ("Praja 3", Some("nudi")),
        ("NudiB-Akshar", Some("nudi-b")),
        ("AkrutiKndPadma", Some("akruti-kannada")),
        ("Shree-Kan-0850", Some("shree-kan")),
        ("Kan-EngPraja", Some("kan-eng")),
        ("Nudi Uni 01 e", None),
        ("BRH Devanagari", None),
        ("Times New Roman", None),
        ("", None),
    ];
    for (name, want) in cases {
        assert_eq!(detect_encoding(name).map(|e| e.id), want, "{name}");
    }
}

/// Letters (independent vowels and consonants, U+0C85–U+0CB9) each partial layout
/// has no glyph for. These tables were derived from documents, which never used
/// these letters; the list documents the gap and fails when it changes.
#[test]
fn partial_layouts_list_their_missing_letters() {
    for id in KANNADA_IDS {
        let enc = encoding(id).unwrap();
        let missing: String = (0x0C85..=0x0CB9u32)
            .filter_map(char::from_u32)
            .filter(|c| !matches!(*c, '\u{0C8D}' | '\u{0C91}' | '\u{0CA9}' | '\u{0CB4}'))
            .filter(|c| !encode(enc, &c.to_string()).is_clean())
            .collect();
        let want = match id {
            "nudi" => "ಌ",
            "nudi-b" => "ಊಌಙಞಱ",
            "akruti-kannada" => "ಌಙಝಱ",
            "shree-kan" => "ಌಙಱ",
            _ => "ಊಌಔಙಛಝಞಱ",
        };
        assert_eq!(missing, want, "{id}");
    }
}
