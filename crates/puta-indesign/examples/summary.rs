//! Print a summary of IDML/INDD/INDT/INX files:
//! `cargo run -p puta-indesign --example summary -- <files…>`

use puta_indesign::idml::{Document, StyleKind};
use puta_indesign::{probe, read_idml, read_indd, read_inx, FileKind, Source};

fn summarize(d: &Document) {
    println!("  DOMVersion      {:?}", d.dom_version());
    println!(
        "  spreads/masters {}/{}  pages {}",
        d.spreads.len(),
        d.master_spreads.len(),
        d.page_count()
    );
    for p in d.pages() {
        println!(
            "    page {:>3} {:?}x{:?} master {:?} margins {:?}",
            p.name,
            p.width().map(|w| (w * 100.0).round() / 100.0),
            p.height().map(|h| (h * 100.0).round() / 100.0),
            p.applied_master,
            p.margins.map(|m| (m.top, m.column_count))
        );
    }
    let guides: usize = d
        .spreads
        .iter()
        .chain(&d.master_spreads)
        .map(|s| s.guides().count())
        .sum();
    println!("  guides {guides}  text frames {}", d.text_frames().len());
    println!(
        "  layers {:?}",
        d.layers().map(|l| l.name.as_str()).collect::<Vec<_>>()
    );
    println!(
        "  paragraph styles {:?}",
        d.styles
            .of_kind(StyleKind::Paragraph)
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
    );
    println!(
        "  swatches {:?}",
        d.graphic
            .swatches()
            .iter()
            .map(|s| s.name.clone())
            .collect::<Vec<_>>()
    );
    println!("  fonts {}", d.fonts.fonts().count());
    for s in &d.stories {
        let t = s.text();
        let short: String = t.chars().take(60).collect();
        println!(
            "  story {} frames {} chars {} {:?}",
            s.self_id,
            d.story_frames(&s.self_id).len(),
            t.chars().count(),
            short
        );
    }
}

fn main() {
    for a in std::env::args().skip(1) {
        println!("== {a}");
        let kind = match probe(&a) {
            Ok(k) => k,
            Err(e) => {
                println!("  error: {e}");
                continue;
            }
        };
        println!("  kind {kind:?}");
        match kind {
            FileKind::Idml => match read_idml(&a) {
                Ok(d) => summarize(&d),
                Err(e) => println!("  error: {e}"),
            },
            FileKind::Indd | FileKind::Indt => match read_indd(&a) {
                Ok(d) => {
                    if let Source::Indd {
                        version,
                        endianness,
                        info,
                        warnings,
                    } = &d.source
                    {
                        println!(
                            "  version {version} ({}) {endianness:?} xmp creator {:?} fonts {} swatches {} thumbs {} warnings {}",
                            version.product_name(),
                            info.xmp.creator_tool,
                            info.xmp.fonts.len(),
                            info.xmp.swatches.len(),
                            info.xmp.thumbnails.len(),
                            warnings.len()
                        );
                    }
                    summarize(&d.document)
                }
                Err(e) => println!("  error: {e}"),
            },
            FileKind::Inx => match read_inx(&a) {
                Ok(d) => println!("  INX {:?} pages {} stories {}", d.dom_version, d.page_count, d.stories.len()),
                Err(e) => println!("  error: {e}"),
            },
            FileKind::Unknown => {}
        }
    }
}
