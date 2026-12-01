//! Tests on the real fixtures in `fixtures/indesign/`.

use puta_indesign::attrs::AttrValue;
use puta_indesign::idml::model::*;
use puta_indesign::idml::{read_idml_bytes, write_idml_bytes};
use puta_indesign::indd::Endianness;
use puta_indesign::xml::{self, Element, Node};
use puta_indesign::*;
use std::collections::BTreeSet;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/indesign");

const IDML: &[&str] = &[
    "idml/4-pages.idml",
    "idml/4-pages-layers-with-guides.idml",
    "idml/2articles-0photo.idml",
];

fn path(rel: &str) -> String {
    format!("{ROOT}/{rel}")
}

fn idml_fixtures() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(path("idml"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "idml"))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    v.sort();
    assert!(v.len() >= IDML.len());
    v
}

// --- semantic XML comparison (attribute order and number spelling ignored)

fn values_equal(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let pa: Option<Vec<f64>> = a.split_whitespace().map(|x| x.parse().ok()).collect();
    let pb: Option<Vec<f64>> = b.split_whitespace().map(|x| x.parse().ok()).collect();
    matches!((pa, pb), (Some(x), Some(y)) if !x.is_empty() && x == y)
}

fn assert_same_element(a: &Element, b: &Element, ctx: &str) {
    assert_eq!(a.name, b.name, "{ctx}");
    let ctx = format!("{ctx}/{}", a.name);
    let mut aa = a.attrs.clone();
    let mut ba = b.attrs.clone();
    aa.sort();
    ba.sort();
    assert_eq!(
        aa.iter().map(|x| &x.0).collect::<Vec<_>>(),
        ba.iter().map(|x| &x.0).collect::<Vec<_>>(),
        "attribute names at {ctx}"
    );
    for ((k, va), (_, vb)) in aa.iter().zip(&ba) {
        assert!(values_equal(va, vb), "{ctx}@{k}: {va:?} vs {vb:?}");
    }
    assert_eq!(a.children.len(), b.children.len(), "child count at {ctx}");
    for (x, y) in a.children.iter().zip(&b.children) {
        match (x, y) {
            (Node::Element(x), Node::Element(y)) => assert_same_element(x, y, &ctx),
            _ => assert_eq!(x, y, "{ctx}"),
        }
    }
}

#[test]
fn idml_roundtrip_model_equality() {
    for f in idml_fixtures() {
        let doc = read_idml(&f).unwrap();
        let bytes = write_idml_bytes(&doc).unwrap();
        let again = read_idml_bytes(&bytes).unwrap();
        assert_eq!(doc, again, "{f}");
        // Writing is deterministic.
        assert_eq!(write_idml_bytes(&again).unwrap(), bytes, "{f}");
    }
}

#[test]
fn idml_roundtrip_is_lossless_at_xml_level() {
    use puta_indesign::idml::package::read_zip;
    for f in idml_fixtures() {
        let orig = read_zip(&std::fs::read(&f).unwrap()).unwrap();
        let doc = read_idml(&f).unwrap();
        let out = read_zip(&write_idml_bytes(&doc).unwrap()).unwrap();
        let names = |p: &puta_indesign::idml::package::RawPackage| {
            p.entries
                .iter()
                .map(|e| e.0.clone())
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(names(&orig), names(&out), "{f}: entry set");
        for (name, data) in &orig.entries {
            let new = out.get(name).unwrap();
            if !name.ends_with(".xml") {
                assert_eq!(data.as_slice(), new, "{f}:{name}");
                continue;
            }
            let a = xml::parse(name, data).unwrap();
            let b = xml::parse(name, new).unwrap();
            assert_eq!(a.prolog, b.prolog, "{f}:{name} prolog");
            assert_same_element(&a.root, &b.root, &format!("{f}:{name}"));
        }
    }
}

#[test]
fn idml_package_layout() {
    for f in IDML {
        let bytes = write_idml_bytes(&read_idml(path(f)).unwrap()).unwrap();
        // mimetype first, stored (method 0), content right after the header.
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0, "stored");
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(probe_bytes(&bytes[..128], None), FileKind::Idml);
    }
}

