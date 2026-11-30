//! IDML fixtures: parse, check facts, write back, re-parse to equality.

use std::path::PathBuf;

use puta_indesign::idml::{
    self, package::Package, ComposerKind, ContentPart, PageItem, ShapeKind, SpreadChild, StoryNode,
    StyleKind, StyleRange,
};
use puta_indesign::xml;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/indesign/idml")
        .join(name)
}

const FIXTURES: &[&str] = &[
    "2articles-0photo.idml",
    "4-pages.idml",
    "4-pages-layers-with-guides.idml",
];

#[test]
fn every_fixture_round_trips_to_equality() {
    for name in FIXTURES {
        let path = fixture(name);
        let bytes = std::fs::read(&path).expect("fixture");
        let doc = idml::read_idml_bytes(&bytes).expect(name);
        let out = idml::write_idml_bytes(&doc).expect("write");
        let again = idml::read_idml_bytes(&out).expect("re-read");
        assert_eq!(doc, again, "{name}: model differs after round trip");

        // Every XML part of the original parses to the same tree as the
        // written one, and nothing was dropped.
        let a = Package::read_bytes(&bytes).expect("pkg");
        let b = Package::read_bytes(&out).expect("pkg out");
        for part in &a.parts {
            let written = b
                .get(&part.path)
                .unwrap_or_else(|| panic!("{name}: {} missing", part.path));
            if part.path.ends_with(".xml") {
                let ta = xml::parse_bytes(&part.data, &part.path).expect("orig xml");
                let tb = xml::parse_bytes(written, &part.path).expect("out xml");
                assert_eq!(ta, tb, "{name}: {} differs", part.path);
            } else {
                assert_eq!(part.data, written, "{name}: {} differs", part.path);
            }
        }
        assert_eq!(a.parts.len(), b.parts.len(), "{name}: part count");
        // mimetype first and stored
        assert_eq!(&out[30..38], b"mimetype");
        assert_eq!(
            puta_indesign::probe_bytes(&out, "idml"),
            puta_indesign::FileKind::Idml
        );
    }
}

#[test]
fn four_pages_facts() {
    let doc = idml::read_idml(fixture("4-pages.idml")).expect("read");
    assert_eq!(doc.dom_version(), Some("7.5"));
    assert_eq!(doc.spreads.len(), 3);
    assert_eq!(doc.master_spreads.len(), 1);
    assert_eq!(doc.page_count(), 4);
    let names: Vec<&str> = doc.pages().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["1", "2", "3", "4"]);
    for p in doc.pages() {
        assert!((p.width().expect("w") - 566.929).abs() < 0.01);
        assert!((p.height().expect("h") - 759.685).abs() < 0.01);
        assert_eq!(p.applied_master.as_deref(), Some("uca"));
        let m = p.margins.expect("margins");
        assert_eq!((m.top, m.column_count), (36.0, 1));
    }
    assert_eq!(doc.stories.len(), 4);
    let story = doc.story("u11b").expect("u11b");
    assert!(story.text().starts_with("Lorem ipsum dolor sit amet"));
    assert_eq!(story.paragraphs().len(), 2);
    assert_eq!(
        doc.story("ue4").expect("ue4").text(),
        "My Main Article Title\nAnd a subtitle"
    );
    assert_eq!(doc.text_frames().len(), 4);
    let frames = doc.story_frames("u11b");
    assert_eq!(frames.len(), 1);
    let b = frames[0].common.bounds_in_parent().expect("bounds");
    assert!(b.width() > 100.0 && b.height() > 100.0);

    let pstyles: Vec<&str> = doc
        .styles
        .of_kind(StyleKind::Paragraph)
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(pstyles, ["$ID/[No paragraph style]", "$ID/NormalParagraphStyle"]);
    // NormalParagraphStyle inherits its composer from [No paragraph style].
    let c = doc
        .styles
        .effective_composer("ParagraphStyle/$ID/NormalParagraphStyle")
        .expect("composer");
    assert_eq!(c.kind, ComposerKind::Paragraph);
    assert!(!doc.styles.of_kind(StyleKind::Character).is_empty());
    assert!(!doc.styles.of_kind(StyleKind::Toc).is_empty());

    let swatches: Vec<String> = doc
        .graphic
        .swatches()
        .into_iter()
        .filter(|s| s.visible)
        .map(|s| s.name)
        .collect();
    for s in ["Black", "Paper", "Registration", "None", "C=100 M=90 Y=10 K=0"] {
        assert!(swatches.iter().any(|x| x == s), "swatch {s}");
    }
    // Hidden process inks are listed but not visible.
    assert!(!swatches.iter().any(|x| x == "Cyan"));
    let black = doc.graphic.colors().find(|c| c.name == "Black").expect("Black");
    assert_eq!(black.space.as_deref(), Some("CMYK"));
    assert_eq!(black.value, [0.0, 0.0, 0.0, 100.0]);
    assert_eq!(doc.fonts.fonts().count(), 30);
    assert!(doc.fonts.families().any(|f| f.name == "Minion Pro"));
    assert_eq!(doc.layers().count(), 1);
}

