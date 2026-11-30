//! Decoding the real PM 6.5/7.0 fixture `fixtures/pagemaker/shapes.pmd`.

use puta_pagemaker::records::rt;
use puta_pagemaker::table::RecordTable;
use puta_pagemaker::*;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/pagemaker/shapes.pmd"
);

fn doc() -> PmDocument {
    read(FIXTURE).expect("shapes.pmd decodes")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.2
}

#[test]
fn header_and_table() {
    let data = std::fs::read(FIXTURE).unwrap();
    let pl = payload(&data).unwrap();
    assert_eq!(pl.container, Container::CompoundFile);
    assert_eq!(pl.data.len(), 65536);
    let h = header::parse(&pl.data).unwrap();
    assert_eq!(h.byte_order, ByteOrder::Little);
    assert_eq!(h.version, Some(PmVersion::Pm65));
    assert_eq!((h.version_byte, h.version_word), (0x33, 0x0632));
    assert_eq!(h.platform_marker, Some(*b"MP"));
    assert_eq!((h.toc_count, h.toc_offset), (32, 61184));

    let t = RecordTable::walk(&pl.data, h.byte_order, 61184, 32);
    assert_eq!(t.root_len(), 32);
    assert_eq!(t.arrays.len(), 19);
    assert!(t.warnings.is_empty());
    // Fonts: one logical array (seq 3) stored as two fragments.
    let fonts: Vec<_> = t.of_type(rt::FONTS).collect();
    assert_eq!(fonts.len(), 2);
    assert!(fonts.iter().all(|a| a.seq == 3));
    assert_eq!(fonts[0].count + fonts[1].count, 162);
    // The page's shape array and the empty master shape slots.
    let shapes: Vec<_> = t.of_type(rt::SHAPES).collect();
    assert_eq!((shapes[0].seq, shapes[0].count), (20, 4));
    assert_eq!(t.seq_type(18), Some(rt::SHAPES));
    assert_eq!(t.seq_type(19), Some(rt::SHAPES));
    let tb: Vec<u32> = t.of_type(rt::TEXT_BLOCK).map(|a| a.seq).collect();
    assert_eq!(tb, vec![2]);
}

#[test]
fn page_setup() {
    let d = doc();
    assert_eq!(d.version, PmVersion::Pm65);
    assert!(!d.text_only);
    let ps = d.page_setup.as_ref().unwrap();
    assert_eq!((ps.width, ps.height), (612.0, 792.0));
    assert_eq!((ps.page_count, ps.start_page), (1, 1));
    assert_eq!(ps.unit, MeasurementUnit::Inches);
    assert_eq!(ps.numbering, PageNumbering::Arabic);
    assert_eq!(ps.left_page_box_twips, [-12240, -7920, 0, 7920]);
    // PageMaker defaults: inside 1", outside/top/bottom 0.75".
    let m = ps.right_page_margins.unwrap();
    assert_eq!((m.left, m.top, m.right, m.bottom), (72.0, 54.0, 54.0, 54.0));
    let l = ps.left_page_margins.unwrap();
    assert_eq!((l.left, l.right), (54.0, 72.0));

    assert_eq!(d.pages.len(), 1);
    let p = &d.pages[0];
    assert_eq!((p.number, p.side), (1, PageSide::Right));
    assert_eq!(p.margins, Some(m));
    let cols = p.columns.as_ref().unwrap();
    assert_eq!(cols.count, 1);
    assert_eq!(cols.gutter, 12.0);
    assert_eq!(cols.edges, vec![(72.0, 558.0)]);
}

