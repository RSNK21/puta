//! Paragraph composition: tokens → lines with alignment, justification,
//! hyphenation, tabs, leading, drop caps and paragraph rules.
//!
//! Coordinates in a composed paragraph: x is relative to the column's left
//! edge, a line's run `baseline` values are relative to that line's baseline
//! (y down). [`crate::flow`] translates them to page coordinates.

use std::ops::Range;

use puta_core::document::{
    Alignment, CharFormat, ColorId, Leading, LeadingMethod, ParaFormat, ParaRule, TabAlign,
    TabStop, INLINE_ANCHOR, LINE_BREAK, PARAGRAPH_END,
};
use unicode_script::Script;

use crate::fonts::FaceId;
use crate::input::{LayoutContext, Paragraph};
use crate::itemize::{itemize, Item};
use crate::linebreak::{
    break_opportunities, cluster_boundaries, cluster_count, discretionary_points, hyphenation_lang,
    hyphenation_points, BreakKind,
};
use crate::shape::{is_word_space, shape, ShapeParams, ShapedGlyph, ShapedRun};
use crate::TextError;

/// Default tab interval when no explicit stop lies ahead (half an inch).
pub const DEFAULT_TAB_INTERVAL: f64 = 36.0;
const EPS: f64 = 1e-6;

/// Positioned glyphs of one face, size and style, ready to paint.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRun {
    /// Face.
    pub font_id: FaceId,
    /// Size in points.
    pub size: f64,
    /// Colour.
    pub color: ColorId,
    /// Tint percent.
    pub tint: f64,
    /// Glyphs; positions accumulate from `x` by `x_advance`.
    pub glyphs: Vec<ShapedGlyph>,
    /// Pen x of the first glyph.
    pub x: f64,
    /// Baseline y (y down). Relative to the line baseline inside a
    /// [`ComposedParagraph`], absolute on the page in a [`crate::FlowResult`].
    pub baseline: f64,
    /// Horizontal scale already applied to advances; outlines must be scaled
    /// by it too.
    pub scale_x: f64,
    /// Embolden when painting.
    pub synthetic_bold: bool,
    /// Slant when painting.
    pub synthetic_italic: bool,
    /// Right-to-left run.
    pub rtl: bool,
    /// Underline.
    pub underline: bool,
    /// Strikethrough.
    pub strikethrough: bool,
    /// Reverse (paper-coloured) text.
    pub reverse: bool,
    /// Outline.
    pub outline: bool,
    /// Shadow.
    pub shadow: bool,
    /// Tab leader fill (not story text).
    pub leader: bool,
    /// Source story byte range.
    pub start: usize,
    /// Source story byte range end.
    pub end: usize,
}

impl GlyphRun {
    /// Total advance width.
    pub fn width(&self) -> f64 {
        self.glyphs.iter().map(|g| g.x_advance).sum()
    }
}

/// Placement of an inline graphic; its bottom sits on the baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InlineObjectPos {
    /// Story offset of the U+FFFC anchor.
    pub offset: usize,
    /// Left edge.
    pub x: f64,
    /// Width.
    pub width: f64,
    /// Height above the baseline.
    pub height: f64,
}

/// A composed line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Glyph runs (story text, tab leaders, drop cap).
    pub runs: Vec<GlyphRun>,
    /// Inline graphics.
    pub objects: Vec<InlineObjectPos>,
    /// Largest ascent above the baseline.
    pub ascent: f64,
    /// Largest descent below the baseline.
    pub descent: f64,
    /// Content width from `x` (trailing spaces excluded); equals the measure
    /// for justified lines.
    pub width: f64,
    /// Left edge of the content, relative to the column.
    pub x: f64,
    /// Story byte offset of the line's first character.
    pub start: usize,
    /// Story byte offset just past the line (includes trailing spaces, the
    /// forced break and, on the last line, the paragraph terminator).
    pub end: usize,
    /// Slug height (baseline-to-baseline distance to the next line).
    pub leading: f64,
    /// Baseline distance below the top of the slug.
    pub baseline_offset: f64,
    /// Largest nominal point size on the line.
    pub max_size: f64,
    /// Ends with a hyphen added by hyphenation.
    pub hyphenated: bool,
    /// Spacing was adjusted to fill the measure.
    pub justified: bool,
    /// First line of its paragraph.
    pub first_in_paragraph: bool,
    /// Last line of its paragraph.
    pub last_in_paragraph: bool,
}

impl Line {
    fn caret_stops(&self) -> Vec<(f64, usize)> {
        let mut stops = vec![(self.x, self.start)];
        for r in self.runs.iter().filter(|r| !r.leader) {
            let mut pen = r.x;
            let mut prev = usize::MAX;
            for g in &r.glyphs {
                if g.cluster != prev {
                    stops.push((if r.rtl { pen + g.x_advance } else { pen }, g.cluster));
                    prev = g.cluster;
                }
                pen += g.x_advance;
            }
            stops.push((if r.rtl { r.x } else { pen }, r.end));
        }
        stops
    }

    /// Caret x for a story offset inside the line.
    pub fn x_for_offset(&self, offset: usize) -> f64 {
        let stops = self.caret_stops();
        stops
            .iter()
            .filter(|s| s.1 <= offset)
            .max_by_key(|s| s.1)
            .map_or(self.x, |s| s.0)
    }

