//! Header/table/schema logic on synthetic payloads for versions and byte
//! orders without public samples (PM4, PM5, PM6.0, Mac).

mod common;

use common::*;
use puta_pagemaker::*;

fn summary(d: &PmDocument) -> String {
    let mut s = String::new();
    for p in &d.pages {
        s += &format!("page {} {:?} groups {:?}\n", p.number, p.side, p.groups);
        for sh in &p.shapes {
            s += &format!(
                "  {} {:?} {:?} {:?} {:?} {:?}\n",
                sh.id, sh.kind, sh.bounds, sh.transform, sh.stroke, sh.fill
            );
        }
    }
    for st in &d.stories {
        s += &format!("{:?} {:?}\n", st.text, st.frames);
        for r in &st.char_runs {
            s += &format!(
                "  {:?} {} {} {:?} {:?} {:?}\n",
                r.text, r.font_name, r.size, r.leading, r.horizontal_scale, r.style
            );
        }
        for r in &st.para_runs {
            s += &format!("  para {} {:?} {:?}\n", r.len, r.alignment, r.style_name);
        }
    }
    s += &format!("{:?}\n", d.page_setup);
    s += &format!(
        "{:?}\n",
        d.fonts.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
    s += &format!(
        "{:?}\n",
        d.colours
            .iter()
            .map(|c| (&c.name, c.rgb))
            .collect::<Vec<_>>()
    );
    s
}

fn shapes(d: &PmDocument, page: usize) -> &[Shape] {
    &d.pages[page].shapes
}

fn check_common(d: &PmDocument, version: PmVersion) {
    assert_eq!(d.version, version);
    assert!(!d.text_only);
    let ps = d.page_setup.as_ref().unwrap();
    assert_eq!((ps.width, ps.height, ps.page_count), (612.0, 792.0, 2));
    assert_eq!(ps.unit, MeasurementUnit::Millimetres);
    assert_eq!(d.pages.len(), 2);
    assert_eq!(d.pages[0].side, PageSide::Right);
    assert_eq!(d.pages[1].side, PageSide::Left);

    let s = shapes(d, 0);
    assert_eq!(
        s.iter().map(|x| x.id).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6, 7]
    );
    assert!(matches!(s[0].kind, ShapeKind::TextFrame { .. }));
    let b = s[0].bounds;
    assert_eq!(
        (b.left, b.top, b.right, b.bottom),
        (72.0, 72.0, 216.0, 144.0)
    );
    assert_eq!(s[3].kind, ShapeKind::GroupStart);
    assert_eq!(s[6].kind, ShapeKind::GroupEnd);
    assert_eq!(d.pages[0].groups, vec![vec![4, 5]]);
    // Left page: origin is the left page's top-left corner.
    let b = shapes(d, 1)[0].bounds;
    assert_eq!(
        (b.left, b.top, b.right, b.bottom),
        (72.0, 396.0, 216.0, 468.0)
    );

    let img = &d.images[0];
    assert_eq!(img.shape_id, 9);
    assert_eq!(img.format, ImageFormat::Tiff);
    assert_eq!(img.data, [TIFF_A, TIFF_B].concat());
    assert_eq!(
        shapes(d, 1)[1].kind,
        ShapeKind::Image {
            image: Some(0),
            metafile: false
        }
    );

    let names: Vec<&str> = d.fonts.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Arial", "Praja", "Nudi Akshara"]);
    let cn: Vec<&str> = d.colours.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cn, ["None", "Black", "Red"]);
    assert_eq!(d.styles[0].name, "Body");
    assert_eq!(d.styles[0].id, 7);
    assert_eq!(d.masters[0].name, "A-Master");

    let st = &d.stories[0];
    assert_eq!(st.id, 9);
    assert_eq!(st.text, "Hello\nWorld");
    assert_eq!(st.raw, TEXT);
    assert_eq!(
        st.frames.iter().map(|f| f.chars).collect::<Vec<_>>(),
        [6, 5]
    );
    let r = &st.char_runs;
    assert_eq!(r.len(), 2);
    assert_eq!(
        (r[0].text.as_str(), r[0].font_name.as_str()),
        ("Hello\n", "Praja")
    );
    assert_eq!((r[0].size, r[0].leading), (12.0, None));
    assert!(r[0].style.bold);
    assert_eq!(r[1].raw, b"World");
    assert_eq!(r[1].font_name, "Nudi Akshara");
    assert_eq!((r[1].size, r[1].leading), (24.0, Some(28.0)));
    assert!(r[1].style.superscript);
    assert_eq!(r[1].horizontal_scale, Some(80.0));
    assert_eq!(st.para_runs.len(), 2);
    assert_eq!(st.para_runs[0].alignment, Alignment::Centre);
    assert_eq!(st.para_runs[1].alignment, Alignment::Justify);
}

