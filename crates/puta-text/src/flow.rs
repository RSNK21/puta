//! Flowing composed paragraphs into a sequence of column boxes (the columns
//! of one or more threaded text blocks).

use puta_core::document::ParaRule;

use crate::compose::{compose_paragraph, Line};
use crate::input::{LayoutContext, Paragraph};
use crate::TextError;

const EPS: f64 = 1e-6;

/// A column to fill, in page coordinates (points, y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnBox {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width (the measure before paragraph indents).
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// Vertical alignment of lines inside each column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerticalAlign {
    /// Lines start at the top.
    #[default]
    Top,
    /// Lines are centred.
    Center,
    /// Lines end at the bottom.
    Bottom,
    /// Extra space is spread between lines.
    Justify,
}

/// A line placed in a column; its runs, objects and `x` are in page
/// coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLine {
    /// Column index.
    pub column: usize,
    /// Index of the paragraph in the input slice.
    pub paragraph: usize,
    /// Top of the slug.
    pub top: f64,
    /// Baseline y.
    pub baseline: f64,
    /// The line, translated to page coordinates.
    pub line: Line,
}

/// A paragraph rule placed on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedRule {
    /// Column index.
    pub column: usize,
    /// Left end.
    pub x0: f64,
    /// Right end.
    pub x1: f64,
    /// Vertical position of the rule's centre line.
    pub y: f64,
    /// Rule attributes.
    pub rule: ParaRule,
    line: usize,
}

/// Result of [`flow_story`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlowResult {
    /// Placed lines in story order.
    pub lines: Vec<PlacedLine>,
    /// Paragraph rules.
    pub rules: Vec<PlacedRule>,
    /// For each column, the story offset where its text ends (where the next
    /// column starts).
    pub column_ends: Vec<usize>,
    /// Story offset just past the last placed text.
    pub end_offset: usize,
    /// First story byte offset that did not fit (the next threaded block
    /// continues here); `None` when all text fits.
    pub overset_from: Option<usize>,
}

/// Flows `paragraphs` (story order, contiguous offsets) into `columns`,
/// starting at story offset `start_offset`. Each paragraph is composed at the
/// width of the column it lands in and re-composed from the break point when
/// it continues in the next column.
///
/// Space before is suppressed at the top of a column. Keep-together, orphan
/// and widow control and column-break-before are honoured when the column
/// already holds earlier text; keep-with-next is only reported.
pub fn flow_story(
    ctx: &LayoutContext<'_>,
    paragraphs: &[Paragraph],
    columns: &[ColumnBox],
    start_offset: usize,
    valign: VerticalAlign,
) -> Result<FlowResult, TextError> {
    let mut res = FlowResult {
        end_offset: start_offset,
        ..FlowResult::default()
    };
    let Some(mut pi) = paragraphs
        .iter()
        .position(|p| p.end() > start_offset || (p.text.is_empty() && p.start >= start_offset))
    else {
        return Ok(res);
    };
    let mut from = start_offset.max(paragraphs[pi].start);
    let mut col = 0;
    let mut y = columns.first().map_or(0.0, |c| c.y);
    let mut col_has = false;
    let mut col_first_line = 0;

    while pi < paragraphs.len() {
        let p = &paragraphs[pi];
        let Some(cb) = columns.get(col).copied() else {
            res.overset_from = Some(from);
            break;
        };
        let comp = compose_paragraph(ctx, p, cb.width, from)?;
        if comp.from_start && comp.keep.column_break_before && col_has {
            finish_column(&mut res, columns, col, col_first_line, valign, from);
            col += 1;
            col_has = false;
            col_first_line = res.lines.len();
            y = columns.get(col).map_or(0.0, |c| c.y);
            continue;
        }
        let bottom = cb.y + cb.height;
        let top0 = y + if col_has { comp.space_before } else { 0.0 };
        let n = comp.lines.len();
        let mut k = 0;
        let mut yy = top0;
        while k < n && yy + comp.lines[k].leading <= bottom + EPS {
            yy += comp.lines[k].leading;
            k += 1;
        }
        let mut take = k;
        if k < n && col_has {
            let keep = comp.keep;
            if comp.from_start && keep.keep_together {
                take = 0;
            }
            if take > 0 && keep.widow > 0 && n - take < keep.widow as usize {
                take = take.saturating_sub(keep.widow as usize - (n - take));
            }
            if take > 0 && comp.from_start && take < keep.orphan as usize {
                take = 0;
            }
        }
        // Place lines [0, take).
        let mut top = top0;
        for (li, line) in comp.lines.iter().take(take).enumerate() {
            let baseline = top + line.baseline_offset;
            let mut l = line.clone();
            l.x += cb.x;
            for r in &mut l.runs {
                r.x += cb.x;
                r.baseline += baseline;
            }
            for o in &mut l.objects {
                o.x += cb.x;
            }
            let idx = res.lines.len();
            if li == 0 {
                if let Some(r) = &comp.rule_above {
                    res.rules.push(PlacedRule {
                        column: col,
                        x0: r.x0 + cb.x,
                        x1: r.x1 + cb.x,
                        y: top + r.y,
                        rule: r.rule.clone(),
                        line: idx,
                    });
                }
            }
            if li + 1 == n {
                if let Some(r) = &comp.rule_below {
                    res.rules.push(PlacedRule {
                        column: col,
                        x0: r.x0 + cb.x,
                        x1: r.x1 + cb.x,
                        y: baseline + r.y,
                        rule: r.rule.clone(),
                        line: idx,
                    });
                }
            }
            res.end_offset = l.end;
            res.lines.push(PlacedLine {
                column: col,
                paragraph: pi,
                top,
                baseline,
                line: l,
            });
            top += line.leading;
        }
        if take == n {
            y = top + comp.space_after;
            col_has |= n > 0;
            pi += 1;
            from = paragraphs.get(pi).map_or(p.end(), |q| q.start);
            res.end_offset = res.end_offset.max(p.end());
            continue;
        }
        from = comp.lines[take].start;
        finish_column(&mut res, columns, col, col_first_line, valign, from);
        col += 1;
        col_has = false;
        col_first_line = res.lines.len();
        y = columns.get(col).map_or(0.0, |c| c.y);
    }
    let end = res.end_offset;
    if res.overset_from.is_none() && col < columns.len() {
        finish_column(&mut res, columns, col, col_first_line, valign, end);
    }
    Ok(res)
}

fn finish_column(
    res: &mut FlowResult,
    columns: &[ColumnBox],
    col: usize,
    first: usize,
    valign: VerticalAlign,
    end: usize,
) {
    res.column_ends.push(end);
    let Some(cb) = columns.get(col) else { return };
    let lines = &mut res.lines[first..];
    let Some(last) = lines.last() else { return };
    let gap = cb.y + cb.height - (last.top + last.line.leading);
    if gap <= EPS || valign == VerticalAlign::Top {
        return;
    }
    let cnt = lines.len();
    let shift_of = |m: usize| match valign {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Center => gap / 2.0,
        VerticalAlign::Bottom => gap,
        VerticalAlign::Justify if cnt > 1 => gap * m as f64 / (cnt - 1) as f64,
        VerticalAlign::Justify => 0.0,
    };
    for (m, l) in lines.iter_mut().enumerate() {
        let d = shift_of(m);
        l.top += d;
        l.baseline += d;
        for r in &mut l.line.runs {
            r.baseline += d;
        }
    }
    for r in res.rules.iter_mut().filter(|r| r.line >= first) {
        r.y += shift_of(r.line - first);
    }
}
