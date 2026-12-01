//! Engine tests on the bundled Noto fonts (see testfonts/OFL.txt).

use puta_core::document::{
    Alignment, CharFormat, Hyphenation, Leading, LeadingMethod, ParaFormat, TabAlign, TabStop,
};
use puta_text::linebreak::cluster_boundaries;
use puta_text::*;

fn fonts() -> FontSystem {
    let mut f = FontSystem::new();
    f.load_fonts_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/testfonts"));
    assert!(f.families().len() >= 5, "{:?}", f.families());
    f
}

fn ctx<'a>(f: &'a FontSystem, m: &'a FontMap) -> LayoutContext<'a> {
    LayoutContext::new(f, m)
}

fn para(text: &str, fmt: ParaFormat) -> Paragraph {
    Paragraph::new(0, text, fmt, CharFormat::default())
}

fn family(f: &FontSystem, id: FaceId) -> String {
    f.face(id).unwrap().family.clone()
}

/// Glyphs of all non-leader runs.
fn glyph_count(l: &Line) -> usize {
    l.runs
        .iter()
        .filter(|r| !r.leader)
        .map(|r| r.glyphs.len())
        .sum()
}

#[test]
fn indic_words_form_conjuncts() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    for (word, fam) in [
        ("ಕನ್ನಡ", "Noto Sans Kannada"),
        ("తెలుగు", "Noto Sans Telugu"),
        ("संस्कृतम्", "Noto Sans Devanagari"),
        ("க்ஷேத்திரம்", "Noto Sans Tamil"),
    ] {
        let c =
            compose_paragraph(&ctx(&f, &m), &para(word, ParaFormat::default()), 500.0, 0).unwrap();
        assert_eq!(c.lines.len(), 1);
        let l = &c.lines[0];
        assert!(
            l.runs.iter().all(|r| family(&f, r.font_id) == fam),
            "{word}: fallback face"
        );
        let n = glyph_count(l);
        let cps = word.chars().count();
        println!("{word}: {cps} code points -> {n} glyphs");
        assert!(n < cps, "{word}: {n} glyphs for {cps} code points");
        assert!(
            l.runs
                .iter()
                .flat_map(|r| &r.glyphs)
                .all(|g| g.glyph_id != 0),
            "{word}: .notdef"
        );
        assert!(l.width > 0.0);
    }
}

#[test]
fn mixed_script_itemization_and_measure() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let c = compose_paragraph(
        &ctx(&f, &m),
        &para("Kannada ಕನ್ನಡ and Hindi हिन्दी.\n", ParaFormat::default()),
        1000.0,
        0,
    )
    .unwrap();
    let fams: Vec<String> = c.lines[0]
        .runs
        .iter()
        .map(|r| family(&f, r.font_id))
        .collect();
    assert!(fams.contains(&"Noto Sans".to_string()));
    assert!(fams.contains(&"Noto Sans Kannada".to_string()));
    assert!(fams.contains(&"Noto Sans Devanagari".to_string()));
    let latin = f.query("Noto Sans", 400, false).unwrap();
    let w12 = measure_text(&f, latin, 12.0, "Puta").unwrap();
    let w24 = measure_text(&f, latin, 24.0, "Puta").unwrap();
    assert!(w12 > 10.0 && (w24 - 2.0 * w12).abs() < 1e-9);
    let s = size_for_width(&f, latin, "Puta", w24).unwrap().unwrap();
    assert!((s - 24.0).abs() < 1e-9);
}