    /// Nearest caret offset for an x position (hit-testing).
    pub fn offset_for_x(&self, x: f64) -> usize {
        self.caret_stops()
            .into_iter()
            .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
            .map_or(self.start, |s| s.1.min(self.end))
    }
}

/// Keep options reported for the flow (honoured by [`crate::flow_story`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeepOptions {
    /// All lines in one column.
    pub keep_together: bool,
    /// Keep with the next N lines of the following paragraph.
    pub keep_with_next: u8,
    /// Minimum lines at the top of a column.
    pub widow: u8,
    /// Minimum lines at the bottom of a column.
    pub orphan: u8,
    /// Start in a new column.
    pub column_break_before: bool,
    /// Start on a new page.
    pub page_break_before: bool,
}

/// A paragraph rule positioned relative to the paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct RulePlacement {
    /// Rule attributes.
    pub rule: ParaRule,
    /// Left end, relative to the column.
    pub x0: f64,
    /// Right end, relative to the column.
    pub x1: f64,
    /// Rule above: y relative to the first line's slug top. Rule below: y
    /// relative to the last line's baseline.
    pub y: f64,
}

/// Result of composing (the rest of) one paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct ComposedParagraph {
    /// Lines.
    pub lines: Vec<Line>,
    /// Space before (0 when composition starts mid-paragraph).
    pub space_before: f64,
    /// Space after.
    pub space_after: f64,
    /// Rule above (only when composition starts at the paragraph start).
    pub rule_above: Option<RulePlacement>,
    /// Rule below.
    pub rule_below: Option<RulePlacement>,
    /// Keep constraints.
    pub keep: KeepOptions,
    /// Composition started at the paragraph start.
    pub from_start: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Space,
    Tab,
    Object { width: f64, height: f64 },
    Forced,
}

#[derive(Debug, Clone)]
struct Token {
    kind: Kind,
    /// Relative byte range in the paragraph.
    start: usize,
    end: usize,
    item: usize,
    span: usize,
    runs: Vec<ShapedRun>,
    width: f64,
    break_after: Option<BreakKind>,
}

impl Token {
    fn content(&self) -> bool {
        !matches!(self.kind, Kind::Space | Kind::Forced)
    }
    fn recompute(&mut self) {
        if matches!(self.kind, Kind::Text | Kind::Space) {
            self.width = self.runs.iter().map(ShapedRun::width).sum();
        }
    }
}

struct Placement {
    xs: Vec<f64>,
    widths: Vec<f64>,
    end_x: f64,
    /// Index of the first token after the last tab.
    final_seg: usize,
    /// Alignment of the last tab (justification only after left tabs).
    last_tab: Option<TabAlign>,
    /// Tab index → resolved stop leader.
    leaders: Vec<Option<String>>,
}

struct Composer<'a> {
    ctx: &'a LayoutContext<'a>,
    para: &'a Paragraph,
    fmt: &'a ParaFormat,
    text: &'a str,
    content_end: usize,
    spans: Vec<(Range<usize>, CharFormat)>,
    items: Vec<Item>,
    bounds: Vec<usize>,
    tabs: Vec<TabStop>,
}

/// Composes paragraph `para` into lines `width` points wide (the column
/// width; indents are applied inside), starting at story offset `from`
/// (`para.start` for the whole paragraph, later to continue in another
/// column).
pub fn compose_paragraph(
    ctx: &LayoutContext<'_>,
    para: &Paragraph,
    width: f64,
    from: usize,
) -> Result<ComposedParagraph, TextError> {
    let c = Composer::new(ctx, para)?;
    c.compose(width, from.saturating_sub(para.start).min(para.text.len()))
}

impl<'a> Composer<'a> {
    fn new(ctx: &'a LayoutContext<'a>, para: &'a Paragraph) -> Result<Self, TextError> {
        let text = para.text.as_str();
        let content_end = text
            .strip_suffix(PARAGRAPH_END)
            .map_or(text.len(), str::len);
        let base = para.start;
        let fallback = para
            .spans
            .first()
            .map(|s| s.format.clone())
            .unwrap_or_default();
        let mut spans: Vec<(Range<usize>, CharFormat)> = para
            .spans
            .iter()
            .filter_map(|s| {
                let a = s.range.start.saturating_sub(base).min(text.len());
                let b = s.range.end.saturating_sub(base).min(text.len());
                (a < b || text.is_empty()).then(|| (a..b, s.format.clone()))
            })
            .collect();
        if spans.is_empty() {
            spans.push((0..text.len(), fallback));
        }
        let reqs: Vec<_> = spans
            .iter()
            .map(|(r, f)| (r.clone(), ctx.font_map.request(f)))
            .collect();
        let items = itemize(ctx.fonts, &text[..content_end], &reqs)?;
        let bounds = cluster_boundaries(text);
        let mut tabs = para.format.tabs.clone();
        tabs.sort_by(|a, b| a.position.total_cmp(&b.position));
        Ok(Self {
            ctx,
            para,
            fmt: &para.format,
            text,
            content_end,
            spans,
            items,
            bounds,
            tabs,
        })
    }

