//! Raster and PDF tests on the bundled Noto fonts (see puta-text/testfonts/OFL.txt).

use std::process::Command;
use std::sync::Arc;

use puta_core::document::{
    Affine, CharFormat, Color, ColorId, ColorKind, ColorValue, ParaFormat, Rect, StrokeStyle,
};
use puta_render::text::run_to_items;
use puta_render::*;
use puta_text::{compose_paragraph, FontMap, FontSystem, LayoutContext, Paragraph};

const TEXT: &str = "ಕನ್ನಡ ಭಾಷೆ";

fn fonts() -> FontSystem {
    let mut f = FontSystem::new();
    f.load_fonts_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../puta-text/testfonts"
    ));
    f
}

fn kannada_items(baseline: f64, size: f64) -> Vec<DisplayItem> {
    let f = fonts();
    let m = FontMap::new("Noto Sans");
    let ctx = LayoutContext::new(&f, &m);
    let cf = CharFormat {
        size,
        ..CharFormat::default()
    };
    let p = Paragraph::new(0, TEXT, ParaFormat::default(), cf);
    let c = compose_paragraph(&ctx, &p, 400.0, 0).expect("compose");
    let resolve = |_: ColorId, tint: f64| Paint::Cmyk {
        c: 0.0,
        m: 0.0,
        y: 0.0,
        k: 1.0,
        tint: tint / 100.0,
    };
    let mut out = Vec::new();
    for line in &c.lines {
        for run in &line.runs {
            out.extend(run_to_items(&f, run, 10.0, baseline, TEXT, 0, &resolve).expect("items"));
        }
    }
    assert!(!out.is_empty());
    out
}

fn blue_image() -> Arc<ImageData> {
    let px: Vec<u8> = (0..16 * 16).flat_map(|_| [0u8, 0, 255, 255]).collect();
    Arc::new(ImageData {
        width: 16,
        height: 16,
        source: ImageSource::Rgba8(px),
    })
}

fn rgb(p: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 3] {
    let c = p.pixel(x, y).expect("pixel");
    [c.red(), c.green(), c.blue()]
}

#[test]
fn raster_samples() {
    let mut page = DisplayList::new(200.0, 120.0);
    page.items.push(DisplayItem::Path {
        path: PathCmd::rect(10.0, 10.0, 40.0, 30.0),
        fill: Some(Paint::Rgb {
            r: 1.0,
            g: 0.0,
            b: 0.0,
        }),
        stroke: None,
    });
    page.items.push(DisplayItem::Path {
        path: vec![PathCmd::MoveTo(10.0, 60.0), PathCmd::LineTo(190.0, 60.0)],
        fill: None,
        stroke: Some(PathStroke {
            width: 2.0,
            style: StrokeStyle::Dashed,
            paint: Paint::Rgb {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            },
        }),
    });
    // 20x20 pt image rotated 45° about its centre (150, 30).
    let t = Affine::scale(20.0, 20.0)
        .then(&Affine::translate(-10.0, -10.0))
        .then(&Affine::rotate_deg(45.0))
        .then(&Affine::translate(150.0, 30.0));
    page.items.push(DisplayItem::Image(ImageItem {
        data: blue_image(),
        transform: t,
        clip: None,
        dpi: None,
    }));
    page.items.extend(kannada_items(100.0, 24.0));

    let pm = render_to_pixmap(&page, 2.0, None).expect("render");
    assert_eq!((pm.width(), pm.height()), (400, 240));
    assert_eq!(rgb(&pm, 60, 50), [255, 0, 0], "rect fill");
    assert_eq!(rgb(&pm, 200, 200), [255, 255, 255], "paper");
    assert_eq!(rgb(&pm, 300, 60), [0, 0, 255], "rotated image centre");
    // A corner of the unrotated square lies outside the rotated diamond.
    assert_eq!(rgb(&pm, 300 - 26, 60 - 26), [255, 255, 255], "rotation");
    let row: Vec<bool> = (30..380).map(|x| rgb(&pm, x, 120)[0] < 64).collect();
    assert!(row.iter().any(|d| *d) && row.iter().any(|d| !*d), "dashes");
    let ink = (20..300)
        .flat_map(|x| (130..220).map(move |y| (x, y)))
        .filter(|(x, y)| rgb(&pm, *x, *y)[0] < 100)
        .count();
    assert!(ink > 100, "kannada glyph pixels: {ink}");

    // Viewport crop gives the same pixels as the full render.
    let vp = render_to_pixmap(
        &page,
        2.0,
        Some(Rect {
            x: 0.0,
            y: 0.0,
            width: 50.0,
            height: 40.0,
        }),
    )
    .expect("viewport");
    assert_eq!((vp.width(), vp.height()), (100, 80));
    assert_eq!(rgb(&vp, 60, 50), [255, 0, 0]);
}