#[test]
fn pm65_full_layout() {
    let d = read_bytes(&sample(false, PM65).finish()).unwrap();
    check_common(&d, PmVersion::Pm65);
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    let s = shapes(&d, 0);

    // Threading: each frame shows its slice of the story.
    match &s[0].kind {
        ShapeKind::TextFrame { story, chars, .. } => {
            assert_eq!((*story, chars.clone()), (Some(0), Some(0..6)))
        }
        k => panic!("{k:?}"),
    }
    match &shapes(&d, 1)[0].kind {
        ShapeKind::TextFrame { chars, .. } => assert_eq!(chars.clone(), Some(6..11)),
        k => panic!("{k:?}"),
    }
    assert_eq!(d.stories[0].shape_ids, vec![1, 8]);

    let pts = [(72.0, 396.0), (144.0, 396.0), (144.0, 468.0)];
    match &s[1].kind {
        ShapeKind::Polygon { points, closed } => {
            assert!(*closed);
            assert_eq!(points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), pts);
        }
        k => panic!("{k:?}"),
    }
    match s[2].kind {
        ShapeKind::Line { start, end } => {
            assert_eq!((start.x, start.y, end.x, end.y), (0.0, 468.0, 72.0, 396.0));
            assert_eq!(s[2].stroke.unwrap().width, 2.0);
        }
        ref k => panic!("{k:?}"),
    }
    let rect = &s[4];
    let t = rect.transform.unwrap();
    assert_eq!(t.rotation, 90.0);
    assert!((t.centre.x - 300.0).abs() < 1e-9 && (t.centre.y - 446.0).abs() < 1e-9);
    assert_eq!((t.width, t.height), (72.0, 36.0));
    let st = rect.stroke.unwrap();
    assert_eq!((st.width, st.colour), (2.0, 1));
    let f = rect.fill.unwrap();
    assert_eq!((f.kind, f.colour, f.tint), (FillKind::Solid, 2, 50));

    let cols = d.pages[0].columns.as_ref().unwrap();
    assert_eq!(cols.count, 2);
    assert_eq!(cols.edges, vec![(72.0, 309.0), (321.0, 558.0)]);
    let m = d.pages[0].margins.unwrap();
    assert_eq!((m.left, m.right), (72.0, 54.0));

    assert_eq!(d.colours[1].model, ColourModel::Cmyk);
    assert_eq!(d.colours[1].cmyk, Some([0.0, 0.0, 0.0, 1.0]));
    assert_eq!(d.colours[2].rgb, [255, 0, 0]);
    let r = &d.stories[0].char_runs[1];
    assert_eq!(
        (r.tracking, r.kerning, r.baseline_shift, r.tint),
        (Some(1), Some(-25), Some(2.0), Some(50))
    );
    assert_eq!(
        d.stories[0].para_runs[0].style_name.as_deref(),
        Some("Body")
    );
    assert_eq!(d.stories[0].para_runs[0].left_indent, 18.0);
    assert_eq!(d.images[0].crop, Some([0, 0, 10, 10]));
    assert_eq!(d.images[0].original_size, Some((20, 20)));
    assert_eq!(d.layers[0].name, "Default");
}

#[test]
fn mac_big_endian_matches_windows() {
    let le = read_bytes(&sample(false, PM65).finish()).unwrap();
    let be = read_bytes(&sample(true, PM65).finish()).unwrap();
    assert_eq!(be.byte_order, ByteOrder::Big);
    assert_eq!(be.stories[0].encoding, TextEncoding::MacRoman);
    assert_eq!(summary(&le), summary(&be));
    check_common(&be, PmVersion::Pm65);
}

#[test]
fn mac_roman_text() {
    let mut b = sample(true, PM65);
    // Patch the story bytes (seq 11 is the only 0x0D array) to MacRoman "é".
    let off = b.data.windows(TEXT.len()).position(|w| w == TEXT).unwrap();
    b.data[off] = 0x8E;
    let d = read_bytes(&b.finish()).unwrap();
    assert_eq!(d.stories[0].text, "éello\nWorld");
    assert_eq!(d.stories[0].raw[0], 0x8E);
}

#[test]
fn pm6_uses_136_byte_shapes() {
    for be in [false, true] {
        let d = read_bytes(&sample(be, PM6).finish()).unwrap();
        check_common(&d, PmVersion::Pm6);
        let rect = &shapes(&d, 0)[4];
        assert_eq!(rect.transform.unwrap().rotation, 90.0);
        // Fill tint lives beyond a 136-byte record; defaults to 100.
        assert_eq!(rect.fill.unwrap().tint, 100);
        assert!(d.warnings.iter().any(|w| w.contains("not verified")));
    }
}

#[test]
fn pm5_flat_file() {
    for be in [false, true] {
        let d = read_bytes(&sample(be, PM5).finish()).unwrap();
        check_common(&d, PmVersion::Pm5);
        assert_eq!(d.container, Container::Flat);
        // u16 frame counts, text frame ids at +0x20/+0x24.
        assert_eq!(d.stories[0].shape_ids, vec![1, 8]);
        assert_eq!(d.images[0].crop, Some([0, 0, 10, 10]));
        // Colour layout undocumented: names only.
        assert_eq!(d.colours[2].model, ColourModel::Unknown(0));
    }
}