#[test]
fn shapes_with_geometry() {
    let d = doc();
    let s = &d.pages[0].shapes;
    assert_eq!(s.len(), 4);
    assert_eq!(s.iter().map(|x| x.id).collect::<Vec<_>>(), [1, 2, 3, 4]);

    let r = &s[0];
    assert_eq!(r.kind, ShapeKind::Rectangle { corner_preset: 0 });
    assert_eq!(
        (r.bounds.left, r.bounds.top, r.bounds.right, r.bounds.bottom),
        (204.2, 255.95, 525.4, 436.5)
    );
    assert!(r.transform.is_none());
    let st = r.stroke.unwrap();
    assert_eq!(
        (st.style, st.width, st.tint),
        (StrokeStyle::Single, 1.0, 100)
    );
    assert_eq!(d.colours[st.colour].name, "Black");
    let f = r.fill.unwrap();
    assert_eq!((f.kind, f.colour, f.tint), (FillKind::None, 0, 100));

    match &s[1].kind {
        ShapeKind::TextFrame {
            story,
            story_id,
            frame_id,
            chars,
        } => {
            assert_eq!((*story, *story_id, *frame_id), (Some(0), 1, Some(1)));
            assert_eq!(chars.clone(), Some(0..5));
        }
        k => panic!("expected text frame, got {k:?}"),
    }
    assert_eq!(
        (
            s[1].bounds.left,
            s[1].bounds.top,
            s[1].bounds.right,
            s[1].bounds.bottom
        ),
        (131.05, 228.4, 252.0, 242.8)
    );

    // Ellipse rotated 20°: the stored bbox encloses the rotated frame.
    let e = &s[2];
    assert_eq!(e.kind, ShapeKind::Ellipse);
    let t = e.transform.unwrap();
    assert_eq!(t.rotation, 20.0);
    assert!(close(t.width, 337.5) && close(t.height, 74.8), "{t:?}");
    assert!(
        close(t.centre.x, 439.5) && close(t.centre.y, 326.3),
        "{t:?}"
    );
    let xs: Vec<f64> = t.corners().iter().map(|p| p.x).collect();
    let ys: Vec<f64> = t.corners().iter().map(|p| p.y).collect();
    let min = |v: &[f64]| v.iter().cloned().fold(f64::MAX, f64::min);
    let max = |v: &[f64]| v.iter().cloned().fold(f64::MIN, f64::max);
    assert!(close(min(&xs), e.bounds.left) && close(max(&xs), e.bounds.right));
    assert!(close(min(&ys), e.bounds.top) && close(max(&ys), e.bounds.bottom));

    let r2 = &s[3];
    let t2 = r2.transform.unwrap();
    assert_eq!(t2.rotation, 10.0);
    assert!(close(t2.width, 136.7) && close(t2.height, 61.3), "{t2:?}");
    assert!(close(t2.corners()[0].x, r2.bounds.left));
}

#[test]
fn hello_text_and_runs() {
    let d = doc();
    assert_eq!(d.stories.len(), 1);
    let st = &d.stories[0];
    assert_eq!(st.id, 1);
    assert_eq!(st.text, "Hello");
    assert_eq!(st.raw, b"Hello");
    assert_eq!(st.encoding, TextEncoding::Windows1252);
    assert_eq!(st.shape_ids, vec![2]);
    assert_eq!(
        st.frames,
        vec![StoryFrame {
            frame_id: 1,
            chars: 5,
            lines: 1
        }]
    );
    assert_eq!(st.lines.len(), 1);
    assert_eq!(st.lines[0].chars, 5);
    assert_eq!(st.lines[0].column_width, 120.95);
    assert_eq!(st.tab_records.len(), 1);

    assert_eq!(st.char_runs.len(), 1);
    let r = &st.char_runs[0];
    assert_eq!((r.start, r.len), (0, 5));
    assert_eq!(r.text, "Hello");
    assert_eq!(r.raw, b"Hello");
    assert_eq!(r.font_index, 0);
    assert_eq!(r.font_name, "WenQuanYi Micro Hei Mono");
    assert_eq!(r.size, 12.0);
    assert_eq!(r.leading, None);
    assert_eq!(d.colours[usize::from(r.colour)].name, "Black");
    assert!(r.style.italic && r.style.underline && !r.style.bold);
    assert_eq!(r.horizontal_scale, None);
    assert_eq!(r.tracking, None);
    assert_eq!(r.kerning, Some(0));
    assert_eq!(r.baseline_shift, Some(0.0));
    assert_eq!(r.tint, Some(100));
    assert_eq!(r.small_caps_size, Some(70.0));
    assert_eq!(r.super_sub_size, Some(58.3));
    assert_eq!(r.superscript_position, Some(33.3));

    assert_eq!(st.para_runs.len(), 1);
    let p = &st.para_runs[0];
    assert_eq!((p.len, p.alignment), (5, Alignment::Left));
    assert_eq!(p.style_id, None);
    assert_eq!(p.word_spacing, Some([75, 150, 100]));
    assert_eq!(p.letter_spacing, Some([-5, 25, 0]));
    assert_eq!(p.auto_leading_percent, Some(120));
    assert_eq!(p.hyphenation_zone, Some(36.0));
    assert!(p.rule_above.is_none() && p.rule_below.is_none());
}