#[test]
fn group_opacity_and_clip() {
    let mut page = DisplayList::new(40.0, 40.0);
    page.items.push(DisplayItem::Group(GroupItem {
        items: vec![DisplayItem::Path {
            path: PathCmd::rect(0.0, 0.0, 40.0, 40.0),
            fill: Some(Paint::Rgb {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            }),
            stroke: None,
        }],
        transform: Affine::IDENTITY,
        opacity: 0.5,
        clip: Some(PathCmd::rect(0.0, 0.0, 20.0, 40.0)),
    }));
    let pm = render_to_pixmap(&page, 1.0, None).expect("render");
    let [r, ..] = rgb(&pm, 10, 10);
    assert!((120..136).contains(&r), "half black: {r}");
    assert_eq!(rgb(&pm, 30, 10), [255, 255, 255], "clipped");
}

#[test]
fn cmyk_and_spot_paint() {
    let p = Paint::Cmyk {
        c: 0.0,
        m: 0.0,
        y: 0.0,
        k: 1.0,
        tint: 1.0,
    };
    assert_eq!(p.to_rgb(), [0.0, 0.0, 0.0]);
    let spot = Color {
        id: ColorId(9),
        name: "PANTONE 185 C".into(),
        kind: ColorKind::Spot,
        value: ColorValue::Cmyk {
            c: 0.0,
            m: 0.9,
            y: 0.7,
            k: 0.0,
        },
        overprint: false,
        library: None,
    };
    assert!(matches!(Paint::from_color(&spot, 50.0), Paint::Spot { tint, .. } if tint == 0.5));
}

fn simple_page(items: Vec<DisplayItem>) -> DisplayList {
    let mut p = DisplayList::new(200.0, 120.0);
    p.items = items;
    p
}

fn bytes_contain(hay: &[u8], needle: &str) -> bool {
    String::from_utf8_lossy(hay).contains(needle)
}

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok()
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("puta-render-{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("tmpdir");
    d.join(name)
}