#[test]
fn idml_model_facts() {
    let d = read_idml(path("idml/4-pages.idml")).unwrap();
    assert_eq!(d.page_count(), 4);
    assert_eq!(d.spread_list().count(), 3);
    assert_eq!(d.master_spread_list().count(), 1);
    assert_eq!(d.story_list().count(), 4);
    assert_eq!(d.designmap.document.dom_version.as_deref(), Some("7.5"));
    assert_eq!(d.designmap.aid_type().as_deref(), Some("document"));
    let story = d.story("u11b").unwrap();
    assert!(story.plain_text().starts_with("Lorem ipsum dolor sit amet"));
    assert_eq!(story.paragraph_ranges().len(), 2);
    let ue4 = d.story("ue4").unwrap();
    assert_eq!(ue4.plain_text(), "My Main Article Title\nAnd a subtitle");
    // Threading and frame geometry.
    let frames = d.story_frames("u11b");
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].previous(), None);
    assert!(frames[0].preference().is_some());
    let item = PageItem::TextFrame(frames[0].clone());
    let (l, t, r, b) = item.bounds_in_parent().unwrap();
    assert!(r > l && b > t);
    // Pages and margins.
    let page = d.pages()[0];
    let (w, h) = page.size().unwrap();
    assert!((w - 566.929).abs() < 0.01 && (h - 759.685).abs() < 0.01);
    assert!(page.margin_preference().is_some());
    // Resources.
    assert!(d
        .colors()
        .iter()
        .any(|c| c.self_id.as_deref() == Some("Color/Black")));
    assert!(!d.font_families().is_empty());
    assert!(d.font_families().iter().flat_map(|f| f.fonts()).count() > 0);
    let pref = d.document_preference().unwrap();
    assert!((pref.page_width.unwrap() - w).abs() < 1e-9);
    // Styles and World-Ready attributes on the root paragraph style.
    let base = d
        .paragraph_styles()
        .into_iter()
        .find(|s| s.self_id.as_deref() == Some("ParagraphStyle/$ID/[No paragraph style]"))
        .unwrap();
    assert_eq!(
        base.text.composer.as_ref().unwrap().kind,
        ComposerKind::AdobeParagraph
    );
    assert_eq!(
        base.text.character_direction,
        Some(CharacterDirection::Default)
    );
    assert_eq!(base.text.digits_type, Some(DigitsType::Default));
    assert_eq!(base.text.kashidas, Some(Kashidas::Default));
    assert_eq!(
        base.text.diacritic_position,
        Some(DiacriticPosition::OpenType)
    );
    assert_eq!(
        base.text.paragraph_direction,
        Some(ParagraphDirection::LeftToRight)
    );
    // Inheritance: NormalParagraphStyle is based on [No paragraph style].
    let normal = d
        .resolved_paragraph_style("ParagraphStyle/$ID/NormalParagraphStyle")
        .unwrap();
    assert_eq!(normal.composer, base.text.composer);
    assert_eq!(normal.point_size, base.text.point_size);

    let g = read_idml(path("idml/4-pages-layers-with-guides.idml")).unwrap();
    assert_eq!(g.layers().len(), 2);
    let guides: usize = g.spread_list().map(|s| s.guides().count()).sum();
    assert_eq!(guides, 16);
    let a = read_idml(path("idml/2articles-0photo.idml")).unwrap();
    assert_eq!(a.page_count(), 1);
    assert_eq!(a.story("u188").unwrap().plain_text(), "THE HEADLINE HERE");
}