#[test]
fn guides_and_layers() {
    let doc = idml::read_idml(fixture("4-pages-layers-with-guides.idml")).expect("read");
    let layers: Vec<&str> = doc.layers().map(|l| l.name.as_str()).collect();
    assert_eq!(layers, ["Layer2", "Layer 1"]);
    let guides: Vec<_> = doc.spreads.iter().flat_map(|s| s.guides()).collect();
    assert_eq!(guides.len(), 16);
    let on_layer2 = guides
        .iter()
        .filter(|g| g.item_layer.as_deref() == Some("u2db"))
        .count();
    assert_eq!(on_layer2, 6);
    assert!(guides
        .iter()
        .any(|g| g.orientation == "Vertical" && (g.location - 566.929).abs() < 0.01));
}

#[test]
fn two_articles_facts() {
    let doc = idml::read_idml(fixture("2articles-0photo.idml")).expect("read");
    assert_eq!(doc.dom_version(), Some("10.0"));
    assert_eq!(doc.page_count(), 1);
    assert_eq!(doc.stories.len(), 5);
    assert_eq!(doc.story("u188").expect("u188").text(), "THE HEADLINE HERE");
    assert_eq!(doc.text_frames().len(), 5);
    // "0photo": text frames only, no graphic frames.
    let shapes = doc
        .spreads
        .iter()
        .flat_map(|s| s.items())
        .filter(|i| matches!(i, PageItem::Shape(s) if s.kind == ShapeKind::Rectangle))
        .count();
    assert_eq!(shapes, 0);
    // Story u23b is pure XML structure.
    let s = doc.story("u23b").expect("u23b");
    assert!(matches!(s.children.last(), Some(StoryNode::Container(c)) if c.name == "XMLElement"));
}