#[test]
fn fonts_colours_styles_masters() {
    let d = doc();
    assert_eq!(d.fonts.len(), 162);
    let names: Vec<&str> = d.fonts.iter().take(3).map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["WenQuanYi Micro Hei Mono", "Times New Roman", "Arial"]
    );
    // The second fragment follows the first.
    assert_eq!(d.fonts[85].name, "Symbol");

    let cn: Vec<&str> = d.colours.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        cn,
        [
            "None",
            "Registration",
            "Paper",
            "Black",
            "Red",
            "Green",
            "Blue",
            "Cyan",
            "Magenta",
            "Yellow"
        ]
    );
    let black = &d.colours[3];
    assert_eq!(black.model, ColourModel::Cmyk);
    assert_eq!(black.cmyk, Some([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(black.rgb, [0, 0, 0]);
    assert!(black.process);
    assert_eq!(
        (d.colours[4].model, d.colours[4].rgb),
        (ColourModel::Rgb, [255, 0, 0])
    );
    assert_eq!(d.colours[7].rgb, [0, 255, 255]);
    assert_eq!(d.colours[8].rgb, [255, 0, 255]);

    let sn: Vec<&str> = d.styles.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        sn,
        [
            "Body text",
            "Caption",
            "Hanging indent",
            "Headline",
            "Subhead 1",
            "Subhead 2"
        ]
    );
    assert_eq!(
        d.styles.iter().map(|s| s.id).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6]
    );

    assert_eq!(d.masters.len(), 2);
    assert!(d
        .masters
        .iter()
        .all(|m| m.name == "Document Master" && m.shapes.is_empty()));
    assert_eq!(d.masters[1].id, 2);
    assert_eq!(
        d.layers,
        vec![Layer {
            id: 1,
            name: "Default".into()
        }]
    );
    assert!(d.images.is_empty());
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}

#[test]
fn dump_lists_table_and_records() {
    let data = std::fs::read(FIXTURE).unwrap();
    let s = dump(&data).unwrap();
    assert!(s.contains("table: 32 entries at 0xef00"), "{s}");
    assert!(s.contains("arrays: 19"));
    assert!(s.contains("story 1: \"Hello\""));
    assert!(s.contains("WenQuanYi Micro Hei Mono"));
    assert_eq!(s.lines().filter(|l| l.contains("shape seq 20")).count(), 4);
}

/// Truncated or corrupted payloads must error or degrade, never panic.
#[test]
fn corrupt_payloads_do_not_panic() {
    let data = std::fs::read(FIXTURE).unwrap();
    let p = payload(&data).unwrap().data;
    for cut in (0..p.len()).step_by(997) {
        let _ = read_bytes(&p[..cut]);
    }
    let mut state = 0x1234_5678u32;
    for _ in 0..200 {
        let mut q = p.clone();
        for _ in 0..64 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let i = state as usize % q.len();
            q[i] = (state >> 8) as u8;
        }
        let _ = read_bytes(&q);
        let _ = dump(&q);
    }
    for cut in (0..data.len()).step_by(4093) {
        let _ = read_bytes(&data[..cut]);
    }
}