#[test]
fn breaks_never_split_ksha() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let text = "క్షేత్రం క్షమించు రక్షణ పరీక్షలు అక్షరాలు లక్ష్యం దక్షిణ భిక్షకుడు సాక్షి\n";
    let ksha = "క్ష";
    let inside: Vec<usize> = text
        .match_indices(ksha)
        .flat_map(|(i, s)| (i + 1..i + s.len()).collect::<Vec<_>>())
        .collect();
    let mut fmt = ParaFormat {
        alignment: Alignment::Justify,
        ..ParaFormat::default()
    };
    fmt.hyphenation = Hyphenation {
        min_word: 2,
        min_before: 1,
        min_after: 1,
        max_consecutive: 0,
        zone: 0.0,
        ..Hyphenation::default()
    };
    for width in [8.0, 20.0, 35.0, 50.0, 70.0, 90.0, 130.0] {
        let c = compose_paragraph(&ctx(&f, &m), &para(text, fmt.clone()), width, 0).unwrap();
        for l in &c.lines {
            assert!(
                !inside.contains(&l.start),
                "width {width}: line starts inside క్ష at {}",
                l.start
            );
            assert!(text.is_char_boundary(l.start));
        }
        // Lines tile the paragraph.
        assert_eq!(c.lines[0].start, 0);
        assert_eq!(c.lines.last().unwrap().end, text.len());
        for w in c.lines.windows(2) {
            assert_eq!(w[0].end, w[1].start);
        }
    }
    // Cluster segmentation keeps the conjunct whole.
    assert!(cluster_boundaries(text).iter().all(|b| !inside.contains(b)));
}

fn content_right(l: &Line) -> f64 {
    let mut right = l.x;
    for r in l.runs.iter().filter(|r| !r.leader) {
        let mut pen = r.x;
        for g in &r.glyphs {
            pen += g.x_advance;
            if !g.is_word_space() {
                right = right.max(pen);
            }
        }
    }
    right
}

#[test]
fn justification_fills_measure() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let latin =
        "The quick brown fox jumps over the lazy dog while typesetters argue about hyphenation, \
                 justification and the proper width of word spaces in narrow newspaper columns.\n";
    let kannada =
        "ಕನ್ನಡ ಭಾಷೆಯು ದ್ರಾವಿಡ ಭಾಷಾ ಕುಟುಂಬಕ್ಕೆ ಸೇರಿದ ಪ್ರಮುಖ ಭಾಷೆಗಳಲ್ಲಿ ಒಂದಾಗಿದೆ ಮತ್ತು ಕರ್ನಾಟಕ ರಾಜ್ಯದ ಆಡಳಿತ ಭಾಷೆಯಾಗಿದೆ.\n";
    for (text, width) in [
        (latin, 150.0),
        (latin, 233.3),
        (kannada, 160.0),
        (kannada, 241.7),
    ] {
        let fmt = ParaFormat {
            alignment: Alignment::Justify,
            left_indent: 6.0,
            right_indent: 4.0,
            first_indent: 12.0,
            ..ParaFormat::default()
        };
        let c = compose_paragraph(&ctx(&f, &m), &para(text, fmt), width, 0).unwrap();
        assert!(c.lines.len() >= 3, "{} lines", c.lines.len());
        let n = c.lines.len();
        for (i, l) in c.lines.iter().enumerate() {
            let right = content_right(l);
            if i + 1 < n {
                assert!(l.justified);
                assert!(
                    (right - (width - 4.0)).abs() < 0.01,
                    "line {i}: right edge {right} vs {}",
                    width - 4.0
                );
                assert!((l.x + l.width - (width - 4.0)).abs() < 0.01);
            } else {
                assert!(!l.justified && right < width - 4.0 + 0.01);
            }
            let left = if i == 0 { 18.0 } else { 6.0 };
            assert!((l.x - left).abs() < 1e-9);
        }
    }
}

#[test]
fn force_justify_and_alignment() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let fj = ParaFormat {
        alignment: Alignment::ForceJustify,
        ..ParaFormat::default()
    };
    let c = compose_paragraph(&ctx(&f, &m), &para("one two three\n", fj), 200.0, 0).unwrap();
    assert!((content_right(&c.lines[0]) - 200.0).abs() < 0.01);
    let r = ParaFormat {
        alignment: Alignment::Right,
        ..ParaFormat::default()
    };
    let c = compose_paragraph(&ctx(&f, &m), &para("right\n", r), 200.0, 0).unwrap();
    assert!((content_right(&c.lines[0]) - 200.0).abs() < 1e-6);
    let ce = ParaFormat {
        alignment: Alignment::Center,
        ..ParaFormat::default()
    };
    let c = compose_paragraph(&ctx(&f, &m), &para("centre\n", ce), 200.0, 0).unwrap();
    let l = &c.lines[0];
    assert!((l.x - (200.0 - l.width) / 2.0).abs() < 1e-6);
}