/// Edits through the typed model take effect; World-Ready attributes survive.
#[test]
fn edit_and_world_ready_round_trip() {
    let mut doc = idml::read_idml(fixture("4-pages.idml")).expect("read");

    // Geometry edit.
    if let Some(SpreadChild::Page(p)) = doc.spreads[0]
        .children
        .iter_mut()
        .find(|c| matches!(c, SpreadChild::Page(_)))
    {
        let mut b = p.geometric_bounds.expect("bounds");
        b.right = 595.276;
        p.geometric_bounds = Some(b);
    }

    // A new Hindi paragraph gets the World-Ready composer by default.
    let story = doc.story_mut("ue4").expect("story");
    story.children.push(StoryNode::Paragraph(StyleRange::paragraph(
        "ParagraphStyle/$ID/NormalParagraphStyle",
        "नमस्ते दुनिया",
    )));
    // An existing range with explicit World-Ready settings using the $ID/ prefix.
    let mut tamil = StyleRange::paragraph("ParagraphStyle/$ID/NormalParagraphStyle", "x");
    tamil.text.composer = Some(idml::Composer::parse("$ID/HL Single Optyca"));
    tamil.text.character_direction = Some("LeftToRightDirection".into());
    tamil.text.digits_type = Some("NativeDigits".into());
    tamil.text.kashidas = Some("DefaultKashidas".into());
    tamil.text.diacritic_position = Some("OpentypePositionFromBaseline".into());
    tamil.text.applied_language = Some("$ID/Tamil".into());
    story.children.push(StoryNode::Paragraph(tamil));
    // A paragraph built by hand without a composer: the writer fills it in.
    let mut bare = StyleRange::paragraph("ParagraphStyle/$ID/NormalParagraphStyle", "");
    if let Some(StoryNode::Character(c)) = bare.children.first_mut() {
        c.children[0] = StoryNode::Content(vec![
            ContentPart::Text("বাংলা".into()),
            ContentPart::Special(8),
        ]);
    }
    story.children.push(StoryNode::Paragraph(bare));

    let out = idml::write_idml_bytes(&doc).expect("write");
    let again = idml::read_idml_bytes(&out).expect("re-read");
    let p = again.pages().next().expect("page");
    assert!((p.width().expect("w") - 595.276).abs() < 1e-9);

    let paras = again.story("ue4").expect("ue4").paragraphs();
    let n = paras.len();
    let hindi = paras[n - 3];
    assert_eq!(hindi.text(), "नमस्ते दुनिया\n");
    assert_eq!(
        hindi.text.composer.as_ref().map(|c| c.to_attr()).as_deref(),
        Some("HL Composer Optyca")
    );
    let tamil = paras[n - 2];
    assert_eq!(tamil.attrs.get("Composer"), Some("$ID/HL Single Optyca"));
    assert!(tamil.text.composer.as_ref().is_some_and(|c| c.is_world_ready()));
    for (k, v) in [
        ("CharacterDirection", "LeftToRightDirection"),
        ("DigitsType", "NativeDigits"),
        ("Kashidas", "DefaultKashidas"),
        ("DiacriticPosition", "OpentypePositionFromBaseline"),
        ("AppliedLanguage", "$ID/Tamil"),
    ] {
        assert_eq!(tamil.attrs.get(k), Some(v), "{k}");
    }
    let bengali = paras[n - 1];
    assert_eq!(bengali.text(), "বাংলা\t\n");
    assert_eq!(bengali.attrs.get("Composer"), Some("HL Composer Optyca"));
    // Latin paragraphs keep their (inherited) composer untouched.
    assert!(paras[0].attrs.get("Composer").is_none());

    // Turning the default off leaves the bare paragraph alone.
    let opts = idml::WriteOptions {
        default_indic_world_ready: false,
    };
    let raw = idml::read_idml_bytes(&idml::write_idml_bytes_with(&doc, &opts).expect("w"))
        .expect("r");
    let paras = raw.story("ue4").expect("ue4").paragraphs();
    assert!(paras[paras.len() - 1].attrs.get("Composer").is_none());
}

#[test]
fn new_story_and_style_are_referenced() {
    let mut doc = idml::read_idml(fixture("2articles-0photo.idml")).expect("read");
    let id = doc.new_id();
    let mut story = idml::Story::new(&id);
    story.children.push(StoryNode::Paragraph(StyleRange::paragraph(
        "ParagraphStyle/Hindi Body",
        "हिन्दी",
    )));
    doc.stories.push(story);
    doc.styles.add(idml::Style::new_paragraph("Hindi Body", true));
    let out = idml::write_idml_bytes(&doc).expect("write");
    let again = idml::read_idml_bytes(&out).expect("re-read");
    assert_eq!(again.story(&id).expect("story").text(), "हिन्दी\n");
    let style = again.styles.get("ParagraphStyle/Hindi Body").expect("style");
    assert_eq!(style.text.composer, Some(idml::Composer::WORLD_READY_PARAGRAPH));
    assert_eq!(style.based_on.as_deref(), Some("$ID/[No paragraph style]"));
    assert!(again
        .designmap
        .attrs
        .get("StoryList")
        .is_some_and(|l| l.split(' ').any(|s| s == id)));
    assert_eq!(again, idml::read_idml_bytes(&idml::write_idml_bytes(&again).expect("w")).expect("r"));
}

#[test]
fn rejects_non_idml() {
    assert!(idml::read_idml_bytes(b"not a zip").is_err());
    let pkg = Package::default();
    // A zip with the right mimetype but no designmap.
    let bytes = pkg.to_bytes().expect("zip");
    assert!(idml::read_idml_bytes(&bytes).is_err());
}
