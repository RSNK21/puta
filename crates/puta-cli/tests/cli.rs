//! Smoke tests spawning the `puta` binary.

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("puta-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn puta(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_puta"))
        .args(args)
        .output()
        .expect("spawn puta");
    assert!(
        out.status.success(),
        "puta {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn s(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn sizes_and_encodings() {
    let out = puta(&["sizes", "--family", "iso"]);
    assert!(out.contains("a4"), "{out}");
    assert!(!out.contains("letter"));
    assert!(puta(&["sizes"]).contains("letter"));
    assert!(puta(&["encodings"]).contains("nudi"));
}

#[test]
fn dump_open_convert_pagemaker() {
    let pmd = root().join("fixtures/pagemaker/shapes.pmd");
    let fonts = root().join("crates/puta-text/testfonts");
    assert!(!puta(&["dump", s(&pmd)]).is_empty());

    let out = temp("shapes.puta");
    let msg = puta(&["open", s(&pmd), "--out", s(&out)]);
    assert!(msg.contains("1 pages"), "{msg}");
    assert!(out.exists());

    let html = temp("shapes.html");
    puta(&["convert", s(&out), s(&html)]);
    assert!(std::fs::read_to_string(&html).unwrap().contains("Hello"));

    let pdf = temp("shapes.pdf");
    puta(&["convert", s(&pmd), s(&pdf), "--fonts-dir", s(&fonts)]);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));

    let txt = temp("shapes.txt");
    puta(&["convert", s(&pmd), s(&txt)]);
    assert_eq!(std::fs::read_to_string(&txt).unwrap(), "Hello\n");

    let fonts_out = puta(&["fonts", s(&pmd)]);
    assert!(
        fonts_out.contains("PageMaker") && fonts_out.contains("no legacy fonts"),
        "{fonts_out}"
    );
}

#[test]
fn text_convert_and_translit() {
    let input = temp("nudi.bin");
    std::fs::write(&input, [0x50, 0xC0, 0xA3, 0xC0, 0xDF, 0x71, 0xC0]).unwrap();
    let uni = temp("nudi.txt");
    puta(&["text", "convert", "--from", "nudi", s(&input), s(&uni)]);
    assert_eq!(std::fs::read_to_string(&uni).unwrap(), "ಕನ್ನಡ");

    let back = temp("nudi-back.bin");
    puta(&[
        "text",
        "convert",
        "--from",
        "unicode",
        "--to",
        "nudi",
        s(&uni),
        s(&back),
    ]);
    assert_eq!(
        std::fs::read(&back).unwrap(),
        [0x50, 0xC0, 0xA3, 0xC0, 0xDF, 0x71, 0xC0]
    );

    let deva = temp("deva.txt");
    puta(&[
        "translit",
        "--from",
        "kannada",
        "--to",
        "devanagari",
        s(&uni),
        s(&deva),
    ]);
    assert_eq!(std::fs::read_to_string(&deva).unwrap(), "कन्नड");
}

#[test]
fn convert_idml() {
    let idml = root().join("fixtures/indesign/idml/2articles-0photo.idml");
    let txt = temp("articles.txt");
    puta(&["convert", s(&idml), s(&txt)]);
    assert!(std::fs::read_to_string(&txt)
        .unwrap()
        .contains("THE HEADLINE HERE"));
    let out = temp("articles.idml");
    puta(&["convert", s(&idml), s(&out)]);
    let again = temp("articles2.txt");
    puta(&["convert", s(&out), s(&again)]);
    assert!(std::fs::read_to_string(&again)
        .unwrap()
        .contains("THE HEADLINE HERE"));
}

#[test]
fn bad_input_fails_cleanly() {
    let out = Command::new(env!("CARGO_BIN_EXE_puta"))
        .args(["convert", "/nonexistent/file.pmd", "x.pdf"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("puta:"));
}