#[test]
fn hyphenation_latin_and_indic() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let fmt = ParaFormat {
        alignment: Alignment::Justify,
        ..ParaFormat::default()
    };
    let text = "Internationalization considerations notwithstanding, extraordinarily comprehensive documentation helps.\n";
    let c = compose_paragraph(&ctx(&f, &m), &para(text, fmt.clone()), 90.0, 0).unwrap();
    let hy: Vec<&Line> = c.lines.iter().filter(|l| l.hyphenated).collect();
    assert!(!hy.is_empty(), "no hyphenated lines");
    // Max consecutive hyphenated lines (default 3).
    let mut run = 0;
    for l in &c.lines {
        run = if l.hyphenated { run + 1 } else { 0 };
        assert!(run <= 3);
    }
    // Hyphen glyph is the last glyph and the remainder starts the next line.
    let latin = f.query("Noto Sans", 400, false).unwrap();
    let hyphen_gid = f
        .face(latin)
        .unwrap()
        .ttf()
        .unwrap()
        .glyph_index('-')
        .unwrap()
        .0;
    for l in &hy {
        let last = l.runs.iter().rev().find(|r| !r.glyphs.is_empty()).unwrap();
        assert_eq!(last.glyphs.last().unwrap().glyph_id, hyphen_gid);
        assert!(text[l.end - 1..].chars().next().unwrap().is_alphabetic());
    }
    // Hyphenation off: no hyphens.
    let mut off = fmt.clone();
    off.hyphenation.enabled = false;
    let c = compose_paragraph(&ctx(&f, &m), &para(text, off), 90.0, 0).unwrap();
    assert!(c.lines.iter().all(|l| !l.hyphenated));
    // Discretionary hyphen is used even without the dictionary.
    let mut manual = fmt.clone();
    manual.hyphenation.dictionary = false;
    let t = "aaaa bbbbbbbbbb\u{ad}cccccccccc\n";
    let c = compose_paragraph(&ctx(&f, &m), &para(t, manual), 120.0, 0).unwrap();
    assert!(c.lines[0].hyphenated);
    assert_eq!(c.lines[1].start, t.find('c').unwrap());
    // Kannada hyphenation splits only between clusters.
    let kn = "ಅಂತರರಾಷ್ಟ್ರೀಯಗೊಳಿಸುವಿಕೆಯ ಪರಿಣಾಮಗಳನ್ನು ವಿಶ್ಲೇಷಿಸಲಾಗಿದೆ\n";
    let bounds = cluster_boundaries(kn);
    let c = compose_paragraph(&ctx(&f, &m), &para(kn, fmt), 80.0, 0).unwrap();
    assert!(
        c.lines.iter().any(|l| l.hyphenated),
        "no Kannada hyphenation"
    );
    for l in &c.lines {
        assert!(bounds.contains(&l.start));
    }
}

#[test]
fn tabs_align_with_leaders() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let tabs = vec![
        TabStop {
            position: 100.0,
            align: TabAlign::Left,
            leader: String::new(),
        },
        TabStop {
            position: 200.0,
            align: TabAlign::Right,
            leader: ".".into(),
        },
        TabStop {
            position: 260.0,
            align: TabAlign::Center,
            leader: String::new(),
        },
        TabStop {
            position: 340.0,
            align: TabAlign::Decimal,
            leader: String::new(),
        },
    ];
    let fmt = ParaFormat {
        tabs,
        ..ParaFormat::default()
    };
    let text = "Name\tLeft\tRight\tMid\t1234.56\n";
    let c = compose_paragraph(&ctx(&f, &m), &para(text, fmt), 400.0, 0).unwrap();
    assert_eq!(c.lines.len(), 1);
    let l = &c.lines[0];
    let run_at = |s: &str| {
        l.runs
            .iter()
            .find(|r| !r.leader && r.start == text.find(s).unwrap())
            .unwrap()
    };
    assert!((run_at("Left").x - 100.0).abs() < 1e-6);
    let right = run_at("Right");
    assert!((right.x + right.width() - 200.0).abs() < 1e-6);
    let mid = run_at("Mid");
    assert!((mid.x + mid.width() / 2.0 - 260.0).abs() < 1e-6);
    // Decimal: the '.' starts at the stop.
    let num = run_at("1234");
    let dot = text.find('.').unwrap();
    let mut pen = num.x;
    for g in &num.glyphs {
        if g.cluster == dot {
            break;
        }
        pen += g.x_advance;
    }
    assert!((pen - 340.0).abs() < 1e-6, "decimal at {pen}");
    // Leader dots fill the gap before the right tab.
    let leader = l.runs.iter().find(|r| r.leader).expect("leader run");
    assert!(leader.glyphs.len() > 5);
    assert!(leader.x >= run_at("Left").x + run_at("Left").width() - 1e-6);
    assert!(leader.x + leader.width() <= right.x + 1e-6);
    // Default stops every 36 pt.
    let c = compose_paragraph(
        &ctx(&f, &m),
        &para("a\tb\n", ParaFormat::default()),
        400.0,
        0,
    )
    .unwrap();
    let b = c.lines[0].runs.iter().find(|r| r.start == 2).unwrap();
    assert!((b.x - 36.0).abs() < 1e-6);
}