    fn span_at(&self, rel: usize) -> usize {
        self.spans
            .iter()
            .position(|(r, _)| r.contains(&rel))
            .unwrap_or_else(|| {
                if rel >= self.text.len() {
                    self.spans.len() - 1
                } else {
                    0
                }
            })
    }

    fn item_at(&self, rel: usize) -> usize {
        self.items
            .partition_point(|it| it.range.end <= rel)
            .min(self.items.len().saturating_sub(1))
    }

    fn language(&self, span: usize) -> Option<&str> {
        self.spans[span]
            .1
            .language
            .as_deref()
            .or(self.fmt.language.as_deref())
            .or(self.ctx.default_language)
    }

    fn params(&self, item: usize, span: usize) -> ShapeParams<'_> {
        let it = &self.items[item];
        ShapeParams {
            font: it.font,
            script: it.script,
            rtl: it.rtl(),
            language: self.language(span),
            format: &self.spans[span].1,
            span,
            page_number: self.ctx.page_number,
        }
    }

    fn apply_desired(&self, runs: &mut [ShapedRun]) {
        let sp = &self.fmt.spacing;
        for r in runs {
            let unit = r.space_unit;
            for g in &mut r.glyphs {
                if g.space > 0.0 {
                    g.x_advance += g.space * (sp.word_desired - 100.0) / 100.0;
                } else if g.cluster_end {
                    g.x_advance += unit * sp.letter_desired / 100.0;
                }
            }
        }
    }

    fn shape_range(
        &self,
        a: usize,
        b: usize,
        item: usize,
        span: usize,
    ) -> Result<Vec<ShapedRun>, TextError> {
        let mut runs = shape(
            self.ctx.fonts,
            &self.text[a..b],
            self.para.start + a,
            &self.params(item, span),
        )?;
        self.apply_desired(&mut runs);
        Ok(runs)
    }

    fn token(&self, kind: Kind, a: usize, b: usize) -> Result<Token, TextError> {
        let item = self.item_at(a);
        let span = self.span_at(a);
        let runs = match kind {
            Kind::Text | Kind::Space => self.shape_range(a, b, item, span)?,
            _ => Vec::new(),
        };
        let mut t = Token {
            kind,
            start: a,
            end: b,
            item,
            span,
            runs,
            width: 0.0,
            break_after: None,
        };
        if let Kind::Object { width, .. } = kind {
            t.width = width;
        }
        t.recompute();
        Ok(t)
    }

    /// A hyphen shaped like the end of `tok`.
    fn hyphen_runs(&self, tok: &Token, at: usize) -> Result<Vec<ShapedRun>, TextError> {
        let span = self.span_at(at.saturating_sub(1));
        let fmt = &self.spans[span].1;
        let req = self.ctx.font_map.request(fmt);
        let it = &self.items[tok.item];
        let font = self
            .ctx
            .fonts
            .face_for_cluster(it.font, &req, "-", Script::Latin);
        let p = ShapeParams {
            font,
            script: it.script,
            ..self.params(tok.item, span)
        };
        let mut runs = shape(self.ctx.fonts, "-", self.para.start + at, &p)?;
        for r in &mut runs {
            r.start = self.para.start + at;
            r.end = r.start;
        }
        Ok(runs)
    }

    fn classify(c: char) -> Kind {
        match c {
            '\t' => Kind::Tab,
            LINE_BREAK => Kind::Forced,
            INLINE_ANCHOR => Kind::Object {
                width: 0.0,
                height: 0.0,
            },
            c if is_word_space(c) && c != '\u{00A0}' && c != '\u{202F}' => Kind::Space,
            _ => Kind::Text,
        }
    }

    fn tokens(&self, from: usize) -> Result<Vec<Token>, TextError> {
        let content = &self.text[..self.content_end];
        let no_break = |off: usize| {
            let before = content[..off]
                .chars()
                .next_back()
                .map(|c| off - c.len_utf8());
            before.is_some_and(|b| {
                self.spans[self.span_at(b)].1.no_break && self.spans[self.span_at(off)].1.no_break
            })
        };
        let opps = break_opportunities(content, &self.bounds, &no_break);
        let mut toks: Vec<Token> = Vec::new();
        let mut seg = from;
        let mut cuts: Vec<(usize, BreakKind)> = opps
            .iter()
            .filter(|o| o.offset > from)
            .map(|o| (o.offset, o.kind))
            .collect();
        if cuts.last().is_none_or(|c| c.0 < self.content_end) && from < self.content_end {
            cuts.push((self.content_end, BreakKind::Mandatory));
        }
        for (end, kind) in cuts {
            let mut a = seg;
            let mut cur: Option<(Kind, usize, usize)> = None;
            for (i, c) in content[seg..end].char_indices() {
                let i = seg + i;
                let k = Self::classify(c);
                let item = self.item_at(i);
                let span = self.span_at(i);
                let same = matches!(cur, Some((ck, ci, cs)) if ck == k && ci == item && cs == span && matches!(k, Kind::Text | Kind::Space));
                if !same {
                    if let Some((ck, _, _)) = cur {
                        toks.push(self.token(ck, a, i)?);
                    }
                    a = i;
                    let k = match k {
                        Kind::Object { .. } => {
                            let abs = self.para.start + i;
                            let o = self.para.objects.iter().find(|o| o.offset == abs);
                            Kind::Object {
                                width: o.map_or(0.0, |o| o.width),
                                height: o.map_or(0.0, |o| o.height),
                            }
                        }
                        k => k,
                    };
                    cur = Some((k, item, span));
                }
            }
            if let Some((ck, _, _)) = cur {
                toks.push(self.token(ck, a, end)?);
            }
            if let Some(t) = toks.last_mut() {
                t.break_after = Some(kind);
            }
            seg = end;
        }
        Ok(toks)
    }

    fn next_stop(&self, x: f64) -> (f64, TabAlign, String) {
        if let Some(t) = self.tabs.iter().find(|t| t.position > x + EPS) {
            return (t.position, t.align, t.leader.clone());
        }
        let last = self.tabs.last().map_or(0.0, |t| t.position).max(x);
        let k = (last / DEFAULT_TAB_INTERVAL + EPS).floor() + 1.0;
        (k * DEFAULT_TAB_INTERVAL, TabAlign::Left, String::new())
    }

    fn trimmed_end(toks: &[Token]) -> usize {
        toks.iter().rposition(Token::content).map_or(0, |i| i + 1)
    }

    fn decimal_x(&self, toks: &[Token]) -> Option<f64> {
        let mut x = 0.0;
        for t in toks {
            if let Some(p) = self.text[t.start..t.end].find('.') {
                let abs = self.para.start + t.start + p;
                for r in &t.runs {
                    for g in &r.glyphs {
                        if g.cluster == abs {
                            return Some(x);
                        }
                        x += g.x_advance;
                    }
                }
                return Some(x);
            }
            x += t.width;
        }
        None
    }

    fn place(&self, toks: &[Token], start_x: f64) -> Placement {
        let n = toks.len();
        let mut xs = vec![0.0; n];
        let mut widths: Vec<f64> = toks.iter().map(|t| t.width).collect();
        let mut leaders = vec![None; n];
        let mut x = start_x;
        let mut final_seg = 0;
        let mut last_tab = None;
        let mut seg_starts = vec![0usize];
        for i in 0..n {
            xs[i] = x;
            if toks[i].kind == Kind::Tab {
                let seg_end = toks[i + 1..]
                    .iter()
                    .position(|t| t.kind == Kind::Tab)
                    .map_or(n, |p| i + 1 + p);
                let seg = &toks[i + 1..seg_end];
                let w: f64 = seg[..Self::trimmed_end(seg)].iter().map(|t| t.width).sum();
                let (stop, align, leader) = self.next_stop(x);
                let target = match align {
                    TabAlign::Left => stop,
                    TabAlign::Right => stop - w,
                    TabAlign::Center => stop - w / 2.0,
                    TabAlign::Decimal => stop - self.decimal_x(seg).unwrap_or(w),
                };
                let target = target.max(x);
                widths[i] = target - x;
                if !leader.is_empty() {
                    leaders[i] = Some(leader);
                }
                final_seg = i + 1;
                last_tab = Some(align);
                seg_starts.push(i + 1);
            }
            x += widths[i];
        }
        // Visual reordering of mixed-direction segments.
        seg_starts.push(n + 1);
        for w in seg_starts.windows(2) {
            let (s, e) = (w[0], w[1].saturating_sub(1).min(n));
            if s >= e {
                continue;
            }
            let levels: Vec<u8> = toks[s..e]
                .iter()
                .map(|t| self.items.get(t.item).map_or(0, |i| i.level))
                .collect();
            if levels.iter().all(|l| l % 2 == 0) {
                continue;
            }
            let order = visual_order(&levels);
            let mut px = xs[s];
            for k in order {
                xs[s + k] = px;
                px += widths[s + k];
            }
        }
        let te = Self::trimmed_end(toks);
        let end_x = if te == 0 {
            start_x
        } else {
            toks[..te]
                .iter()
                .enumerate()
                .map(|(i, _)| xs[i] + widths[i])
                .fold(start_x, f64::max)
        };
        Placement {
            xs,
            widths,
            end_x,
            final_seg,
            last_tab,
            leaders,
        }
    }

    /// Shrinkable amount of the final segment under minimum spacing.
    fn shrink_capacity(&self, toks: &[Token], from: usize) -> f64 {
        let sp = &self.fmt.spacing;
        let te = Self::trimmed_end(toks);
        let mut cap = 0.0;
        for t in toks.get(from..te).unwrap_or(&[]) {
            for r in &t.runs {
                for g in &r.glyphs {
                    if g.space > 0.0 {
                        cap += g.space * (sp.word_desired - sp.word_min).max(0.0) / 100.0;
                    } else if g.cluster_end {
                        cap += r.space_unit * (sp.letter_desired - sp.letter_min).max(0.0) / 100.0;
                    }
                }
            }
        }
        cap
    }

    fn justifying(&self) -> bool {
        matches!(
            self.fmt.alignment,
            Alignment::Justify | Alignment::ForceJustify
        )
    }

    /// Content end x of `toks` placed at `start_x`, under minimum spacing
    /// when justifying.
    fn measure(&self, toks: &[Token], start_x: f64) -> f64 {
        let p = self.place(toks, start_x);
        if self.justifying() && p.last_tab.is_none_or(|a| a == TabAlign::Left) {
            p.end_x - self.shrink_capacity(toks, p.final_seg)
        } else {
            p.end_x
        }
    }

    fn compose(&self, width: f64, from: usize) -> Result<ComposedParagraph, TextError> {
        let fmt = self.fmt;
        let from_start = from == 0;
        let mut toks = self.tokens(from)?;
        let right = width - fmt.right_indent;

        // Drop cap.
        let mut drop: Option<(Vec<GlyphRun>, f64, usize)> = None;
        if let (true, Some(dc)) = (from_start, fmt.drop_cap.as_ref()) {
            if dc.lines >= 2 && dc.chars >= 1 {
                drop = self.drop_cap(&mut toks, dc.lines, dc.chars)?;
            }
        }

        let mut lines: Vec<Line> = Vec::new();
        let mut i = 0;
        let mut consecutive = 0u32;
        let mut line_start = from;
        if toks.is_empty() && from_start {
            lines.push(self.empty_line(from, fmt.left_indent + fmt.first_indent));
        }
        while i < toks.len() {
            let li = lines.len();
            let dc_indent = drop.as_ref().filter(|d| li < d.2).map_or(0.0, |d| d.1);
            let left = fmt.left_indent
                + if from_start && li == 0 {
                    fmt.first_indent
                } else {
                    0.0
                }
                + dc_indent;
            let mut last_break: Option<usize> = None;
            let mut end: Option<usize> = None;
            let mut hyphenated = false;
            let mut j = i;
            while j < toks.len() {
                if toks[j].kind == Kind::Forced {
                    end = Some(j + 1);
                    break;
                }
                if toks[j].content() && self.measure(&toks[i..=j], left) > right + EPS {
                    if toks[j].kind == Kind::Text {
                        if let Some((pre, rest)) =
                            self.try_hyphenate(&toks[i..j], &toks[j], left, right, consecutive)?
                        {
                            toks[j] = pre;
                            toks.insert(j + 1, rest);
                            end = Some(j + 1);
                            hyphenated = true;
                            break;
                        }
                    }
                    if let Some(k) = last_break {
                        end = Some(k + 1);
                    } else if j > i {
                        end = Some(j);
                    } else {
                        if let Some((pre, rest)) = self.split_to_fit(&toks[j], left, right)? {
                            toks[j] = pre;
                            toks.insert(j + 1, rest);
                        }
                        end = Some(j + 1);
                    }
                    break;
                }
                match toks[j].break_after {
                    Some(BreakKind::Mandatory) => {
                        end = Some(j + 1);
                        break;
                    }
                    Some(BreakKind::Allowed) => last_break = Some(j),
                    None => {}
                }
                j += 1;
            }
            let end = end.unwrap_or(toks.len());
            consecutive = if hyphenated { consecutive + 1 } else { 0 };
            let last = end >= toks.len();
            let forced = toks[end - 1].kind == Kind::Forced;
            let line_end = if last {
                self.text.len()
            } else {
                toks[end].start
            };
            let mut line = self.build_line(
                toks[i..end].to_vec(),
                left,
                right,
                last,
                forced,
                line_start..line_end,
            )?;
            line.hyphenated = hyphenated;
            line.first_in_paragraph = from_start && li == 0;
            if let (0, Some(d)) = (li, drop.as_mut()) {
                line.runs.splice(0..0, std::mem::take(&mut d.0));
            }
            lines.push(line);
            line_start = line_end;
            i = end;
        }
        if let Some(l) = lines.last_mut() {
            l.last_in_paragraph = true;
            l.end = self.para.end();
        }

        let rule =
            |r: &Option<ParaRule>, line: Option<&Line>, above: bool| -> Option<RulePlacement> {
                let r = r.as_ref()?;
                let line = line?;
                let (x0, x1) = if r.width_of_column {
                    (r.left_indent, width - r.right_indent)
                } else {
                    (line.x + r.left_indent, line.x + line.width - r.right_indent)
                };
                let y = if above {
                    -r.offset.unwrap_or(0.0)
                } else {
                    r.offset.unwrap_or(line.descent)
                };
                Some(RulePlacement {
                    rule: r.clone(),
                    x0,
                    x1,
                    y,
                })
            };
        Ok(ComposedParagraph {
            space_before: if from_start { fmt.space_before } else { 0.0 },
            space_after: fmt.space_after,
            rule_above: if from_start {
                rule(&fmt.rule_above, lines.first(), true)
            } else {
                None
            },
            rule_below: rule(&fmt.rule_below, lines.last(), false),
            keep: KeepOptions {
                keep_together: fmt.keep_together,
                keep_with_next: fmt.keep_with_next,
                widow: fmt.widow_control,
                orphan: fmt.orphan_control,
                column_break_before: fmt.column_break_before,
                page_break_before: fmt.page_break_before,
            },
            from_start,
            lines,
        })
    }

    fn hyphenation_allowed(&self, consecutive: u32) -> bool {
        let h = &self.fmt.hyphenation;
        h.enabled && (h.max_consecutive == 0 || consecutive < h.max_consecutive as u32)
    }

    fn try_hyphenate(
        &self,
        before: &[Token],
        tok: &Token,
        left: f64,
        right: f64,
        consecutive: u32,
    ) -> Result<Option<(Token, Token)>, TextError> {
        if !self.hyphenation_allowed(consecutive) {
            return Ok(None);
        }
        let h = &self.fmt.hyphenation;
        let word = &self.text[tok.start..tok.end];
        let before_end = if before.is_empty() {
            left
        } else {
            self.place(before, left).end_x
        };
        if !self.justifying() && right - before_end < h.zone {
            return Ok(None);
        }
        let mut points = discretionary_points(word);
        if points.is_empty() && h.dictionary && cluster_count(word) >= h.min_word as usize {
            let script = self.items[tok.item].script;
            if let Some(lang) = hyphenation_lang(self.language(tok.span), script) {
                points =
                    hyphenation_points(word, lang, h.min_before as usize, h.min_after as usize);
            }
        }
        for &p in points.iter().rev() {
            let at = tok.start + p;
            let mut pre = Token {
                end: at,
                break_after: Some(BreakKind::Allowed),
                ..tok.clone()
            };
            pre.runs = self.shape_range(tok.start, at, tok.item, tok.span)?;
            pre.runs.extend(self.hyphen_runs(tok, at)?);
            pre.recompute();
            let mut cand: Vec<Token> = before.to_vec();
            cand.push(pre);
            if self.measure(&cand, left) <= right + EPS {
                let pre = cand.pop().ok_or(TextError::UnknownFace)?;
                let mut rest = Token {
                    start: at,
                    ..tok.clone()
                };
                rest.runs = self.shape_range(at, tok.end, tok.item, tok.span)?;
                rest.recompute();
                return Ok(Some((pre, rest)));
            }
        }
        Ok(None)
    }

    /// Splits an over-wide token at the last cluster boundary that fits
    /// (at least one cluster).
    fn split_to_fit(
        &self,
        tok: &Token,
        left: f64,
        right: f64,
    ) -> Result<Option<(Token, Token)>, TextError> {
        if tok.kind != Kind::Text {
            return Ok(None);
        }
        let inner: Vec<usize> = self
            .bounds
            .iter()
            .copied()
            .filter(|&b| b > tok.start && b < tok.end)
            .collect();
        let mut chosen = None;
        for &b in inner.iter().rev() {
            let runs = self.shape_range(tok.start, b, tok.item, tok.span)?;
            let w: f64 = runs.iter().map(ShapedRun::width).sum();
            if left + w <= right + EPS || Some(&b) == inner.first() {
                chosen = Some((b, runs));
                break;
            }
        }
        let Some((b, runs)) = chosen else {
            return Ok(None);
        };
        let mut pre = Token {
            end: b,
            break_after: Some(BreakKind::Allowed),
            runs,
            ..tok.clone()
        };
        pre.recompute();
        let mut rest = Token {
            start: b,
            ..tok.clone()
        };
        rest.runs = self.shape_range(b, tok.end, tok.item, tok.span)?;
        rest.recompute();
        Ok(Some((pre, rest)))
    }

    fn justify(&self, toks: &mut [Token], from: usize, extra: f64) {
        let sp = &self.fmt.spacing;
        let te = Self::trimmed_end(toks);
        // Slots: (token, run, glyph, weight).
        let mut spaces: Vec<(usize, usize, usize, f64)> = Vec::new();
        let mut letters: Vec<(usize, usize, usize, f64)> = Vec::new();
        for (ti, t) in toks.iter().enumerate().take(te).skip(from) {
            for (ri, r) in t.runs.iter().enumerate() {
                for (gi, g) in r.glyphs.iter().enumerate() {
                    if g.space > 0.0 {
                        spaces.push((ti, ri, gi, g.space));
                    } else if g.cluster_end && r.space_unit > 0.0 {
                        letters.push((ti, ri, gi, r.space_unit));
                    }
                }
            }
        }
        // No letter space after the line's last cluster.
        if letters.last().is_some_and(|l| l.0 == te - 1) {
            letters.pop();
        }
        let sw: f64 = spaces.iter().map(|s| s.3).sum();
        let lw: f64 = letters.iter().map(|s| s.3).sum();
        let (mut ds, mut dl) = (0.0, 0.0); // per unit weight
        if extra > 0.0 {
            let cap_s = sw * (sp.word_max - sp.word_desired).max(0.0) / 100.0;
            if cap_s >= extra {
                ds = extra / sw;
            } else {
                ds = if sw > 0.0 { cap_s / sw } else { 0.0 };
                let rem = extra - cap_s;
                let cap_l = lw * (sp.letter_max - sp.letter_desired).max(0.0) / 100.0;
                if cap_l >= rem {
                    dl = rem / lw;
                } else {
                    dl = if lw > 0.0 { cap_l / lw } else { 0.0 };
                    let rem = rem - cap_l;
                    if sw > 0.0 {
                        ds += rem / sw;
                    } else if lw > 0.0 {
                        dl += rem / lw;
                    }
                }
            }
        } else if extra < 0.0 {
            let shrink = -extra;
            let cap_s = sw * (sp.word_desired - sp.word_min).max(0.0) / 100.0;
            if cap_s >= shrink {
                ds = -shrink / sw;
            } else {
                ds = if sw > 0.0 { -cap_s / sw } else { 0.0 };
                let cap_l = lw * (sp.letter_desired - sp.letter_min).max(0.0) / 100.0;
                let rem = (shrink - cap_s).min(cap_l);
                if lw > 0.0 {
                    dl = -rem / lw;
                }
            }
        }
        for (t, r, g, w) in spaces {
            toks[t].runs[r].glyphs[g].x_advance += ds * w;
        }
        for (t, r, g, w) in letters {
            toks[t].runs[r].glyphs[g].x_advance += dl * w;
        }
        for t in toks.iter_mut() {
            t.recompute();
        }
    }

    fn build_line(
        &self,
        mut toks: Vec<Token>,
        left: f64,
        right: f64,
        last: bool,
        forced: bool,
        range: Range<usize>,
    ) -> Result<Line, TextError> {
        let base = self.para.start;
        let justify = match self.fmt.alignment {
            Alignment::ForceJustify => true,
            Alignment::Justify => !last && !forced,
            _ => false,
        };
        let mut p = self.place(&toks, left);
        let mut justified = false;
        if justify
            && p.last_tab.is_none_or(|a| a == TabAlign::Left)
            && Self::trimmed_end(&toks) > p.final_seg
        {
            let extra = right - p.end_x;
            self.justify(&mut toks, p.final_seg, extra);
            p = self.place(&toks, left);
            justified = true;
        }
        let shift = if justified {
            0.0
        } else {
            match self.fmt.alignment {
                Alignment::Right => right - p.end_x,
                Alignment::Center => (right - p.end_x) / 2.0,
                _ => 0.0,
            }
        };
        let mut runs = Vec::new();
        let mut objects = Vec::new();
        for (k, t) in toks.iter().enumerate() {
            let x = p.xs[k] + shift;
            let fmt = &self.spans[t.span].1;
            match t.kind {
                Kind::Text | Kind::Space => {
                    let mut rx = x;
                    for r in &t.runs {
                        runs.push(glyph_run(r, fmt, rx, false));
                        rx += r.width();
                    }
                }
                Kind::Tab => {
                    if let Some(leader) = &p.leaders[k] {
                        if let Some(r) = self.leader_run(t, leader, x, x + p.widths[k])? {
                            runs.push(r);
                        }
                    }
                }
                Kind::Object { width, height } => objects.push(InlineObjectPos {
                    offset: base + t.start,
                    x,
                    width,
                    height,
                }),
                Kind::Forced => {}
            }
        }
        let (mut ascent, mut descent, mut leading, mut max_size) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut spans: Vec<usize> = toks.iter().map(|t| t.span).collect();
        if spans.is_empty() {
            spans.push(self.span_at(range.start));
        }
        for t in &toks {
            for r in &t.runs {
                ascent = ascent.max(r.ascent - r.y_shift);
                descent = descent.max(r.descent + r.y_shift);
            }
            if let Kind::Object { height, .. } = t.kind {
                ascent = ascent.max(height);
            }
        }
        for &s in &spans {
            let f = &self.spans[s].1;
            max_size = max_size.max(f.size);
            leading = leading.max(match f.leading {
                Leading::Auto => self.fmt.auto_leading_pct / 100.0 * f.size,
                Leading::Fixed(v) => v,
            });
        }
        if toks.iter().all(|t| t.runs.is_empty()) {
            let (a, d) = self.span_metrics(spans[0])?;
            ascent = ascent.max(a);
            descent = descent.max(d);
        }
        let te = Self::trimmed_end(&toks);
        let width = if te == 0 { 0.0 } else { p.end_x - left };
        Ok(Line {
            runs,
            objects,
            ascent,
            descent,
            width,
            x: left + shift,
            start: base + range.start,
            end: base + range.end,
            leading,
            baseline_offset: baseline_offset(self.fmt.leading_method, leading, ascent),
            max_size,
            hyphenated: false,
            justified,
            first_in_paragraph: false,
            last_in_paragraph: false,
        })
    }

    fn span_metrics(&self, span: usize) -> Result<(f64, f64), TextError> {
        let f = &self.spans[span].1;
        let req = self.ctx.font_map.request(f);
        let font = self
            .ctx
            .fonts
            .resolve(&req)
            .ok_or_else(|| TextError::NoFont(req.family.clone()))?;
        let m = self.ctx.fonts.metrics(font.face, f.size)?;
        Ok((m.ascent, m.descent))
    }

    fn empty_line(&self, from: usize, left: f64) -> Line {
        let span = self.span_at(from);
        let f = &self.spans[span].1;
        let (ascent, descent) = self
            .span_metrics(span)
            .unwrap_or((f.size * 0.8, f.size * 0.2));
        let leading = match f.leading {
            Leading::Auto => self.fmt.auto_leading_pct / 100.0 * f.size,
            Leading::Fixed(v) => v,
        };
        Line {
            runs: Vec::new(),
            objects: Vec::new(),
            ascent,
            descent,
            width: 0.0,
            x: left,
            start: self.para.start + from,
            end: self.para.end(),
            leading,
            baseline_offset: baseline_offset(self.fmt.leading_method, leading, ascent),
            max_size: f.size,
            hyphenated: false,
            justified: false,
            first_in_paragraph: true,
            last_in_paragraph: true,
        }
    }

    fn leader_run(
        &self,
        tab: &Token,
        leader: &str,
        x0: f64,
        x1: f64,
    ) -> Result<Option<GlyphRun>, TextError> {
        let fmt = &self.spans[tab.span].1;
        let req = self.ctx.font_map.request(fmt);
        let it = &self.items[tab.item];
        let font = self
            .ctx
            .fonts
            .face_for_cluster(it.font, &req, leader, Script::Latin);
        let p = ShapeParams {
            font,
            script: Script::Latin,
            rtl: false,
            ..self.params(tab.item, tab.span)
        };
        let at = self.para.start + tab.start;
        let unit = shape(self.ctx.fonts, leader, at, &p)?;
        let Some(first) = unit.first() else {
            return Ok(None);
        };
        let lw: f64 = first.width();
        if lw <= EPS {
            return Ok(None);
        }
        // Align leader repeats to a grid so stacked leaders line up.
        let gap = lw * 0.5;
        let mut x = (x0 / lw).ceil() * lw;
        let start_x = x;
        let mut glyphs = Vec::new();
        while x + lw <= x1 - gap + EPS {
            glyphs.extend(
                first
                    .glyphs
                    .iter()
                    .map(|g| ShapedGlyph { cluster: at, ..*g }),
            );
            x += lw;
        }
        if glyphs.is_empty() {
            return Ok(None);
        }
        let mut run = glyph_run(first, fmt, start_x, true);
        run.glyphs = glyphs;
        run.start = at;
        run.end = at + 1;
        Ok(Some(run))
    }

    #[allow(clippy::type_complexity)]
    fn drop_cap(
        &self,
        toks: &mut Vec<Token>,
        lines: u8,
        chars: u8,
    ) -> Result<Option<(Vec<GlyphRun>, f64, usize)>, TextError> {
        let Some(first) = toks.first() else {
            return Ok(None);
        };
        if first.kind != Kind::Text {
            return Ok(None);
        }
        let inner: Vec<usize> = self
            .bounds
            .iter()
            .copied()
            .filter(|&b| b > first.start && b <= first.end)
            .collect();
        let Some(&cut) = inner.get(chars as usize - 1).or(inner.last()) else {
            return Ok(None);
        };
        let fmt = &self.spans[first.span].1;
        let leading = match fmt.leading {
            Leading::Auto => self.fmt.auto_leading_pct / 100.0 * fmt.size,
            Leading::Fixed(v) => v,
        };
        let face = self.ctx.fonts.face(self.items[first.item].font.face)?;
        let cap = face.metrics(fmt.size).cap_height;
        if cap <= 0.0 {
            return Ok(None);
        }
        let target = (lines as f64 - 1.0) * leading + cap;
        let size = fmt.size * target / cap;
        let big = CharFormat {
            size,
            position: puta_core::document::Position::Normal,
            ..fmt.clone()
        };
        let p = ShapeParams {
            format: &big,
            ..self.params(first.item, first.span)
        };
        let runs = shape(
            self.ctx.fonts,
            &self.text[first.start..cut],
            self.para.start + first.start,
            &p,
        )?;
        let mut x = self.fmt.left_indent + self.fmt.first_indent;
        let mut out = Vec::new();
        for r in &runs {
            let mut g = glyph_run(r, fmt, x, false);
            g.size = size;
            g.baseline = (lines as f64 - 1.0) * leading;
            x += r.width();
            out.push(g);
        }
        let w = x - self.fmt.left_indent - self.fmt.first_indent + fmt.size * 0.1;
        // Remove the drop-cap characters from the first token.
        if cut >= first.end {
            toks.remove(0);
        } else {
            let t = &mut toks[0];
            t.runs = self.shape_range(cut, t.end, t.item, t.span)?;
            t.start = cut;
            t.recompute();
        }
        Ok(Some((out, w, lines as usize)))
    }
}

