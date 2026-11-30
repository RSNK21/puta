//! Human-readable listing of a publication's header, record table and
//! decoded records, for tests and the CLI.

use crate::bytes::Rd;
use crate::records::{rt, schema_for, shape, text as trec};
use crate::table::{elements, RecordTable};
use crate::{header, payload, read_bytes, Result, ShapeKind};
use std::fmt::Write;

/// Dumps `data` (a whole .pm*/.p65/.pmd file). Errors only if the file is
/// not PageMaker at all.
pub fn dump(data: &[u8]) -> Result<String> {
    let mut o = String::new();
    let pl = payload(data)?;
    let p = &pl.data;
    let _ = writeln!(
        o,
        "container: {:?}, payload {} bytes",
        pl.container,
        p.len()
    );
    let h = match header::parse(p) {
        Ok(h) => h,
        Err(e) => {
            let _ = writeln!(o, "header: {e}");
            return Ok(o);
        }
    };
    let _ = writeln!(
        o,
        "header: {:?}, version byte {:#04x}, word {:#06x}, marker {}, -> {}",
        h.byte_order,
        h.version_byte,
        h.version_word,
        h.platform_marker
            .map_or("-".into(), |m| String::from_utf8_lossy(&m).into_owned()),
        h.version.map_or("unknown", |v| v.label())
    );
    let _ = writeln!(o, "table: {} entries at {:#x}", h.toc_count, h.toc_offset);
    let Some(version) = h.version else {
        return Ok(o);
    };
    let s = schema_for(version);
    let t = RecordTable::walk(p, h.byte_order, h.toc_offset as usize, h.toc_count as usize);
    for e in &t.entries {
        let _ = writeln!(
            o,
            "  {:indent$}{} @{:#07x} type {:#04x} {:<18} count {:>6} off {:#08x} sub {:#04x} seq {}",
            "",
            if e.grouped { "frag " } else { "entry" },
            e.at,
            e.rtype,
            rt::name(if e.grouped { e.subtype } else { e.rtype }),
            e.count,
            e.offset,
            e.subtype,
            e.seq.map_or("-".into(), |q| q.to_string()),
            indent = e.depth * 2
        );
    }
    for w in &t.warnings {
        let _ = writeln!(o, "  warning: {w}");
    }
    let _ = writeln!(o, "arrays: {}", t.arrays.len());
    for a in &t.arrays {
        let _ = writeln!(
            o,
            "  seq {:>3} type {:#04x} {:<18} count {:>6} off {:#08x} elem {}",
            a.seq,
            a.rtype,
            rt::name(a.rtype),
            a.count,
            a.offset,
            s.size_of(a.rtype).map_or("?".into(), |n| n.to_string())
        );
    }
    let rd = |b| Rd::new(b, h.byte_order);
    let _ = writeln!(o, "records:");
    for seq in t.seqs_of_type(rt::SHAPES) {
        for (i, e) in elements(p, &t, seq, rt::SHAPES, s.shape, false)
            .iter()
            .enumerate()
        {
            let r = shape::shape(rd(e), &s);
            let _ = writeln!(
                o,
                "  shape seq {seq} #{i}: kind {:#04x} id {} bbox ({},{})-({},{}) xform {:?}",
                r.kind, r.id, r.bbox.left, r.bbox.top, r.bbox.right, r.bbox.bottom, r.xform_id
            );
        }
    }
    for seq in t.seqs_of_type(rt::XFORM) {
        for e in elements(p, &t, seq, rt::XFORM, s.xform, false) {
            let x = shape::xform(rd(e));
            let _ = writeln!(
                o,
                "  xform id {} rot {} skew {} frame ({},{})-({},{}) pivot {:?}",
                x.id,
                x.rotation,
                x.skew,
                x.frame.left,
                x.frame.top,
                x.frame.right,
                x.frame.bottom,
                x.pivot
            );
        }
    }
    for seq in t.seqs_of_type(rt::TEXT_BLOCK) {
        for e in elements(p, &t, seq, rt::TEXT_BLOCK, s.text_block, false) {
            let b = trec::text_block(rd(e));
            let _ = writeln!(
                o,
                "  text block id {}: frames {} lines {} text {} chars {} paras {} tabs {}",
                b.id, b.frames_seq, b.lines_seq, b.text_seq, b.chars_seq, b.paras_seq, b.tabs_seq
            );
        }
    }

    let doc = read_bytes(data)?;
    let _ = writeln!(o, "document: {}", doc.version.label());
    if let Some(ps) = &doc.page_setup {
        let _ = writeln!(
            o,
            "  page {} x {} pt, {} page(s) from {}, unit {:?}, margins {:?}",
            ps.width, ps.height, ps.page_count, ps.start_page, ps.unit, ps.right_page_margins
        );
    }
    let _ = writeln!(
        o,
        "  fonts {}: {}",
        doc.fonts.len(),
        doc.fonts
            .iter()
            .take(5)
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        o,
        "  colours: {}",
        doc.colours
            .iter()
            .map(|c| format!(
                "{} {:?} #{:02x}{:02x}{:02x}",
                c.name, c.model, c.rgb[0], c.rgb[1], c.rgb[2]
            ))
            .collect::<Vec<_>>()
            .join("; ")
    );
    let _ = writeln!(
        o,
        "  styles: {}",
        doc.styles
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    for m in &doc.masters {
        let _ = writeln!(
            o,
            "  master {} {:?}: {} shapes",
            m.id,
            m.name,
            m.shapes.len()
        );
    }
    for pg in &doc.pages {
        let _ = writeln!(
            o,
            "  page {} ({:?}): {} shapes",
            pg.number,
            pg.side,
            pg.shapes.len()
        );
        for sh in &pg.shapes {
            let kind = match &sh.kind {
                ShapeKind::TextFrame { story, .. } => format!("text frame story {story:?}"),
                ShapeKind::Polygon { points, closed } => {
                    format!("polygon {} points closed {closed}", points.len())
                }
                k => format!("{k:?}"),
            };
            let b = sh.bounds;
            let _ = writeln!(
                o,
                "    #{} {kind} ({:.2},{:.2})-({:.2},{:.2}) rot {:?} stroke {:?} fill {:?}",
                sh.id,
                b.left,
                b.top,
                b.right,
                b.bottom,
                sh.transform.map(|t| t.rotation),
                sh.stroke.map(|s| (s.width, s.colour)),
                sh.fill.map(|f| (f.kind, f.colour, f.tint))
            );
        }
    }
    for st in &doc.stories {
        let _ = writeln!(o, "  story {}: {:?}", st.id, st.text);
        for r in &st.char_runs {
            let _ = writeln!(
                o,
                "    run {}+{} {:?} {}pt colour {} {:?}",
                r.start, r.len, r.font_name, r.size, r.colour, r.style
            );
        }
    }
    for w in &doc.warnings {
        let _ = writeln!(o, "  warning: {w}");
    }
    Ok(o)
}