#[test]
fn world_ready_attributes_roundtrip() {
    let mut d = read_idml(path("idml/4-pages.idml")).unwrap();
    let story = d
        .stories
        .iter_mut()
        .flat_map(|p| p.children.iter_mut())
        .find_map(|c| match c {
            StoryPartChild::Story(s) if s.self_id.as_deref() == Some("u11b") => Some(s),
            _ => None,
        })
        .unwrap();
    fn first_psr(nodes: &mut [TextNode]) -> Option<&mut ParagraphStyleRange> {
        for n in nodes {
            match n {
                TextNode::ParagraphStyleRange(p) => return Some(p),
                TextNode::Container(c) => {
                    if let Some(p) = first_psr(&mut c.children) {
                        return Some(p);
                    }
                }
                _ => {}
            }
        }
        None
    }
    let p = first_psr(&mut story.children).unwrap();
    p.text.composer = Composer::parse_attr("$ID/HL Single Optyca");
    p.text.character_direction = Some(CharacterDirection::RightToLeft);
    p.text.paragraph_direction = Some(ParagraphDirection::RightToLeft);
    p.text.digits_type = Some(DigitsType::Devanagari);
    p.text.kashidas = Some(Kashidas::Off);
    p.text.diacritic_position = Some(DiacriticPosition::Loose);
    p.text.applied_language = Some("$ID/Hindi (India)".into());
    p.extra.push(("SomeFutureAttribute".into(), "kept".into()));

    let bytes = write_idml_bytes(&d).unwrap();
    let back = read_idml_bytes(&bytes).unwrap();
    assert_eq!(back, d);
    let pkg = puta_indesign::idml::package::read_zip(&bytes).unwrap();
    let xml = String::from_utf8(pkg.get("Stories/Story_u11b.xml").unwrap().to_vec()).unwrap();
    for needle in [
        r#"Composer="$ID/HL Single Optyca""#,
        r#"CharacterDirection="RightToLeftDirection""#,
        r#"ParagraphDirection="RightToLeftDirection""#,
        r#"DigitsType="DevanagariDigits""#,
        r#"Kashidas="KashidasOff""#,
        r#"DiacriticPosition="LoosePosition""#,
        r#"AppliedLanguage="$ID/Hindi (India)""#,
        r#"SomeFutureAttribute="kept""#,
    ] {
        assert!(xml.contains(needle), "missing {needle}");
    }
    let s = back.story("u11b").unwrap();
    let c = s.paragraph_ranges()[0].text.composer.clone().unwrap();
    assert!(c.is_world_ready() && c.id_prefix);
    assert_eq!(c.kind, ComposerKind::WorldReadySingleLine);
}

