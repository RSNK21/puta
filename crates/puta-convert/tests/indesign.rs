//! IDML / INDD / INX conversion tests on the real fixtures.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use puta_convert::indesign::{
    idml_to_publication, publication_to_idml, read_idml, read_indd, read_inx, write_idml,
};
use puta_core::document as d;
use puta_core::Publication;

const IDML_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/indesign/idml");
const INDD_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/indesign/indd");

fn fixture(name: &str) -> String {
    format!("{IDML_DIR}/{name}")
}

fn temp_path(tag: &str, ext: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "puta-convert-{tag}-{}-{}.{ext}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ))
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn story_texts(p: &Publication) -> Vec<String> {
    let mut v: Vec<String> = p.stories.iter().map(|s| norm(&s.text)).collect();
    v.sort();
    v
}

fn all_text(p: &Publication) -> String {
    p.stories
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_blocks(p: &Publication) -> Vec<&d::Item> {
    let mut out = Vec::new();
    for page in &p.pages {
        for item in &page.items {
            item.walk(&mut |i| {
                if i.text_block().is_some() {
                    out.push(i);
                }
            });
        }
    }
    out
}

fn round_trip(p: &Publication) -> Publication {
    let path = temp_path("rt", "idml");
    write_idml(p, &path).unwrap();
    let back = read_idml(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    back
}

fn add(p: &mut Publication, page: d::PageId, kind: d::ItemKind, r: d::Rect) -> d::ItemId {
    let item = d::Item::new(d::ItemId(0), Publication::DEFAULT_LAYER, kind, r);
    p.add_item(page, item).unwrap()
}

#[test]
fn fixtures_import() {
    let cases = [
        ("4-pages.idml", "My Main Article Title"),
        ("4-pages-layers-with-guides.idml", "My Main Article Title"),
        ("2articles-0photo.idml", "THE HEADLINE HERE"),
    ];
    for (name, phrase) in cases {
        let path = fixture(name);
        let idml = puta_indesign::read_idml(&path).unwrap();
        let p = read_idml(&path).unwrap();
        assert_eq!(p.pages.len(), idml.page_count(), "{name}: page count");
        assert!(all_text(&p).contains(phrase), "{name}: missing {phrase:?}");
        p.validate().unwrap();
        assert_eq!(p.metadata.source_format.as_deref(), Some("IDML"));
        assert_eq!(
            p.stories.len(),
            idml.story_list().count(),
            "{name}: stories"
        );
        assert!((p.setup.width_pt - 566.93).abs() < 0.01, "{name}: width");
        assert!((p.setup.height_pt - 759.69).abs() < 0.01, "{name}: height");
        // Items were re-based to page-local coordinates.
        let page_rect = p.setup.page_rect();
        for b in text_blocks(&p) {
            assert!(
                page_rect.contains(b.bounds.center()),
                "{name}: block off page"
            );
        }
    }
}

#[test]
fn two_articles_text_blocks() {
    let p = read_idml(fixture("2articles-0photo.idml")).unwrap();
    let blocks = text_blocks(&p);
    assert!(blocks.len() >= 5, "got {} blocks", blocks.len());
    for b in &blocks {
        let tb = b.text_block().unwrap();
        assert!(p.story(tb.story).is_some());
    }
    assert!(blocks
        .iter()
        .any(|b| b.text_block().unwrap().columns.count == 2));
    let headline = p
        .stories
        .iter()
        .find(|s| s.text.contains("THE HEADLINE HERE"))
        .unwrap();
    // Styles were mapped: formatting and styled paragraphs are present.
    assert!(!p.para_styles.is_empty());
    assert!(headline
        .para_runs
        .iter()
        .any(|r| r.style.is_some() || !r.overrides.is_empty()));
    assert!(!p.colors.is_empty() && p.colors.len() > 4);
    assert!(!p.masters.is_empty());
    assert!(p.pages[0].master.is_some());
}

#[test]
fn layers_and_guides() {
    let p = read_idml(fixture("4-pages-layers-with-guides.idml")).unwrap();
    assert!(p.layers.len() > 1, "layers: {}", p.layers.len());
    let guides: Vec<_> = p.pages.iter().flat_map(|pg| pg.guides.iter()).collect();
    assert!(!guides.is_empty());
    assert!(guides.iter().any(|g| g.axis == d::Axis::Horizontal));
    assert!(guides.iter().any(|g| g.axis == d::Axis::Vertical));
    // Every item sits on a layer that exists.
    for page in &p.pages {
        for item in &page.items {
            assert!(p.layers.iter().any(|l| l.id == item.layer));
        }
    }
    // Guides survive an IDML round trip.
    let back = round_trip(&p);
    let n: usize = back.pages.iter().map(|pg| pg.guides.len()).sum();
    assert_eq!(n, guides.len());
    assert_eq!(back.layers.len(), p.layers.len());
}

#[test]
fn round_trip_two_articles() {
    let p = read_idml(fixture("2articles-0photo.idml")).unwrap();
    let back = round_trip(&p);
    assert_eq!(back.pages.len(), p.pages.len());
    assert_eq!(story_texts(&back), story_texts(&p));
    assert_eq!(text_blocks(&back).len(), text_blocks(&p).len());
    assert_eq!(back.masters.len(), p.masters.len());
    assert_eq!(back.para_styles.len(), p.para_styles.len());
    // The IDML model written by the exporter is also readable as plain IDML.
    let idml = publication_to_idml(&p).unwrap();
    assert_eq!(idml.page_count(), p.pages.len());
    let again = idml_to_publication(&idml).unwrap();
    assert_eq!(story_texts(&again), story_texts(&p));
}

#[test]
fn kannada_gets_world_ready_composer() {
    let mut p = Publication::new(d::PageSetup::default());
    let page = p.add_page();
    let story = p.add_story("ಕನ್ನಡ ಪಠ್ಯ ಇಲ್ಲಿದೆ\nPlain English paragraph\n");
    let r = p.setup.margin_rect(1);
    add(
        &mut p,
        page,
        d::ItemKind::TextBlock(d::TextBlock::new(story)),
        r,
    );

    let idml = publication_to_idml(&p).unwrap();
    let st = idml.story_list().next().unwrap();
    let ranges = st.paragraph_ranges();
    assert_eq!(ranges.len(), 2);
    assert!(ranges[0]
        .text
        .composer
        .as_ref()
        .is_some_and(|c| c.is_world_ready()));
    assert!(ranges[1].text.composer.is_none());

    let pkg = puta_indesign::idml::writer::to_package(&idml);
    let story_xml = pkg
        .entries
        .iter()
        .find(|(n, _)| n.starts_with("Stories/"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .unwrap();
    assert!(story_xml.contains("HL Composer Optyca"), "{story_xml}");
    let path = temp_path("kn", "idml");
    write_idml(&p, &path).unwrap();
    let _ = std::fs::remove_file(&path);

    let back = idml_to_publication(&idml).unwrap();
    let s = &back.stories[0];
    assert!(s.text.starts_with("ಕನ್ನಡ"));
    let first = s.para_run_at(0).unwrap();
    assert_eq!(first.overrides.composer, Some(d::Composer::WorldReady));
    let second_start = s.text.find("Plain").unwrap();
    assert!(s
        .para_run_at(second_start)
        .is_none_or(|r| r.overrides.composer != Some(d::Composer::WorldReady)));
}

#[test]
fn formatting_styles_and_threading_round_trip() {
    let mut p = Publication::new(d::PageSetup::default());
    let p1 = p.add_page();
    let p2 = p.add_page();
    let font = p.intern_font("Minion Pro", "Regular");
    let red = p.add_color(d::Color {
        id: d::ColorId(0),
        name: "Signal Red".into(),
        kind: d::ColorKind::Process,
        value: d::ColorValue::Cmyk {
            c: 0.0,
            m: 1.0,
            y: 0.9,
            k: 0.0,
        },
        overprint: false,
        library: None,
    });
    let tint = p.add_color(d::Color {
        id: d::ColorId(0),
        name: "Signal Red 50".into(),
        kind: d::ColorKind::Tint {
            base: red,
            percent: 50.0,
        },
        value: d::ColorValue::Cmyk {
            c: 0.0,
            m: 0.5,
            y: 0.45,
            k: 0.0,
        },
        overprint: false,
        library: None,
    });
    let body = p.add_para_style(d::ParaStyle {
        id: d::StyleId(0),
        name: "Body".into(),
        based_on: None,
        next_style: None,
        para: d::ParaAttrs {
            alignment: Some(d::Alignment::Justify),
            space_after: Some(6.0),
            first_indent: Some(12.0),
            ..Default::default()
        },
        char: d::CharAttrs {
            size: Some(10.0),
            font: Some(Some(font)),
            ..Default::default()
        },
    });
    let lead = p.add_para_style(d::ParaStyle {
        id: d::StyleId(0),
        name: "Lead".into(),
        based_on: Some(body),
        next_style: Some(body),
        para: d::ParaAttrs {
            alignment: Some(d::Alignment::Center),
            ..Default::default()
        },
        char: d::CharAttrs {
            size: Some(18.0),
            ..Default::default()
        },
    });
    let emph = p.add_char_style(d::CharStyle {
        id: d::StyleId(0),
        name: "Emphasis".into(),
        based_on: None,
        char: d::CharAttrs {
            italic: Some(true),
            color: Some(red),
            ..Default::default()
        },
    });

    let story = p.add_story(
        "Lead paragraph\nBody with bold word and emphasis.\nCaf\u{e9} \u{2014} end\u{2028}break",
    );
    {
        let s = p.story_mut(story).unwrap();
        s.para_runs = vec![
            d::Run {
                start: 0,
                len: 15,
                style: Some(lead),
                overrides: Default::default(),
            },
            d::Run {
                start: 15,
                len: s.text.len() - 15,
                style: Some(body),
                overrides: d::ParaAttrs {
                    space_before: Some(3.0),
                    ..Default::default()
                },
            },
        ];
        let bold_at = s.text.find("bold").unwrap();
        let emph_at = s.text.find("emphasis").unwrap();
        s.char_runs = vec![
            d::Run {
                start: bold_at,
                len: 4,
                style: None,
                overrides: d::CharAttrs {
                    bold: Some(true),
                    size: Some(11.5),
                    color: Some(tint),
                    ..Default::default()
                },
            },
            d::Run {
                start: emph_at,
                len: 8,
                style: Some(emph),
                overrides: Default::default(),
            },
        ];
        s.validate().unwrap();
    }
    let area = p.setup.margin_rect(1);
    let half = d::Rect::new(area.x, area.y, area.width, area.height / 2.0);
    let b1 = add(
        &mut p,
        p1,
        d::ItemKind::TextBlock(d::TextBlock::new(story)),
        half,
    );
    let b2 = add(
        &mut p,
        p2,
        d::ItemKind::TextBlock(d::TextBlock::new(story)),
        half,
    );
    p.thread_blocks(&[b1, b2]).unwrap();

    let back = round_trip(&p);
    assert_eq!(back.pages.len(), 2);
    assert_eq!(story_texts(&back), story_texts(&p));
    let s = &back.stories[0];
    assert_eq!(s.text, p.stories[0].text);
    // Threading survived across pages.
    let chain = back.story_blocks(s.id);
    assert_eq!(chain.len(), 2);
    assert!(back.pages[0].find_item(chain[0]).is_some());
    assert!(back.pages[1].find_item(chain[1]).is_some());
    // Styles.
    let lead_back = back
        .para_styles
        .iter()
        .find(|st| st.name == "Lead")
        .unwrap();
    let body_back = back
        .para_styles
        .iter()
        .find(|st| st.name == "Body")
        .unwrap();
    assert_eq!(lead_back.based_on, Some(body_back.id));
    assert_eq!(lead_back.next_style, Some(body_back.id));
    assert_eq!(body_back.para.alignment, Some(d::Alignment::Justify));
    assert_eq!(body_back.para.space_after, Some(6.0));
    assert_eq!(body_back.char.size, Some(10.0));
    let fid = body_back.char.font.flatten().unwrap();
    assert_eq!(back.font(fid).unwrap().family, "Minion Pro");
    assert!(back
        .char_styles
        .iter()
        .any(|c| c.name == "Emphasis" && c.char.italic == Some(true)));
    // Resolved formatting.
    let at = s.text.find("Lead").unwrap();
    assert_eq!(
        back.resolve_para_format(s.id, at).alignment,
        d::Alignment::Center
    );
    assert_eq!(back.resolve_char_format(s.id, at).size, 18.0);
    let bold_at = s.text.find("bold").unwrap();
    let f = back.resolve_char_format(s.id, bold_at);
    assert!(f.bold);
    assert_eq!(f.size, 11.5);
    let tint_back = back.color(f.color).unwrap();
    assert!(
        matches!(tint_back.kind, d::ColorKind::Tint { percent, .. } if (percent - 50.0).abs() < 1e-9)
    );
    let emph_at = s.text.find("emphasis").unwrap();
    assert!(back.resolve_char_format(s.id, emph_at).italic);
    let space_before_at = s.text.find("Body").unwrap();
    assert_eq!(
        back.resolve_para_format(s.id, space_before_at).space_before,
        3.0
    );
    assert!(s.text.contains('\u{2028}'));
    assert!(s.text.contains("Caf\u{e9} \u{2014} end"));
}

#[test]
fn shapes_images_groups_round_trip() {
    let mut p = Publication::new(d::PageSetup::default());
    let page = p.add_page();
    let red = p.add_color(d::Color {
        id: d::ColorId(0),
        name: "Red".into(),
        kind: d::ColorKind::Process,
        value: d::ColorValue::Rgb {
            r: 1.0,
            g: 0.0,
            b: 0.0,
        },
        overprint: false,
        library: None,
    });
    let stroke = d::Stroke {
        width: 2.5,
        color: d::Color::BLACK,
        ..d::Stroke::default()
    };
    let fill = d::Fill {
        pattern: d::FillPattern::Solid,
        color: red,
        ..d::Fill::default()
    };
    add(
        &mut p,
        page,
        d::ItemKind::Rect(d::RectShape {
            stroke: stroke.clone(),
            fill: fill.clone(),
            ..Default::default()
        }),
        d::Rect::new(50.0, 60.0, 100.0, 80.0),
    );
    add(
        &mut p,
        page,
        d::ItemKind::Ellipse(d::EllipseShape {
            stroke: stroke.clone(),
            fill: fill.clone(),
        }),
        d::Rect::new(200.0, 60.0, 120.0, 90.0),
    );
    let pts = vec![
        d::Point::new(50.0, 300.0),
        d::Point::new(150.0, 300.0),
        d::Point::new(100.0, 380.0),
    ];
    add(
        &mut p,
        page,
        d::ItemKind::Polygon(d::PolygonShape {
            points: pts,
            closed: true,
            stroke: stroke.clone(),
            fill: fill.clone(),
            ..Default::default()
        }),
        d::Rect::new(50.0, 300.0, 100.0, 80.0),
    );
    add(
        &mut p,
        page,
        d::ItemKind::Line(d::LineShape {
            start: d::Point::new(10.0, 500.0),
            end: d::Point::new(400.0, 520.0),
            stroke: d::Stroke {
                width: 4.0,
                ..d::Stroke::default()
            },
        }),
        d::Rect::new(10.0, 500.0, 390.0, 20.0),
    );
    add(
        &mut p,
        page,
        d::ItemKind::Frame(d::FrameItem {
            shape: d::FrameShape::Rect,
            content: Some(d::FrameContent::Image(d::ImageRef {
                link: Some("file:/Users/x/photo.jpg".into()),
                format: "jpeg".into(),
                ..Default::default()
            })),
            stroke: d::Stroke {
                style: d::StrokeStyle::None,
                ..d::Stroke::default()
            },
            fill: d::Fill::default(),
        }),
        d::Rect::new(300.0, 400.0, 150.0, 100.0),
    );
    let inner = d::Item::new(
        d::ItemId(900),
        Publication::DEFAULT_LAYER,
        d::ItemKind::Rect(d::RectShape::default()),
        d::Rect::new(400.0, 600.0, 40.0, 40.0),
    );
    let inner2 = d::Item::new(
        d::ItemId(901),
        Publication::DEFAULT_LAYER,
        d::ItemKind::Rect(d::RectShape::default()),
        d::Rect::new(450.0, 600.0, 40.0, 40.0),
    );
    add(
        &mut p,
        page,
        d::ItemKind::Group(vec![inner, inner2]),
        d::Rect::new(400.0, 600.0, 90.0, 40.0),
    );

    let back = round_trip(&p);
    let items = &back.pages[0].items;
    assert_eq!(items.len(), 6);
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    match &items[0].kind {
        d::ItemKind::Rect(r) => {
            assert!(close(r.stroke.width, 2.5));
            assert_eq!(r.fill.pattern, d::FillPattern::Solid);
            assert_eq!(back.color(r.fill.color).unwrap().name, "Red");
        }
        k => panic!("expected rect, got {k:?}"),
    }
    assert!(close(items[0].bounds.x, 50.0) && close(items[0].bounds.y, 60.0));
    assert!(close(items[0].bounds.width, 100.0) && close(items[0].bounds.height, 80.0));
    assert!(matches!(items[1].kind, d::ItemKind::Ellipse(_)));
    assert!(close(items[1].bounds.width, 120.0) && close(items[1].bounds.height, 90.0));
    match &items[2].kind {
        d::ItemKind::Polygon(pg) => {
            assert!(pg.closed);
            assert_eq!(pg.points.len(), 3);
            assert!(close(pg.points[2].y, 380.0));
        }
        k => panic!("expected polygon, got {k:?}"),
    }
    match &items[3].kind {
        d::ItemKind::Line(l) => {
            assert!(close(l.start.x, 10.0) && close(l.end.y, 520.0));
            assert!(close(l.stroke.width, 4.0));
        }
        k => panic!("expected line, got {k:?}"),
    }
    match &items[4].kind {
        d::ItemKind::Frame(f) => match &f.content {
            Some(d::FrameContent::Image(r)) => {
                assert_eq!(r.link.as_deref(), Some("file:/Users/x/photo.jpg"));
                assert_eq!(r.format, "jpeg");
            }
            c => panic!("expected image, got {c:?}"),
        },
        k => panic!("expected frame, got {k:?}"),
    }
    match &items[5].kind {
        d::ItemKind::Group(kids) => {
            assert_eq!(kids.len(), 2);
            assert!(close(kids[1].bounds.x, 450.0));
        }
        k => panic!("expected group, got {k:?}"),
    }
}

#[test]
fn masters_and_page_setup_round_trip() {
    let mut p = read_idml(fixture("4-pages.idml")).unwrap();
    p.setup.start_page_number = 5;
    p.renumber_pages();
    let back = round_trip(&p);
    assert_eq!(back.setup.start_page_number, 5);
    assert_eq!(
        back.pages.iter().map(|pg| pg.number).collect::<Vec<_>>(),
        vec![5, 6, 7, 8]
    );
    assert_eq!(back.masters.len(), p.masters.len());
    assert_eq!(back.masters[0].name, p.masters[0].name);
    assert!(back
        .pages
        .iter()
        .all(|pg| pg.master == Some(back.masters[0].id)));
    assert!((back.setup.margins.top - p.setup.margins.top).abs() < 1e-6);
}

#[test]
fn indd_import() {
    let path = format!("{INDD_DIR}/BlueSquare.indd");
    let p = read_indd(&path).unwrap();
    assert!(!p.pages.is_empty());
    p.validate().unwrap();
    assert!(matches!(
        p.metadata.source_format.as_deref(),
        Some("INDD" | "INDT")
    ));
    assert!(p.metadata.source_version.is_some());
    // Whether or not the full conversion worked, the outcome is explicit.
    println!(
        "BlueSquare: {} pages, {} items, warnings: {:?}",
        p.pages.len(),
        p.pages.iter().map(|pg| pg.items.len()).sum::<usize>(),
        p.metadata.import_warnings
    );

    let path = fixture("4-pages.indd");
    let p = read_indd(&path).unwrap();
    assert!(!p.pages.is_empty());
}

#[test]
fn inx_import_is_best_effort() {
    let inx = temp_path("inx", "inx");
    std::fs::write(
        &inx,
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <?aid style=\"50\" type=\"document\" readerVersion=\"4.0\" featureSet=\"257\" product=\"5.0(1)\" ?>\n\
         <Document DOMVersion=\"5.0\" Self=\"d\"><Story Self=\"s1\"><Content>Hello INX world</Content></Story>\
         <Story Self=\"s2\"><Content>Second story</Content></Story></Document>",
    )
    .unwrap();
    let p = read_inx(&inx).unwrap();
    let _ = std::fs::remove_file(&inx);
    assert_eq!(p.pages.len(), 1);
    assert_eq!(p.metadata.source_format.as_deref(), Some("INX"));
    assert!(!p.metadata.import_warnings.is_empty());
    assert!(all_text(&p).contains("Hello INX world"));
    assert_eq!(text_blocks(&p).len(), p.stories.len());
    p.validate().unwrap();
}
