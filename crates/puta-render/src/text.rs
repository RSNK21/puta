//! Conversion of `puta-text` composition output into display items.

use puta_core::document::ColorId;
use puta_text::{FontSystem, GlyphRun, Line, PlacedLine, ShapedGlyph};

use crate::display::{DisplayItem, FontData, GlyphCluster, GlyphItem, Paint, PathCmd, PlacedGlyph};
use crate::error::RenderError;

/// Slant of synthetic italic (12°).
const ITALIC_SKEW: f64 = 0.2126;

/// Resolves a swatch id and tint percentage to a paint.
pub type ColorResolver<'a> = &'a dyn Fn(ColorId, f64) -> Paint;

/// Items for already page-positioned lines (e.g. from `flow_story`).
///
/// `text` is the story text and `text_base` the story offset of `text[0]`,
/// used to recover the source characters of each glyph cluster.
pub fn placed_lines_to_items(
    fonts: &FontSystem,
    lines: &[PlacedLine],
    text: &str,
    text_base: usize,
    colors: ColorResolver<'_>,
) -> Result<Vec<DisplayItem>, RenderError> {
    let mut out = Vec::new();
    for l in lines {
        out.extend(line_to_items(
            fonts, &l.line, 0.0, 0.0, text, text_base, colors,
        )?);
    }
    Ok(out)
}

/// Items for one line; `dx`/`dy` are added to each run's pen x and baseline.
pub fn line_to_items(
    fonts: &FontSystem,
    line: &Line,
    dx: f64,
    dy: f64,
    text: &str,
    text_base: usize,
    colors: ColorResolver<'_>,
) -> Result<Vec<DisplayItem>, RenderError> {
    let mut out = Vec::new();
    for run in &line.runs {
        out.extend(run_to_items(fonts, run, dx, dy, text, text_base, colors)?);
    }
    Ok(out)
}

/// Items for one glyph run: the glyphs plus underline/strikethrough rules.
pub fn run_to_items(
    fonts: &FontSystem,
    run: &GlyphRun,
    dx: f64,
    dy: f64,
    text: &str,
    text_base: usize,
    colors: ColorResolver<'_>,
) -> Result<Vec<DisplayItem>, RenderError> {
    if run.glyphs.is_empty() {
        return Ok(Vec::new());
    }
    let (bytes, index) = fonts
        .face_bytes(run.font_id)
        .map_err(|e| RenderError::Font(e.to_string()))?;
    let paint = if run.reverse {
        Paint::Rgb {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        }
    } else {
        colors(run.color, run.tint)
    };
    let baseline = run.baseline + dy;
    let mut pen = run.x + dx;
    let mut glyphs = Vec::with_capacity(run.glyphs.len());
    for g in &run.glyphs {
        glyphs.push(PlacedGlyph {
            id: g.glyph_id,
            x: pen + g.x_offset,
            y: baseline + g.y_offset,
        });
        pen += g.x_advance;
    }
    let clusters = build_clusters(&run.glyphs, text, text_base, run.end);
    let mut out = vec![DisplayItem::Glyphs(GlyphItem {
        font: FontData { bytes, index },
        size: run.size,
        paint: paint.clone(),
        glyphs,
        clusters,
        scale_x: if run.scale_x > 0.0 { run.scale_x } else { 1.0 },
        skew: if run.synthetic_italic {
            ITALIC_SKEW
        } else {
            0.0
        },
    })];
    let width = pen - (run.x + dx);
    let thickness = (run.size * 0.05).max(0.25);
    for (on, y) in [
        (run.underline, baseline + run.size * 0.12),
        (run.strikethrough, baseline - run.size * 0.3),
    ] {
        if on {
            out.push(DisplayItem::Path {
                path: PathCmd::rect(run.x + dx, y - thickness / 2.0, width, thickness),
                fill: Some(paint.clone()),
                stroke: None,
            });
        }
    }
    Ok(out)
}

/// Group consecutive glyphs of one source cluster and attach the source text.
/// Clusters outside `text` or off a char boundary are skipped.
fn build_clusters(
    glyphs: &[ShapedGlyph],
    text: &str,
    base: usize,
    run_end: usize,
) -> Vec<GlyphCluster> {
    let mut starts: Vec<usize> = glyphs.iter().map(|g| g.cluster).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut out = Vec::new();
    let mut i = 0;
    while i < glyphs.len() {
        let c = glyphs[i].cluster;
        let mut j = i + 1;
        while j < glyphs.len() && glyphs[j].cluster == c {
            j += 1;
        }
        let next = starts
            .iter()
            .copied()
            .find(|s| *s > c)
            .unwrap_or_else(|| run_end.max(c));
        let slice = c
            .checked_sub(base)
            .zip(next.checked_sub(base))
            .and_then(|(a, b)| text.get(a..b));
        if let Some(s) = slice.filter(|s| !s.is_empty()) {
            out.push(GlyphCluster {
                glyphs: i..j,
                text: s.to_owned(),
            });
        }
        i = j;
    }
    out
}