#[test]
fn new_document_with_indic_text() {
    let mut d = IdmlDocument::new_blank(595.276, 841.89, 1);
    let story = Story::from_paragraphs(
        "u100",
        &[
            ("ParagraphStyle/$ID/NormalParagraphStyle", "नमस्ते दुनिया"),
            ("ParagraphStyle/$ID/NormalParagraphStyle", "Hello world"),
            ("ParagraphStyle/$ID/NormalParagraphStyle", "வணக்கம் <&>"),
        ],
    );
    let ranges = story.paragraph_ranges();
    assert_eq!(
        ranges[0].text.composer,
        Some(Composer::WORLD_READY_PARAGRAPH)
    );
    assert_eq!(ranges[1].text.composer, None);
    assert_eq!(
        ranges[2].text.composer,
        Some(Composer::WORLD_READY_PARAGRAPH)
    );
    d.add_text_story(0, (36.0, 36.0, 559.0, 805.0), 2, story)
        .unwrap();

    let dir = std::env::temp_dir().join("puta-indesign-test");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("new.idml");
    write_idml(&d, &out).unwrap();
    assert_eq!(probe(&out).unwrap(), FileKind::Idml);
    let back = read_idml(&out).unwrap();
    assert_eq!(back, d);
    assert_eq!(back.page_count(), 1);
    let s = back.story("u100").unwrap();
    assert_eq!(s.plain_text(), "नमस्ते दुनिया\nHello world\nவணக்கம் <&>");
    let frames = back.story_frames("u100");
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].preference().unwrap().text_column_count, Some(2));
    let pkg = puta_indesign::idml::package::read_zip(&std::fs::read(&out).unwrap()).unwrap();
    let xml = String::from_utf8(pkg.get("Stories/Story_u100.xml").unwrap().to_vec()).unwrap();
    assert!(xml.contains(r#"Composer="HL Composer Optyca""#));
}

#[test]
fn special_characters_roundtrip() {
    let src = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<idPkg:Story xmlns:idPkg="http://ns.adobe.com/AdobeInDesign/idml/1.0/packaging" DOMVersion="8.0">
	<Story Self="u1">
		<ParagraphStyleRange AppliedParagraphStyle="ParagraphStyle/$ID/NormalParagraphStyle">
			<CharacterStyleRange AppliedCharacterStyle="CharacterStyle/$ID/[No character style]">
				<Content>Page <?ACE 18?> of<?ACE 19?></Content>
				<Footnote Self="u2">
					<ParagraphStyleRange><CharacterStyleRange><Content><?ACE 4?> note</Content></CharacterStyleRange></ParagraphStyleRange>
				</Footnote>
				<Br/>
				<Table Self="u3" BodyRowCount="1" ColumnCount="2">
					<Column Self="u3c0" Name="0" SingleColumnWidth="50"/>
					<Cell Self="u3i0" Name="0:0" RowSpan="1" ColumnSpan="1"><ParagraphStyleRange><CharacterStyleRange><Content>A</Content></CharacterStyleRange></ParagraphStyleRange></Cell>
					<Cell Self="u3i1" Name="1:0"><ParagraphStyleRange><CharacterStyleRange><Content>B</Content></CharacterStyleRange></ParagraphStyleRange></Cell>
				</Table>
			</CharacterStyleRange>
		</ParagraphStyleRange>
	</Story>
</idPkg:Story>"#;
    let mut d = IdmlDocument::new_blank(100.0, 100.0, 1);
    let part =
        puta_indesign::idml::reader::parse_part::<StoryPartChild>("Stories/Story_u1.xml", src)
            .unwrap();
    d.stories.push(part);
    let s = d.story("u1").unwrap();
    assert_eq!(s.plain_text(), "Page \u{18} of\u{19}\u{4} note\nA\tB\t");
    let TextNode::ParagraphStyleRange(p) = &s.children[0] else {
        panic!()
    };
    let TextNode::CharacterStyleRange(c) = &p.children[0] else {
        panic!()
    };
    let TextNode::Content(content) = &c.children[0] else {
        panic!()
    };
    assert_eq!(
        content.children[1],
        ContentPart::Special(SpecialChar::AUTO_PAGE_NUMBER)
    );
    let TextNode::Table(t) = &c.children[3] else {
        panic!()
    };
    assert_eq!(
        t.cells().map(|c| c.position().unwrap()).collect::<Vec<_>>(),
        [(0, 0), (1, 0)]
    );
    let back = read_idml_bytes(&write_idml_bytes(&d).unwrap()).unwrap();
    // The story was not referenced from designmap, so it is not reloaded;
    // check the part itself round-trips instead.
    assert!(back.story("u1").is_none());
    let bytes = puta_indesign::idml::writer::to_package(&d);
    let again = puta_indesign::idml::reader::parse_part::<StoryPartChild>(
        "Stories/Story_u1.xml",
        bytes.get("Stories/Story_u1.xml").unwrap(),
    )
    .unwrap();
    assert_eq!(again, d.stories[0]);
}

// --- INDD / INDT

#[cfg_attr(not(feature = "indd-convert"), allow(dead_code))] // `pages` needs conversion
struct InddFact {
    file: &'static str,
    kind: FileKind,
    version: &'static str,
    endianness: Endianness,
    database_pages: u32,
    pages: usize,
}

const INDD: &[InddFact] = &[
    InddFact {
        file: "indd/BlueSquare.indd",
        kind: FileKind::Indd,
        version: "4.0",
        endianness: Endianness::Big,
        database_pages: 182,
        pages: 1,
    },
    InddFact {
        file: "indd/Neddy_Flyer_HeatherRyan.indd",
        kind: FileKind::Indd,
        version: "3.0",
        endianness: Endianness::Big,
        database_pages: 364,
        pages: 1,
    },
    InddFact {
        file: "indd/bootstrap3-indesign-template.indd",
        kind: FileKind::Indd,
        version: "9.2",
        endianness: Endianness::Little,
        database_pages: 708,
        pages: 6,
    },
    InddFact {
        file: "indd/indesign-minizine-template.indd",
        kind: FileKind::Indd,
        version: "20.3",
        endianness: Endianness::Little,
        database_pages: 337,
        pages: 1,
    },
    InddFact {
        file: "indd/scml.indt",
        kind: FileKind::Indt,
        version: "7.5",
        endianness: Endianness::Little,
        database_pages: 275,
        pages: 2,
    },
    InddFact {
        file: "idml/4-pages.indd",
        kind: FileKind::Indd,
        version: "7.5",
        endianness: Endianness::Little,
        database_pages: 110,
        pages: 4,
    },
    InddFact {
        file: "idml/4-pages-layers-with-guides.indd",
        kind: FileKind::Indd,
        version: "7.5",
        endianness: Endianness::Little,
        database_pages: 80,
        pages: 4,
    },
    InddFact {
        file: "idml/2articles-0photo.indd",
        kind: FileKind::Indd,
        version: "10.0",
        endianness: Endianness::Little,
        database_pages: 82,
        pages: 1,
    },
];

#[test]
fn indd_header_facts() {
    for f in INDD {
        let p = path(f.file);
        assert_eq!(probe(&p).unwrap(), f.kind, "{}", f.file);
        let d = read_indd_with(&p, InddOptions { convert: false }).unwrap();
        assert_eq!(d.header.version_string(), f.version, "{}", f.file);
        assert_eq!(d.header.endianness, f.endianness, "{}", f.file);
        assert_eq!(d.header.database_pages, f.database_pages, "{}", f.file);
        assert_eq!(d.is_template, f.kind == FileKind::Indt);
        let xmp = d.xmp_packet.as_ref().expect("XMP packet");
        assert!(xmp.starts_with(b"<?xpacket"), "{}", f.file);
        assert!(
            d.metadata
                .creator_tool
                .as_deref()
                .unwrap_or("")
                .starts_with("Adobe InDesign")
                || f.file.contains("BlueSquare"),
            "{}: {:?}",
            f.file,
            d.metadata.creator_tool
        );
        if let Some(t) = d.thumbnail() {
            assert_eq!(&t.data[..2], &[0xFF, 0xD8], "JPEG thumbnail in {}", f.file);
        }
    }
    let d = read_indd_with(path("indd/scml.indt"), InddOptions { convert: false }).unwrap();
    assert_eq!(d.fonts().len(), 69);
    assert_eq!(d.swatches().len(), 5);
    assert_eq!(d.metadata.thumbnails.len(), 2);
    let b = read_indd_with(path("indd/BlueSquare.indd"), InddOptions { convert: false }).unwrap();
    assert_eq!(
        b.metadata.title.as_deref(),
        Some("Blue Square Test File - .indd")
    );
    assert!(!b.fonts().is_empty() && !b.swatches().is_empty() && b.thumbnail().is_some());
}

#[test]
fn indd_rejects_other_files() {
    assert!(matches!(
        read_indd_with(path("idml/4-pages.idml"), InddOptions { convert: false }),
        Err(IndesignError::NotIndd(_))
    ));
    assert_eq!(
        probe(path("indd/Neddy_Flyer_HeatherRyan.pdf")).unwrap(),
        FileKind::Unknown
    );
    // Truncated input gives an error, not a panic.
    let bytes = std::fs::read(path("idml/4-pages.indd")).unwrap();
    for len in [10, 30, 300, 4100, 9000] {
        let _ = puta_indesign::indd::read_indd_bytes(
            &bytes[..len],
            "t.indd",
            InddOptions { convert: false },
        );
    }
}

#[cfg(feature = "indd-convert")]
#[test]
fn indd_converts_to_idml() {
    for f in INDD {
        let d = read_indd(path(f.file)).unwrap();
        assert!(
            d.conversion_error.is_none(),
            "{}: {:?}",
            f.file,
            d.conversion_error
        );
        let idml = d.idml.as_ref().unwrap();
        assert_eq!(d.page_count, Some(f.pages), "{}", f.file);
        // Converter output survives our own lossless round trip.
        let again = read_idml_bytes(&write_idml_bytes(idml).unwrap()).unwrap();
        assert_eq!(&again, idml, "{}", f.file);
    }
}

/// Compare indd-utils output with the IDML that InDesign exported from the
/// same document (SimpleIDML pairs). Prints a report; asserts what matches.
#[cfg(feature = "indd-convert")]
#[test]
fn indd_conversion_matches_reference_idml() {
    for stem in ["4-pages", "4-pages-layers-with-guides", "2articles-0photo"] {
        let reference = read_idml(path(&format!("idml/{stem}.idml"))).unwrap();
        let conv = read_indd(path(&format!("idml/{stem}.indd"))).unwrap();
        let converted = conv.idml.unwrap();
        let texts = |d: &IdmlDocument| {
            d.story_list()
                .map(|s| s.plain_text())
                .filter(|t| !t.is_empty())
                .collect::<BTreeSet<_>>()
        };
        let pstyles = |d: &IdmlDocument| {
            d.paragraph_styles()
                .iter()
                .filter_map(|s| s.self_id.clone())
                .collect::<BTreeSet<_>>()
        };
        let colors = |d: &IdmlDocument| {
            d.colors()
                .iter()
                .filter_map(|c| c.self_id.clone())
                .collect::<BTreeSet<_>>()
        };
        let layers = |d: &IdmlDocument| {
            d.layers()
                .iter()
                .filter_map(|l| l.name.clone())
                .collect::<BTreeSet<_>>()
        };
        let sizes = |d: &IdmlDocument| {
            d.pages()
                .iter()
                .map(|p| {
                    p.size()
                        .map(|(w, h)| ((w * 100.0).round() as i64, (h * 100.0).round() as i64))
                })
                .collect::<Vec<_>>()
        };
        let items = |d: &IdmlDocument| d.spread_list().map(|s| s.all_items().len()).sum::<usize>();
        let guides = |d: &IdmlDocument| d.spread_list().map(|s| s.guides().count()).sum::<usize>();
        println!(
            "{stem}: pages {} / {}, spreads {} / {}, masters {} / {}, stories {} / {}, page items {} / {}, guides {} / {}, layers {:?} / {:?}, warnings {}",
            converted.page_count(), reference.page_count(),
            converted.spread_list().count(), reference.spread_list().count(),
            converted.master_spread_list().count(), reference.master_spread_list().count(),
            converted.story_list().count(), reference.story_list().count(),
            items(&converted), items(&reference),
            guides(&converted), guides(&reference),
            layers(&converted), layers(&reference),
            conv.conversion_warnings.len(),
        );
        let (tc, tr) = (texts(&converted), texts(&reference));
        println!("  story texts equal: {}", tc == tr);
        let (pc, pr) = (pstyles(&converted), pstyles(&reference));
        println!(
            "  paragraph styles only in converted: {:?}; only in reference: {:?}",
            pc.difference(&pr).collect::<Vec<_>>(),
            pr.difference(&pc).collect::<Vec<_>>()
        );
        let (cc, cr) = (colors(&converted), colors(&reference));
        println!(
            "  colors only in converted: {:?}; only in reference: {:?}",
            cc.difference(&cr).collect::<Vec<_>>(),
            cr.difference(&cc).collect::<Vec<_>>()
        );

        assert_eq!(converted.page_count(), reference.page_count(), "{stem}");
        assert_eq!(
            converted.spread_list().count(),
            reference.spread_list().count(),
            "{stem}"
        );
        assert_eq!(sizes(&converted), sizes(&reference), "{stem}");
        assert_eq!(tc, tr, "{stem}: story text");
        assert_eq!(layers(&converted), layers(&reference), "{stem}");
        assert_eq!(guides(&converted), guides(&reference), "{stem}");
        assert_eq!(items(&converted), items(&reference), "{stem}");
    }
}

/// Attribute-level comparison of objects with a `Self` id: how many of the
/// reference's attributes the converter writes, and with the same value.
#[cfg(feature = "indd-convert")]
#[test]
fn indd_conversion_attribute_coverage() {
    use std::collections::BTreeMap;
    fn collect(e: &Element, out: &mut BTreeMap<String, Vec<(String, String)>>) {
        if let Some(id) = e.attr("Self") {
            out.insert(format!("{}#{id}", e.name), e.attrs.clone());
        }
        for c in e.elements() {
            collect(c, out);
        }
    }
    fn objects(bytes: &[u8]) -> BTreeMap<String, Vec<(String, String)>> {
        let pkg = puta_indesign::idml::package::read_zip(bytes).unwrap();
        let mut out = BTreeMap::new();
        for (name, data) in &pkg.entries {
            if name.ends_with(".xml") && !name.starts_with("META-INF") {
                collect(&xml::parse(name, data).unwrap().root, &mut out);
            }
        }
        out
    }
    for stem in ["4-pages", "4-pages-layers-with-guides", "2articles-0photo"] {
        let reference = objects(&std::fs::read(path(&format!("idml/{stem}.idml"))).unwrap());
        let conv = read_indd(path(&format!("idml/{stem}.indd"))).unwrap();
        let converted = objects(conv.idml_bytes.as_ref().unwrap());
        let (mut objs, mut found, mut attrs, mut present, mut same) = (0, 0, 0, 0, 0);
        let mut missing: BTreeMap<String, usize> = BTreeMap::new();
        for (id, ra) in &reference {
            objs += 1;
            let Some(ca) = converted.get(id) else {
                continue;
            };
            found += 1;
            for (k, v) in ra {
                attrs += 1;
                match ca.iter().find(|(ck, _)| ck == k) {
                    Some((_, cv)) => {
                        present += 1;
                        if values_equal(v, cv) {
                            same += 1;
                        }
                    }
                    None => *missing.entry(k.clone()).or_default() += 1,
                }
            }
        }
        let mut top: Vec<_> = missing.into_iter().collect();
        top.sort_by_key(|x| std::cmp::Reverse(x.1));
        println!(
            "{stem}: objects with Self {found}/{objs} found; attributes present {present}/{attrs}, equal {same}/{attrs}; most-missing {:?}",
            &top[..top.len().min(8)]
        );
        assert!(
            found * 10 >= objs * 9,
            "{stem}: fewer than 90% of objects found"
        );
    }
}

// --- INX

#[test]
fn inx_detect_and_parse() {
    let src = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?aid style="33" type="document" readerVersion="4.0" featureSet="257" product="4.0(459)" ?>
<Document DOMVersion="4.0" Self="rc_d">
	<cflo Self="rc_u12e"><txsr><pcnt>c_Hello INX</pcnt></txsr></cflo>
	<Story Self="u200"><ParagraphStyleRange><CharacterStyleRange><Content>Second</Content></CharacterStyleRange></ParagraphStyleRange></Story>
</Document>"#;
    assert!(puta_indesign::inx::is_inx(src));
    assert_eq!(probe_bytes(src, Some("inx")), FileKind::Inx);
    let d = puta_indesign::inx::read_inx_bytes(src).unwrap();
    assert_eq!(d.aid_type.as_deref(), Some("document"));
    assert_eq!(d.dom_version.as_deref(), Some("4.0"));
    let stories = d.stories();
    assert_eq!(stories.len(), 2);
    assert_eq!(stories[0].text, "Second");
    assert_eq!(stories[1].text, "Hello INX");
    assert_eq!(stories[1].self_id.as_deref(), Some("u12e"));
    assert_eq!(
        puta_indesign::inx::decode_value("D_12.5"),
        puta_indesign::inx::InxValue::Number(12.5)
    );

    let dm = std::fs::read(path("idml/4-pages.idml")).unwrap();
    let pkg = puta_indesign::idml::package::read_zip(&dm).unwrap();
    assert!(matches!(
        puta_indesign::inx::read_inx_bytes(pkg.get("designmap.xml").unwrap()),
        Err(IndesignError::NotInx(_))
    ));
}