fn qpdf_check(bytes: &[u8], name: &str) -> bool {
    if !have("qpdf") {
        eprintln!("qpdf not available, skipping");
        return false;
    }
    let path = tmp(name);
    std::fs::write(&path, bytes).expect("write");
    let out = Command::new("qpdf")
        .arg("--check")
        .arg(&path)
        .output()
        .expect("qpdf");
    assert!(
        out.status.success(),
        "qpdf --check failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

#[test]
fn cmyk_fill_emits_k_operator() {
    let page = simple_page(vec![DisplayItem::Path {
        path: PathCmd::rect(0.0, 0.0, 10.0, 10.0),
        fill: Some(Paint::Cmyk {
            c: 0.5,
            m: 0.25,
            y: 0.0,
            k: 0.0,
            tint: 1.0,
        }),
        stroke: None,
    }]);
    let opts = PdfOptions {
        compress: false,
        ..PdfOptions::default()
    };
    let pdf = write_pdf(&[page], &opts).expect("pdf");
    assert!(bytes_contain(&pdf, "0.5 0.25 0 0 k\n"), "k operator");
    qpdf_check(&pdf, "cmyk.pdf");
}

#[test]
fn two_page_kannada_pdf() {
    let page = |baseline| simple_page(kannada_items(baseline, 24.0));
    let pages = [page(50.0), page(90.0)];
    let src_len = std::fs::metadata(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../puta-text/testfonts/NotoSansKannada-Regular.ttf"
    ))
    .expect("font")
    .len() as usize;

    // Uncompressed: inspect structures directly.
    let raw = write_pdf(
        &pages,
        &PdfOptions {
            compress: false,
            title: Some("ಪುಟ".into()),
            author: Some("Puta".into()),
            ..PdfOptions::default()
        },
    )
    .expect("pdf");
    let text = String::from_utf8_lossy(&raw).into_owned();
    // Embedded Kannada subset is far smaller than the source font.
    let l1: Vec<usize> = text
        .match_indices("/Length1 ")
        .filter_map(|(i, _)| {
            text[i + 9..]
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .collect();
    assert!(!l1.is_empty(), "no embedded TrueType font");
    assert!(l1.iter().all(|n| *n < src_len / 2), "{l1:?} vs {src_len}");
    // ToUnicode: ka (0C95) and the multi-code-point conjunct na+virama+na.
    assert!(text.contains("<0C95>"), "ka missing from ToUnicode");
    assert!(
        text.contains("0CA80CCD0CA8") || text.contains("0C950CCD"),
        "conjunct mapping missing"
    );
    assert!(text.contains("/Type /Pages") || text.contains("/Type/Pages"));
    assert_eq!(
        text.matches("/Type /Page\n").count() + text.matches("/Type/Page\n").count(),
        2
    );

    // Compressed output is valid and smaller.
    let packed = write_pdf(&pages, &PdfOptions::default()).expect("pdf");
    assert!(packed.len() < raw.len());
    assert!(packed.len() < src_len, "{} vs {src_len}", packed.len());
    let ran = qpdf_check(&raw, "kn-raw.pdf") & qpdf_check(&packed, "kn-packed.pdf");
    println!("qpdf ran: {ran}");

    // Full embedding keeps the whole font.
    let full = write_pdf(
        &pages[..1],
        &PdfOptions {
            subset_fonts: false,
            ..PdfOptions::default()
        },
    )
    .expect("pdf");
    assert!(full.len() > src_len / 3);
    qpdf_check(&full, "kn-full.pdf");

    if qpdf_check(&packed, "kn-render.pdf") && have("pdftoppm") {
        let pdf_path = tmp("kn-render.pdf");
        let prefix = tmp("kn-render");
        let st = Command::new("pdftoppm")
            .args(["-r", "72", "-png", "-f", "1", "-l", "1"])
            .arg(&pdf_path)
            .arg(&prefix)
            .status()
            .expect("pdftoppm");
        assert!(st.success());
        let png = std::fs::read_dir(prefix.parent().expect("dir"))
            .expect("ls")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("kn-render-") && n.ends_with(".png"))
            })
            .expect("png output");
        let img = image::open(png).expect("png").to_rgb8();
        assert_eq!((img.width(), img.height()), (200, 120));
        let dark = img.pixels().filter(|p| p.0[0] < 100).count();
        assert!(dark > 100, "text rendered by poppler: {dark}");
    }
}

#[test]
fn mixed_content_pdf_is_valid() {
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode(&[200u8; 8 * 8 * 3], 8, 8, image::ExtendedColorType::Rgb8)
        .expect("jpeg");
    let rgba: Vec<u8> = (0..8 * 8)
        .flat_map(|i| [255u8, 0, 0, (i * 4) as u8])
        .collect();
    let t = Affine::scale(40.0, 40.0).then(&Affine::translate(20.0, 20.0));
    let mut items = vec![
        DisplayItem::Image(ImageItem {
            data: Arc::new(ImageData {
                width: 8,
                height: 8,
                source: ImageSource::Jpeg(jpeg),
            }),
            transform: t,
            clip: Some(PathCmd::rect(0.0, 0.0, 200.0, 120.0)),
            dpi: None,
        }),
        DisplayItem::Image(ImageItem {
            data: Arc::new(ImageData {
                width: 8,
                height: 8,
                source: ImageSource::Rgba8(rgba),
            }),
            transform: t.then(&Affine::translate(60.0, 0.0)),
            clip: None,
            dpi: Some(36.0),
        }),
        DisplayItem::Group(GroupItem {
            items: vec![DisplayItem::Path {
                path: PathCmd::rect(0.0, 0.0, 30.0, 30.0),
                fill: Some(Paint::Spot {
                    name: "PANTONE 185 C".into(),
                    alt: [0.0, 0.9, 0.7, 0.0],
                    tint: 0.5,
                }),
                stroke: Some(PathStroke {
                    width: 6.0,
                    style: StrokeStyle::Triple,
                    paint: Paint::BLACK,
                }),
            }],
            transform: Affine::translate(120.0, 60.0),
            opacity: 0.5,
            clip: None,
        }),
    ];
    items.extend(kannada_items(110.0, 12.0));
    let pdf = write_pdf(
        &[simple_page(items)],
        &PdfOptions {
            boxes: PageBoxes {
                bleed: 9.0,
                slug: 9.0,
            },
            ..PdfOptions::default()
        },
    )
    .expect("pdf");
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/DCTDecode") && text.contains("/Separation"));
    assert!(text.contains("/TrimBox") && text.contains("/BleedBox"));
    qpdf_check(&pdf, "mixed.pdf");
}
