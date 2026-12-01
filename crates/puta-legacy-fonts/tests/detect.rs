use puta_legacy_fonts::{detect_encoding, encodings, Completeness};

#[test]
fn detects_the_brief_font_names() {
    let cases = [
        ("Nudi 01 e", Some("nudi")),
        ("Praja-03", Some("praja")),
        ("Praja03", Some("nudi")),
        ("Hemalatha", Some("anu7")),
        ("Priyanka Bold", Some("anu7")),
        ("Chanakya", Some("chanakya")),
        ("Walkman-Chanakya-901", Some("walkman-chanakya-901")),
        ("Kruti Dev 010", Some("krutidev")),
        ("Nalandagar", Some("nalanda")),
        // Shree-Tel has no permissively licensed table yet.
        ("SHREE-TEL-0900", None),
        ("Noto Sans Kannada", None),
    ];
    for (name, want) in cases {
        assert_eq!(detect_encoding(name).map(|e| e.id), want, "{name}");
    }
}

#[test]
fn every_encoding_declares_completeness_and_source() {
    let mut complete = Vec::new();
    for e in encodings() {
        assert!(!e.source.is_empty(), "{}", e.id);
        assert!(e.table.lines().any(|l| !l.starts_with('#')), "{}", e.id);
        if e.completeness == Completeness::Complete {
            complete.push(e.id);
        }
    }
    assert_eq!(complete, ["nudi", "chanakya", "chanakya-math", "nalanda"]);
}