fn baseline_offset(method: LeadingMethod, leading: f64, ascent: f64) -> f64 {
    match method {
        LeadingMethod::Proportional => leading * 2.0 / 3.0,
        LeadingMethod::TopOfCaps => ascent,
        LeadingMethod::Baseline => leading,
    }
}

fn glyph_run(r: &ShapedRun, f: &CharFormat, x: f64, leader: bool) -> GlyphRun {
    GlyphRun {
        font_id: r.font.face,
        size: r.size,
        color: f.color,
        tint: f.tint,
        glyphs: r.glyphs.clone(),
        x,
        baseline: r.y_shift,
        scale_x: r.scale_x,
        synthetic_bold: r.font.synthetic_bold,
        synthetic_italic: r.font.synthetic_italic,
        rtl: r.rtl,
        underline: f.underline && !leader,
        strikethrough: f.strikethrough && !leader,
        reverse: f.reverse,
        outline: f.outline,
        shadow: f.shadow,
        leader,
        start: r.start,
        end: r.end,
    }
}

/// Visual order (UAX #9 rule L2) of items with the given embedding levels.
pub fn visual_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let Some(&max) = levels.iter().max() else {
        return order;
    };
    let min_odd = levels
        .iter()
        .copied()
        .filter(|l| l % 2 == 1)
        .min()
        .unwrap_or(max + 1);
    let mut lvl = max;
    while lvl >= min_odd && lvl > 0 {
        let mut i = 0;
        while i < order.len() {
            if levels[order[i]] >= lvl {
                let s = i;
                while i < order.len() && levels[order[i]] >= lvl {
                    i += 1;
                }
                order[s..i].reverse();
            } else {
                i += 1;
            }
        }
        lvl -= 1;
    }
    order
}