#[test]
fn leading_methods_place_baselines() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let text = "one two three four five six seven eight nine ten eleven twelve\n";
    let col = [ColumnBox {
        x: 50.0,
        y: 100.0,
        width: 60.0,
        height: 1000.0,
    }];
    // Proportional, auto leading 120 % of 12 pt = 14.4; baseline 2/3 down the slug.
    let paras = vec![para(text, ParaFormat::default())];
    let r = flow_story(&ctx(&f, &m), &paras, &col, 0, VerticalAlign::Top).unwrap();
    assert!(r.lines.len() >= 3);
    for (i, l) in r.lines.iter().enumerate() {
        let want = 100.0 + 14.4 * i as f64 + 9.6;
        assert!(
            (l.baseline - want).abs() < 1e-9,
            "line {i}: {} vs {want}",
            l.baseline
        );
        assert!(l
            .line
            .runs
            .iter()
            .all(|r| (r.baseline - l.baseline).abs() < 1e-9));
        assert!(l.line.x >= 50.0);
    }
    // Fixed leading, baseline method: baseline at the slug bottom.
    let cf = CharFormat {
        leading: Leading::Fixed(20.0),
        ..CharFormat::default()
    };
    let pf = ParaFormat {
        leading_method: LeadingMethod::Baseline,
        ..ParaFormat::default()
    };
    let r = flow_story(
        &ctx(&f, &m),
        &[Paragraph::new(0, text, pf, cf.clone())],
        &col,
        0,
        VerticalAlign::Top,
    )
    .unwrap();
    for (i, l) in r.lines.iter().enumerate() {
        assert!((l.baseline - (100.0 + 20.0 * (i + 1) as f64)).abs() < 1e-9);
    }
    // Top of caps: first baseline at the ascent.
    let pf = ParaFormat {
        leading_method: LeadingMethod::TopOfCaps,
        ..ParaFormat::default()
    };
    let r = flow_story(
        &ctx(&f, &m),
        &[Paragraph::new(0, text, pf, cf)],
        &col,
        0,
        VerticalAlign::Top,
    )
    .unwrap();
    let asc = r.lines[0].line.ascent;
    assert!((r.lines[0].baseline - (100.0 + asc)).abs() < 1e-9);
    assert!((r.lines[1].baseline - (120.0 + asc)).abs() < 1e-9);
}

fn story(n: usize) -> (String, Vec<Paragraph>) {
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!("Paragraph {i} has several words so that it wraps across a few lines in a narrow column.\n"));
    }
    let fmt = ParaFormat {
        space_after: 6.0,
        ..ParaFormat::default()
    };
    let paras = Paragraph::split_story(&text, &fmt, &CharFormat::default());
    (text, paras)
}