#[test]
fn pm4_flat_file() {
    for be in [false, true] {
        let d = read_bytes(&sample(be, PM4).finish()).unwrap();
        check_common(&d, PmVersion::Pm4);
        let s = shapes(&d, 0);
        // Only the common prefix is decoded for 58-byte shapes.
        assert!(s
            .iter()
            .all(|x| x.stroke.is_none() && x.transform.is_none()));
        assert!(matches!(
            s[0].kind,
            ShapeKind::TextFrame { story: None, .. }
        ));
        assert!(d.pages[0].columns.is_none());
    }
}

#[test]
fn continuation_table_keeps_sequence_numbers() {
    let plain = read_bytes(&sample(false, PM65).finish()).unwrap();
    for split in [1, 5, 12, 20] {
        let d = read_bytes(&sample(false, PM65).finish_split(split)).unwrap();
        assert_eq!(summary(&d), summary(&plain), "split at {split}");
    }
}

#[test]
fn compound_file_container() {
    let flat = sample(false, PM65).finish();
    for name in ["PageMaker", "\u{1}PageMaker"] {
        let d = read_bytes(&wrap_cfb(&flat, name)).unwrap();
        assert_eq!(d.container, Container::CompoundFile);
        check_common(&d, PmVersion::Pm65);
    }
    let err = read_bytes(&wrap_cfb(&flat, "Other")).unwrap_err();
    assert!(matches!(err, PmError::NotPageMaker(_)));
}

#[test]
fn table_loops_and_bad_offsets_are_contained() {
    let mut b = Builder::new(false, PM65);
    b.bytes(0x0D, b"text");
    // Entry 1 becomes a continuation pointing back at the root table;
    // entry 2 points past the end of the payload.
    let e = b.entry(0, 1, 0, 0);
    b.entries.push(e);
    let e = b.entry(0x19, 1000, 0x7FFF_FFF0, 0x19);
    b.entries.push(e);
    let mut data = b.finish();
    let root = u32::from_le_bytes(data[0x30..0x34].try_into().unwrap());
    let at = root as usize + 16 + 4;
    data[at..at + 4].copy_from_slice(&root.to_le_bytes());
    let d = read_bytes(&data).unwrap();
    assert_eq!(d.stories[0].text, "text");
    assert!(
        d.warnings.iter().any(|w| w.contains("referenced twice")),
        "{:?}",
        d.warnings
    );
}

#[test]
fn pm3_and_unknown_versions_fall_back_to_text() {
    let mut pm3 = vec![0, 0, 0xFF, 0x99];
    pm3.extend_from_slice(&[1, 2, 3, 0, 0x80]);
    pm3.extend_from_slice(b"The quick brown fox jumps over the lazy dog.\r");
    pm3.extend_from_slice(&[0, 0, 7, 9]);
    let d = read_bytes(&pm3).unwrap();
    assert!(d.text_only);
    assert_eq!(d.version, PmVersion::Pm3);
    assert_eq!(d.stories.len(), 1);
    assert!(d.stories[0].text.contains("The quick brown fox jumps"));

    let mut odd = sample(false, PM65).finish();
    odd[0x2A] = 0x20;
    odd[0x6C] = 0;
    let d = read_bytes(&odd).unwrap();
    assert!(d.text_only);
}

#[test]
fn not_pagemaker() {
    assert!(matches!(
        read_bytes(b"%PDF-1.4 this is not a publication at all, honestly"),
        Err(PmError::NotPageMaker(_))
    ));
    assert!(read_bytes(&[]).is_err());
}

#[test]
fn version_word_disagreement_is_reported() {
    let mut data = sample(false, PM65).finish();
    data[0x6E..0x70].copy_from_slice(&0x0500u16.to_le_bytes());
    let d = read_bytes(&data).unwrap();
    assert_eq!(d.version, PmVersion::Pm65);
    assert!(d.warnings.iter().any(|w| w.contains("version word")));
}

#[test]
fn control_characters() {
    use puta_pagemaker::text::{decode, special, Special, PAGE_NUMBER_CHAR};
    let s = decode(
        b"a\tb\x18\x17\x19\x1a\x1b\x05\x06\x01\r",
        TextEncoding::Windows1252,
    );
    assert_eq!(
        s,
        format!("a\tb{PAGE_NUMBER_CHAR}\u{AD}\u{2003}\u{2002}\u{2009}\u{2013}\u{2014} \n")
    );
    assert_eq!(special(0x18), Some(Special::PageNumber));
    assert_eq!(special(0x01), Some(Special::Unknown(1)));
    assert_eq!(special(b'a'), None);
    // One char per byte, so run offsets index the decoded text.
    assert_eq!(decode(&[0x80, 0xE9], TextEncoding::Windows1252), "€é");
    assert_eq!(decode(&[0xDB, 0x8E], TextEncoding::MacRoman), "€é");
}
