//! End-to-end conversions on real fixtures and documents built in code.

use std::io::Write;
use std::path::PathBuf;

use puta_convert::export::{
    export_html, export_tagged_text, export_txt, pdf_bytes, PdfExportOptions,
};
use puta_convert::layout::{layout_publication, LayoutOptions};
use puta_convert::open::{open_with, probe, InputFormat};
use puta_convert::smart_open::SmartOpenOptions;
use puta_core::document::ItemKind;
use puta_text::FontSystem;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fonts() -> FontSystem {
    let mut f = FontSystem::new();
    f.load_fonts_dir(root().join("crates/puta-text/testfonts"));
    f
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("puta-convert-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn all_text(p: &puta_core::Publication) -> String {
    p.stories
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn pagemaker_shapes_fixture() {
    let path = root().join("fixtures/pagemaker/shapes.pmd");
    assert_eq!(probe(&path).unwrap(), InputFormat::PageMaker);
    let p = puta_convert::pagemaker::read_pagemaker(&path).unwrap();
    assert_eq!(p.pages.len(), 1);
    assert_eq!((p.setup.width_pt, p.setup.height_pt), (612.0, 792.0));
    assert_eq!(p.setup.page_size_id.as_deref(), Some("letter"));
    assert_eq!(p.setup.margins.inside, 72.0);
    let items = &p.pages[0].items;
    let rects = items
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Rect(_)))
        .count();
    let ellipses: Vec<_> = items
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Ellipse(_)))
        .collect();
    let blocks: Vec<_> = items.iter().filter_map(|i| i.text_block()).collect();
    assert!(rects >= 1, "{items:#?}");
    assert_eq!(ellipses.len(), 1);
    assert_eq!(ellipses[0].transform.rotation_deg, 20.0);
    assert_eq!(blocks.len(), 1);
    let story = p.story(blocks[0].story).unwrap();
    assert_eq!(story.text, "Hello");
    let f = p.resolve_char_format(story.id, 0);
    assert!(f.italic && f.underline && !f.bold);
    assert_eq!(f.size, 12.0);
    assert_eq!(
        p.font(f.font.unwrap()).unwrap().family,
        "WenQuanYi Micro Hei Mono"
    );
    p.validate().unwrap();

    // Layout and PDF through puta-render.
    let fs = fonts();
    let pages = layout_publication(&p, &fs, &LayoutOptions::default()).unwrap();
    assert_eq!(pages.len(), 1);
    assert!(pages[0].items.len() >= 4, "{}", pages[0].items.len());
    let pdf = pdf_bytes(&p, &fs, &PdfExportOptions::default()).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn docx(body: &str) -> Vec<u8> {
    let ct = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document {W}><w:body>{body}</w:body></w:document>"#
    );
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    for (n, d) in [
        ("[Content_Types].xml", ct),
        ("_rels/.rels", rels),
        ("word/document.xml", &doc),
    ] {
        w.start_file(n, o).unwrap();
        w.write_all(d.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn docx_nudi_run_smart_opens_to_kannada() {
    // "ಕನ್ನಡ" typed in Nudi: P À £ À ß q À.
    let body = r#"<w:p><w:r><w:t xml:space="preserve">Title: </w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Nudi 01 e" w:hAnsi="Nudi 01 e"/><w:sz w:val="24"/></w:rPr><w:t>P&#xC0;&#xA3;&#xC0;&#xDF;q&#xC0;</w:t></w:r></w:p><w:p><w:r><w:t>Second &amp; last</w:t></w:r></w:p>"#;
    let path = temp("nudi.docx");
    std::fs::write(&path, docx(body)).unwrap();
    assert_eq!(probe(&path).unwrap(), InputFormat::Docx);

    let fs = fonts();
    let (p, report) = open_with(&path, &SmartOpenOptions::default(), &fs).unwrap();
    assert_eq!(report.fonts.len(), 1, "{report:?}");
    let f = &report.fonts[0];
    assert_eq!(
        (f.legacy_name.as_str(), f.encoding.as_str()),
        ("Nudi 01 e", "nudi")
    );
    assert_eq!(f.suggested_font, "Noto Sans Kannada");
    assert!(f.suggested_size_ratio > 0.7 && f.suggested_size_ratio < 1.3);
    assert!(report.converted);

    let story = &p.stories[0];
    assert_eq!(story.text, "Title: ಕನ್ನಡ\nSecond & last");
    let at = story.text.find('ಕ').unwrap();
    let cf = p.resolve_char_format(story.id, at);
    assert_eq!(cf.legacy_font.as_deref(), Some("Nudi 01 e"));
    assert_eq!(
        p.font(cf.font.unwrap()).unwrap().family,
        "Noto Sans Kannada"
    );
    assert_eq!(p.pages.len(), 1);
    assert!(p.pages[0].items.iter().any(|i| i.text_block().is_some()));
    p.validate().unwrap();

    let html = export_html(&p);
    assert!(html.contains("ಕನ್ನಡ"), "{html}");
    assert!(html.contains("Second &amp; last"));
    assert!(html.contains("lang=\"kn\""));
    assert!(export_txt(&p).contains("Title: ಕನ್ನಡ"));

    // PDF with real Kannada shaping.
    let pdf = pdf_bytes(&p, &fs, &PdfExportOptions::default()).unwrap();
    assert!(pdf.starts_with(b"%PDF"));

    // Survey only leaves the text alone.
    let opts = SmartOpenOptions {
        convert: false,
        ..SmartOpenOptions::default()
    };
    let (raw, rep) = open_with(&path, &opts, &fs).unwrap();
    assert!(!rep.converted);
    assert!(raw.stories[0].text.contains("P\u{C0}\u{A3}"));
}

#[test]
fn long_text_autoflows_over_threaded_pages() {
    let para = "PageMaker places text in columns and flows it from page to page. ".repeat(12);
    let text = vec![para; 16].join("\r\n");
    let path = temp("long.txt");
    std::fs::write(&path, text).unwrap();
    let fs = fonts();
    let (p, _) = open_with(&path, &SmartOpenOptions::default(), &fs).unwrap();
    assert!(p.pages.len() > 2, "{} pages", p.pages.len());
    let blocks = p.story_blocks(p.stories[0].id);
    assert_eq!(blocks.len(), p.pages.len());
    let layout = puta_convert::layout::flow_text(&p, &fs).unwrap();
    assert!(layout.overset_stories.is_empty());
    p.validate().unwrap();
}

#[test]
fn tagged_text_export_reimports() {
    let body = r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:t xml:space="preserve"> and ಕನ್ನಡ &lt;tag&gt;</w:t></w:r></w:p>"#;
    let path = temp("tag.docx");
    std::fs::write(&path, docx(body)).unwrap();
    let (p, _) = open_with(&path, &SmartOpenOptions::default(), &fonts()).unwrap();
    let tagged = export_tagged_text(&p);
    assert!(tagged.starts_with("<PMTags1.0 win>"));
    let back = puta_office::import_bytes(tagged.as_bytes()).unwrap();
    assert_eq!(back.format, puta_office::SourceFormat::TaggedText);
    assert_eq!(back.plain_text().trim_end(), all_text(&p));
    assert!(back.paragraphs[0].runs.iter().any(|r| r.bold));
}

#[test]
fn puta_round_trip_via_open_any_path() {
    let path = root().join("fixtures/pagemaker/shapes.pmd");
    let fs = fonts();
    let (p, _) = open_with(&path, &SmartOpenOptions::default(), &fs).unwrap();
    let out = temp("shapes.puta");
    puta_convert::export::export_to_path(&p, &out, &fs).unwrap();
    assert_eq!(probe(&out).unwrap(), InputFormat::Puta);
    let (q, _) = open_with(&out, &SmartOpenOptions::default(), &fs).unwrap();
    assert_eq!(all_text(&q), "Hello");
    assert_eq!(q.pages.len(), 1);
}