#[test]
fn flow_three_columns_reports_overset() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let (text, paras) = story(12);
    let cols: Vec<ColumnBox> = (0..3)
        .map(|i| ColumnBox {
            x: 36.0 + i as f64 * 110.0,
            y: 72.0,
            width: 100.0,
            height: 144.0,
        })
        .collect();
    let c = ctx(&f, &m);
    let r = flow_story(&c, &paras, &cols, 0, VerticalAlign::Top).unwrap();
    let over = r
        .overset_from
        .expect("story must overset three short columns");
    assert_eq!(r.column_ends.len(), 3);
    assert_eq!(*r.column_ends.last().unwrap(), over);
    assert_eq!(r.end_offset, over);
    assert!(over < text.len() && text.is_char_boundary(over));
    // Columns fill in order, each within its box, lines tile the text.
    let mut prev_col = 0;
    for l in &r.lines {
        assert!(l.column >= prev_col);
        prev_col = l.column;
        let cb = cols[l.column];
        assert!(l.top >= cb.y - 1e-9 && l.top + l.line.leading <= cb.y + cb.height + 1e-6);
    }
    assert_eq!(prev_col, 2);
    assert_eq!(r.lines[0].line.start, 0);
    for w in r.lines.windows(2) {
        assert_eq!(w[0].line.end, w[1].line.start);
    }
    assert_eq!(r.lines.last().unwrap().line.end, over);
    // The next line would not have fitted in the last column.
    let in_last: Vec<_> = r.lines.iter().filter(|l| l.column == 2).collect();
    let last = in_last.last().unwrap();
    assert!(
        last.top + last.line.leading + 14.4 + 6.0 > 72.0 + 144.0 - 1e-9
            || last.line.last_in_paragraph
    );

    // A threaded block continues exactly at the overset offset; all text
    // placed across both equals the text placed in one tall column.
    let more = [ColumnBox {
        x: 36.0,
        y: 400.0,
        width: 100.0,
        height: 2000.0,
    }];
    let r2 = flow_story(&c, &paras, &more, over, VerticalAlign::Top).unwrap();
    assert_eq!(r2.lines[0].line.start, over);
    assert_eq!(r2.overset_from, None);
    assert_eq!(r2.end_offset, text.len());
    // Starting mid-paragraph has no space before.
    assert!((r2.lines[0].top - 400.0).abs() < 1e-9);

    // Everything fits in one tall column.
    let tall = [ColumnBox {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 5000.0,
    }];
    let all = flow_story(&c, &paras, &tall, 0, VerticalAlign::Top).unwrap();
    assert_eq!(all.overset_from, None);
    assert_eq!(all.end_offset, text.len());
}

#[test]
fn vertical_alignment_and_keep_together() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let c = ctx(&f, &m);
    let paras = vec![para("short\n", ParaFormat::default())];
    let col = [ColumnBox {
        x: 0.0,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    }];
    let r = flow_story(&c, &paras, &col, 0, VerticalAlign::Bottom).unwrap();
    assert!((r.lines[0].top + r.lines[0].line.leading - 100.0).abs() < 1e-9);
    let r = flow_story(&c, &paras, &col, 0, VerticalAlign::Center).unwrap();
    assert!((r.lines[0].top - (100.0 - 14.4) / 2.0).abs() < 1e-9);

    // Keep-together moves a paragraph that does not fit to the next column.
    let kt = ParaFormat {
        keep_together: true,
        ..ParaFormat::default()
    };
    let first = "one two three four five six seven\n";
    let second = "alpha beta gamma delta epsilon zeta eta theta\n";
    let paras = vec![
        para(first, ParaFormat::default()),
        Paragraph::new(first.len(), second, kt, CharFormat::default()),
    ];
    let cols = [
        ColumnBox {
            x: 0.0,
            y: 0.0,
            width: 60.0,
            height: 80.0,
        },
        ColumnBox {
            x: 100.0,
            y: 0.0,
            width: 60.0,
            height: 200.0,
        },
    ];
    let r = flow_story(&c, &paras, &cols, 0, VerticalAlign::Top).unwrap();
    assert!(r
        .lines
        .iter()
        .filter(|l| l.paragraph == 1)
        .all(|l| l.column == 1));
    assert_eq!(r.column_ends[0], first.len());
}

#[test]
fn character_effects() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let c = ctx(&f, &m);
    let w = |cf: CharFormat, t: &str| {
        let p = Paragraph::new(0, t, ParaFormat::default(), cf);
        compose_paragraph(&c, &p, 1000.0, 0)
            .unwrap()
            .lines
            .remove(0)
    };
    let base = w(CharFormat::default(), "Tracking");
    let loose = w(
        CharFormat {
            tracking: puta_core::document::Tracking::Custom(100.0),
            ..CharFormat::default()
        },
        "Tracking",
    );
    // 8 clusters, letter space after each of them (incl. the last).
    assert!(
        (loose.width - base.width - 8.0 * 1.2).abs() < 1e-6,
        "{} {}",
        loose.width,
        base.width
    );
    let wide = w(
        CharFormat {
            horizontal_scale: 150.0,
            ..CharFormat::default()
        },
        "Tracking",
    );
    assert!((wide.width - base.width * 1.5).abs() < 1e-6);
    let sup = w(
        CharFormat {
            position: puta_core::document::Position::Superscript,
            ..CharFormat::default()
        },
        "x",
    );
    assert!(sup.runs[0].baseline < -3.9 && sup.runs[0].size < 12.0);
    let shift = w(
        CharFormat {
            baseline_shift: 3.0,
            ..CharFormat::default()
        },
        "x",
    );
    assert!((shift.runs[0].baseline + 3.0).abs() < 1e-9);
    let caps = w(
        CharFormat {
            case: puta_core::document::Case::AllCaps,
            ..CharFormat::default()
        },
        "caps",
    );
    assert!(caps.width > w(CharFormat::default(), "caps").width);
    let sc = w(
        CharFormat {
            case: puta_core::document::Case::SmallCaps,
            ..CharFormat::default()
        },
        "Small",
    );
    assert_eq!(sc.runs.len(), 2);
    assert!(sc.runs[1].size < sc.runs[0].size);
    // Page-number marker is replaced and mapped to its offset.
    let pn = w(CharFormat::default(), "p\u{18}");
    assert_eq!(glyph_count(&pn), 2);
    // Glyph outlines come back in points.
    let r = &base.runs[0];
    let o = f
        .glyph_outline(r.font_id, r.glyphs[0].glyph_id, 12.0)
        .unwrap();
    assert!(!o.is_empty());
}

#[test]
fn forced_break_drop_cap_and_rules_and_hit_testing() {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let c = ctx(&f, &m);
    let text = "first\u{2028}second line\n";
    let fmt = ParaFormat {
        alignment: Alignment::Justify,
        ..ParaFormat::default()
    };
    let cp = compose_paragraph(&c, &para(text, fmt), 300.0, 0).unwrap();
    assert_eq!(cp.lines.len(), 2);
    assert!(!cp.lines[0].justified);
    assert_eq!(cp.lines[1].start, text.find("second").unwrap());

    let dc = ParaFormat {
        drop_cap: Some(puta_core::document::DropCap { lines: 3, chars: 1 }),
        rule_below: Some(puta_core::document::ParaRule {
            width: 1.0,
            style: Default::default(),
            color: puta_core::document::Color::BLACK,
            tint: 100.0,
            width_of_column: true,
            left_indent: 0.0,
            right_indent: 0.0,
            offset: Some(4.0),
        }),
        ..ParaFormat::default()
    };
    let body = "Once upon a time there was a long paragraph that needs several lines to show a drop cap.\n";
    let cp = compose_paragraph(&c, &para(body, dc), 150.0, 0).unwrap();
    let cap = &cp.lines[0].runs[0];
    assert!(cap.size > 30.0 && (cap.baseline - 28.8).abs() < 1e-9);
    assert!(cp.lines[1].x > 10.0 && cp.lines[2].x > 10.0 && cp.lines[3].x == 0.0);
    let rb = cp.rule_below.unwrap();
    assert_eq!((rb.x0, rb.x1, rb.y), (0.0, 150.0, 4.0));

    let l = &compose_paragraph(&c, &para("hello world\n", ParaFormat::default()), 300.0, 0)
        .unwrap()
        .lines[0];
    let x = l.x_for_offset(6);
    assert!(x > 0.0);
    assert_eq!(l.offset_for_x(x + 0.1), 6);
    assert_eq!(l.offset_for_x(-5.0), 0);
}
