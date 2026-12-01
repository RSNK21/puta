//! Publication pages -> display lists: the shared "page painter" input for the
//! app canvas, raster previews and PDF export.

use std::collections::HashMap;
use std::sync::Arc;

use puta_core::document::{
    Affine, Color, ColorId, ColorKind, CornerStyle, FillPattern, FrameContent, FrameShape,
    ImageRef, Item, ItemId, ItemKind, MasterPage, Page, Point, Rect, StoryId, Stroke, StrokeStyle,
    TextBlock, VerticalAlignment,
};
use puta_core::Publication;
use puta_render::{
    DisplayItem, DisplayList, GroupItem, ImageData, ImageItem, ImageSource, Paint, PathCmd,
    PathStroke,
};
use puta_text::{
    flow_story, story_paragraphs, ColumnBox, FlowResult, FontMap, FontSystem, LayoutContext,
    Paragraph, VerticalAlign,
};

use crate::error::{ConvertError, Result};

/// Layout options.
#[derive(Debug, Clone, Copy)]
pub struct LayoutOptions {
    /// Draw the red overset marker on the last block of a story that does not fit.
    pub overset_marker: bool,
    /// Include non-printing items.
    pub include_non_printing: bool,
    /// Fill the page with paper white.
    pub paper_background: bool,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            overset_marker: true,
            include_non_printing: false,
            paper_background: true,
        }
    }
}

impl LayoutOptions {
    /// Options for print output: no screen-only markers.
    pub fn print() -> Self {
        Self {
            overset_marker: false,
            include_non_printing: false,
            paper_background: false,
        }
    }
}

/// Text placed in one block.
#[derive(Debug, Clone, Default)]
pub struct BlockFlow {
    /// Flow result in page coordinates.
    pub flow: FlowResult,
    /// Story offset where the block starts.
    pub start: usize,
    /// Text continues past this block but there is no next block.
    pub overset: bool,
}

/// Flowed text of every document-page text block, keyed by item id.
#[derive(Debug, Clone, Default)]
pub struct TextLayout {
    /// Per block.
    pub blocks: HashMap<ItemId, BlockFlow>,
    /// Stories with text that does not fit their blocks.
    pub overset_stories: Vec<StoryId>,
}

fn valign(v: VerticalAlignment) -> VerticalAlign {
    match v {
        VerticalAlignment::Top => VerticalAlign::Top,
        VerticalAlignment::Center => VerticalAlign::Center,
        VerticalAlignment::Bottom => VerticalAlign::Bottom,
        VerticalAlignment::Justify => VerticalAlign::Justify,
    }
}

/// Column boxes of a text block.
pub fn block_columns(tb: &TextBlock, bounds: &Rect) -> Vec<ColumnBox> {
    tb.columns
        .split(&bounds.inset(&tb.inset))
        .into_iter()
        .map(|r| ColumnBox {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        })
        .collect()
}

/// Text block (or text frame) content of an item.
fn text_of(item: &Item) -> Option<&TextBlock> {
    item.text_block()
}

fn collect_blocks<'a>(items: &'a [Item], out: &mut Vec<&'a Item>) {
    for i in items {
        i.walk(&mut |x| {
            if text_of(x).is_some() {
                out.push(x);
            }
        });
    }
}

fn page_number_text(p: &Publication, page: &Page) -> String {
    let _ = p;
    page.number.to_string()
}

/// Flows every story through its threaded text blocks on document pages.
pub fn flow_text(p: &Publication, fonts: &FontSystem) -> Result<TextLayout> {
    let font_map = FontMap::from_publication(p);
    let mut out = TextLayout::default();
    // Block id -> (page index, item).
    let mut blocks: HashMap<ItemId, (usize, &Item)> = HashMap::new();
    for (pi, page) in p.pages.iter().enumerate() {
        let mut v = Vec::new();
        collect_blocks(&page.items, &mut v);
        for it in v {
            blocks.insert(it.id, (pi, it));
        }
    }
    let mut paras: HashMap<StoryId, Vec<Paragraph>> = HashMap::new();
    // Chain heads: blocks without a predecessor on a document page.
    let mut heads: Vec<(usize, ItemId)> = blocks
        .iter()
        .filter(|(_, (_, it))| {
            text_of(it).is_some_and(|tb| tb.prev.is_none_or(|prev| !blocks.contains_key(&prev)))
        })
        .map(|(id, (pi, _))| (*pi, *id))
        .collect();
    heads.sort();
    for (_, head) in heads {
        let mut cur = Some(head);
        let mut offset = 0;
        let mut seen = 0;
        let mut last: Option<ItemId> = None;
        let mut pending = false;
        while let Some(id) = cur {
            seen += 1;
            if seen > blocks.len() + 1 {
                break; // cycle
            }
            let Some((pi, item)) = blocks.get(&id).copied() else {
                break;
            };
            let Some(tb) = text_of(item) else { break };
            let ps = paras
                .entry(tb.story)
                .or_insert_with(|| story_paragraphs(p, tb.story));
            let num = page_number_text(p, &p.pages[pi]);
            let mut ctx = LayoutContext::new(fonts, &font_map);
            ctx.page_number = &num;
            let lang = p.prefs.hyphenation_language.clone();
            ctx.default_language = Some(&lang);
            let cols = block_columns(tb, &item.bounds);
            let flow = flow_story(&ctx, ps, &cols, offset, valign(tb.vertical_alignment))?;
            let next_offset = flow.overset_from;
            out.blocks.insert(
                id,
                BlockFlow {
                    flow,
                    start: offset,
                    overset: false,
                },
            );
            last = Some(id);
            match next_offset {
                Some(o) => {
                    offset = o;
                    pending = true;
                }
                None => {
                    pending = false;
                    // Remaining blocks in the chain are empty.
                    offset = p.story(tb.story).map_or(0, |s| s.text.len());
                }
            }
            cur = tb.next;
        }
        if pending {
            if let Some(b) = last.and_then(|l| out.blocks.get_mut(&l)) {
                b.overset = true;
            }
            if let Some(tb) = last
                .and_then(|l| blocks.get(&l))
                .and_then(|(_, i)| text_of(i))
            {
                if !out.overset_stories.contains(&tb.story) {
                    out.overset_stories.push(tb.story);
                }
            }
        }
    }
    Ok(out)
}

/// One display list per document page.
pub fn layout_publication(
    p: &Publication,
    fonts: &FontSystem,
    opts: &LayoutOptions,
) -> Result<Vec<DisplayList>> {
    let text = flow_text(p, fonts)?;
    p.pages
        .iter()
        .map(|page| layout_page_with(p, fonts, page, &text, opts))
        .collect()
}

/// Display list for one page, given the flowed text from [`flow_text`].
pub fn layout_page_with(
    p: &Publication,
    fonts: &FontSystem,
    page: &Page,
    text: &TextLayout,
    opts: &LayoutOptions,
) -> Result<DisplayList> {
    let mut dl = DisplayList::new(p.setup.width_pt, p.setup.height_pt);
    if opts.paper_background {
        dl.background = Some(Paint::Rgb {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        });
    }
    let painter = Painter { p, fonts, opts };
    if !page.hide_master_items {
        if let Some(m) = page.master.and_then(|m| p.master(m)) {
            dl.items.extend(painter.master_items(m, page)?);
        }
    }
    for item in &page.items {
        dl.items.extend(painter.item(item, Some(text))?);
    }
    Ok(dl)
}

struct Painter<'a> {
    p: &'a Publication,
    fonts: &'a FontSystem,
    opts: &'a LayoutOptions,
}

impl Painter<'_> {
    fn master_items(&self, m: &MasterPage, page: &Page) -> Result<Vec<DisplayItem>> {
        let side = m.side(self.p.setup.is_left_page(page.number));
        // Master text is flowed per page so page-number markers resolve.
        let mut local = TextLayout::default();
        let font_map = FontMap::from_publication(self.p);
        let num = page_number_text(self.p, page);
        let mut ctx = LayoutContext::new(self.fonts, &font_map);
        ctx.page_number = &num;
        let mut v = Vec::new();
        collect_blocks(&side.items, &mut v);
        let mut offsets: HashMap<StoryId, usize> = HashMap::new();
        for it in v {
            if let Some(tb) = text_of(it) {
                let ps = story_paragraphs(self.p, tb.story);
                let start = offsets.get(&tb.story).copied().unwrap_or(0);
                let flow = flow_story(
                    &ctx,
                    &ps,
                    &block_columns(tb, &it.bounds),
                    start,
                    valign(tb.vertical_alignment),
                )?;
                if let Some(o) = flow.overset_from {
                    offsets.insert(tb.story, o);
                }
                let overset = flow.overset_from.is_some() && tb.next.is_none();
                local.blocks.insert(
                    it.id,
                    BlockFlow {
                        flow,
                        start,
                        overset,
                    },
                );
            }
        }
        let mut out = Vec::new();
        for it in &side.items {
            out.extend(self.item(it, Some(&local))?);
        }
        Ok(out)
    }

    fn paint(&self, id: ColorId, tint: f64) -> Option<Paint> {
        let c = self.p.color(id)?;
        paint_for(self.p, c, tint, 0)
    }

    fn stroke(&self, s: &Stroke) -> Option<PathStroke> {
        if matches!(s.style, StrokeStyle::None) {
            return None;
        }
        Some(PathStroke {
            width: s.width,
            style: s.style.clone(),
            paint: if s.reverse {
                Paint::Rgb {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                }
            } else {
                self.paint(s.color, s.tint)?
            },
        })
    }

    fn fill(&self, f: &puta_core::document::Fill) -> Option<Paint> {
        match f.pattern {
            FillPattern::None => None,
            FillPattern::Paper => Some(Paint::Rgb {
                r: 1.0,
                g: 1.0,
                b: 1.0,
            }),
            FillPattern::Solid => self.paint(f.color, f.tint),
            // Hatch patterns are approximated by a light tint of the colour.
            _ => self.paint(f.color, f.tint * 0.3),
        }
    }

    fn visible(&self, item: &Item) -> bool {
        if item.non_printing && !self.opts.include_non_printing {
            return false;
        }
        self.p
            .layers
            .iter()
            .find(|l| l.id == item.layer)
            .is_none_or(|l| l.visible)
    }

    fn item(&self, item: &Item, text: Option<&TextLayout>) -> Result<Vec<DisplayItem>> {
        if !self.visible(item) {
            return Ok(Vec::new());
        }
        let b = item.bounds;
        let mut out = Vec::new();
        match &item.kind {
            ItemKind::TextBlock(_) => {
                self.text_items(item, text, &mut out)?;
            }
            ItemKind::Line(l) => {
                if let Some(stroke) = self.stroke(&l.stroke) {
                    out.push(DisplayItem::Path {
                        path: vec![
                            PathCmd::MoveTo(l.start.x, l.start.y),
                            PathCmd::LineTo(l.end.x, l.end.y),
                        ],
                        fill: None,
                        stroke: Some(stroke),
                    });
                }
            }
            ItemKind::Rect(r) => out.push(DisplayItem::Path {
                path: rect_path(&b, &r.corners),
                fill: self.fill(&r.fill),
                stroke: self.stroke(&r.stroke),
            }),
            ItemKind::Ellipse(e) => out.push(DisplayItem::Path {
                path: ellipse_path(&b),
                fill: self.fill(&e.fill),
                stroke: self.stroke(&e.stroke),
            }),
            ItemKind::Polygon(pg) => {
                let path = poly_path(&pg.points, pg.closed);
                if !path.is_empty() {
                    out.push(DisplayItem::Path {
                        path,
                        fill: if pg.closed { self.fill(&pg.fill) } else { None },
                        stroke: self.stroke(&pg.stroke),
                    });
                }
            }
            ItemKind::Frame(f) => {
                let path = match &f.shape {
                    FrameShape::Rect => PathCmd::rect(b.x, b.y, b.width, b.height),
                    FrameShape::Ellipse => ellipse_path(&b),
                    FrameShape::Polygon(pts) => poly_path(pts, true),
                };
                if let Some(fill) = self.fill(&f.fill) {
                    out.push(DisplayItem::Path {
                        path: path.clone(),
                        fill: Some(fill),
                        stroke: None,
                    });
                }
                match &f.content {
                    Some(FrameContent::Image(img)) => {
                        if let Some(i) = self.image(img, Some(path.clone())) {
                            out.push(i);
                        }
                    }
                    Some(FrameContent::Text(_)) => self.text_items(item, text, &mut out)?,
                    None => {}
                }
                if let Some(stroke) = self.stroke(&f.stroke) {
                    out.push(DisplayItem::Path {
                        path,
                        fill: None,
                        stroke: Some(stroke),
                    });
                }
            }
            ItemKind::Image(img) => {
                let clip = PathCmd::rect(b.x, b.y, b.width, b.height);
                match self.image(img, Some(clip)) {
                    Some(i) => out.push(i),
                    None => out.push(placeholder(&b)),
                }
            }
            ItemKind::Group(children) => {
                for c in children {
                    out.extend(self.item(c, text)?);
                }
            }
        }
        if item.transform.is_identity() || out.is_empty() {
            return Ok(out);
        }
        Ok(vec![DisplayItem::Group(GroupItem {
            items: out,
            transform: item.transform.to_affine(&b),
            opacity: 1.0,
            clip: None,
        })])
    }

    fn text_items(
        &self,
        item: &Item,
        text: Option<&TextLayout>,
        out: &mut Vec<DisplayItem>,
    ) -> Result<()> {
        let Some(tb) = text_of(item) else {
            return Ok(());
        };
        let Some(bf) = text.and_then(|t| t.blocks.get(&item.id)) else {
            return Ok(());
        };
        let story_text = self.p.story(tb.story).map_or("", |s| s.text.as_str());
        let resolver = |c: ColorId, tint: f64| self.paint(c, tint).unwrap_or(Paint::BLACK);
        out.extend(puta_render::text::placed_lines_to_items(
            self.fonts,
            &bf.flow.lines,
            story_text,
            0,
            &resolver,
        )?);
        for r in &bf.flow.rules {
            if let Some(paint) = self.paint(r.rule.color, r.rule.tint) {
                out.push(DisplayItem::Path {
                    path: vec![PathCmd::MoveTo(r.x0, r.y), PathCmd::LineTo(r.x1, r.y)],
                    fill: None,
                    stroke: Some(PathStroke {
                        width: r.rule.width,
                        style: r.rule.style.clone(),
                        paint,
                    }),
                });
            }
        }
        if bf.overset && self.opts.overset_marker {
            out.push(overset_marker(&item.bounds));
        }
        Ok(())
    }

    fn image(&self, img: &ImageRef, clip: Option<Vec<PathCmd>>) -> Option<DisplayItem> {
        let asset = img
            .image
            .and_then(|id| self.p.images.iter().find(|a| a.id == id))?;
        let data = decode_image(&asset.media_type, &asset.data)?;
        let cb = img.content_bounds;
        let transform = Affine::scale(cb.width, cb.height).then(&Affine::translate(cb.x, cb.y));
        Some(DisplayItem::Image(ImageItem {
            data: Arc::new(data),
            transform,
            clip,
            dpi: Some(f64::from(self.p.setup.target_resolution)),
        }))
    }
}

/// Paint for a swatch at a tint (0–100); `None` for the None colour.
pub fn paint_for(p: &Publication, c: &Color, tint: f64, depth: u8) -> Option<Paint> {
    match c.kind {
        ColorKind::None => None,
        ColorKind::Paper => Some(Paint::Rgb {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        }),
        ColorKind::Registration => Some(Paint::Cmyk {
            c: 1.0,
            m: 1.0,
            y: 1.0,
            k: 1.0,
            tint: tint / 100.0,
        }),
        ColorKind::Tint { base, percent } if depth < 8 => {
            let b = p.color(base)?;
            paint_for(p, b, tint * percent / 100.0, depth + 1)
        }
        _ => Some(Paint::from_color(c, tint)),
    }
}

fn decode_image(media_type: &str, data: &[u8]) -> Option<ImageData> {
    let fmt = match media_type {
        "image/jpeg" => {
            let img = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok()?;
            return Some(ImageData {
                width: img.width(),
                height: img.height(),
                source: ImageSource::Jpeg(data.to_vec()),
            });
        }
        "image/png" => image::ImageFormat::Png,
        "image/tiff" => image::ImageFormat::Tiff,
        "image/bmp" => image::ImageFormat::Bmp,
        "image/gif" => image::ImageFormat::Gif,
        _ => return None,
    };
    let img = image::load_from_memory_with_format(data, fmt)
        .ok()?
        .to_rgba8();
    Some(ImageData {
        width: img.width(),
        height: img.height(),
        source: ImageSource::Rgba8(img.into_raw()),
    })
}

fn placeholder(b: &Rect) -> DisplayItem {
    let grey = Paint::Rgb {
        r: 0.6,
        g: 0.6,
        b: 0.6,
    };
    let mut path = PathCmd::rect(b.x, b.y, b.width, b.height);
    path.extend([
        PathCmd::MoveTo(b.left(), b.top()),
        PathCmd::LineTo(b.right(), b.bottom()),
        PathCmd::MoveTo(b.right(), b.top()),
        PathCmd::LineTo(b.left(), b.bottom()),
    ]);
    DisplayItem::Path {
        path,
        fill: None,
        stroke: Some(PathStroke {
            width: 0.5,
            style: StrokeStyle::Solid,
            paint: grey,
        }),
    }
}

/// PageMaker's red "+" windowshade handle at the bottom centre of a block.
fn overset_marker(b: &Rect) -> DisplayItem {
    let (cx, cy, s) = (b.x + b.width / 2.0, b.bottom(), 4.0);
    let mut path = PathCmd::rect(cx - s, cy - s, 2.0 * s, 2.0 * s);
    path.extend([
        PathCmd::MoveTo(cx - s * 0.6, cy),
        PathCmd::LineTo(cx + s * 0.6, cy),
        PathCmd::MoveTo(cx, cy - s * 0.6),
        PathCmd::LineTo(cx, cy + s * 0.6),
    ]);
    DisplayItem::Path {
        path,
        fill: None,
        stroke: Some(PathStroke {
            width: 0.75,
            style: StrokeStyle::Solid,
            paint: Paint::Rgb {
                r: 0.85,
                g: 0.0,
                b: 0.0,
            },
        }),
    }
}

fn poly_path(points: &[Point], closed: bool) -> Vec<PathCmd> {
    let mut out = Vec::with_capacity(points.len() + 1);
    for (i, q) in points.iter().enumerate() {
        out.push(if i == 0 {
            PathCmd::MoveTo(q.x, q.y)
        } else {
            PathCmd::LineTo(q.x, q.y)
        });
    }
    if closed && !out.is_empty() {
        out.push(PathCmd::Close);
    }
    out
}

/// Bézier circle constant.
const KAPPA: f64 = 0.552_284_749_8;

fn ellipse_path(b: &Rect) -> Vec<PathCmd> {
    let (cx, cy, rx, ry) = (
        b.x + b.width / 2.0,
        b.y + b.height / 2.0,
        b.width / 2.0,
        b.height / 2.0,
    );
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        PathCmd::MoveTo(cx + rx, cy),
        PathCmd::CubicTo(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        PathCmd::CubicTo(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        PathCmd::CubicTo(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        PathCmd::CubicTo(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        PathCmd::Close,
    ]
}

fn rect_path(b: &Rect, corners: &CornerStyle) -> Vec<PathCmd> {
    let r = match corners {
        CornerStyle::Square => 0.0,
        CornerStyle::Rounded(r)
        | CornerStyle::Bevel(r)
        | CornerStyle::Inset(r)
        | CornerStyle::InverseRounded(r)
        | CornerStyle::Fancy(r) => r.min(b.width / 2.0).min(b.height / 2.0).max(0.0),
    };
    if r <= 0.0 {
        return PathCmd::rect(b.x, b.y, b.width, b.height);
    }
    let (l, t, rt, bt) = (b.left(), b.top(), b.right(), b.bottom());
    let k = r * (1.0 - KAPPA);
    vec![
        PathCmd::MoveTo(l + r, t),
        PathCmd::LineTo(rt - r, t),
        PathCmd::CubicTo(rt - k, t, rt, t + k, rt, t + r),
        PathCmd::LineTo(rt, bt - r),
        PathCmd::CubicTo(rt, bt - k, rt - k, bt, rt - r, bt),
        PathCmd::LineTo(l + r, bt),
        PathCmd::CubicTo(l + k, bt, l, bt - k, l, bt - r),
        PathCmd::LineTo(l, t + r),
        PathCmd::CubicTo(l, t + k, l + k, t, l + r, t),
        PathCmd::Close,
    ]
}

/// Stories that no text block (on a page or master) or footnote refers to.
pub fn unplaced_stories(p: &Publication) -> Vec<StoryId> {
    let mut used: Vec<StoryId> = Vec::new();
    let mut note = |items: &[Item]| {
        for i in items {
            i.walk(&mut |x| {
                if let Some(tb) = x.text_block() {
                    used.push(tb.story);
                }
            });
        }
    };
    for pg in &p.pages {
        note(&pg.items);
    }
    for m in &p.masters {
        if let Some(l) = &m.left {
            note(&l.items);
        }
        note(&m.right.items);
    }
    for s in &p.stories {
        used.extend(s.footnotes.iter().map(|f| f.story));
        for ii in &s.inline_items {
            ii.item.walk(&mut |x| {
                if let Some(tb) = x.text_block() {
                    used.push(tb.story);
                }
            });
        }
    }
    p.stories
        .iter()
        .map(|s| s.id)
        .filter(|id| !used.contains(id))
        .collect()
}

/// Autoflows every unplaced, non-empty story onto new pages after the
/// existing ones (or from the first page when it is empty).
pub fn place_unplaced_stories(p: &mut Publication, fonts: &FontSystem) -> Result<Vec<ItemId>> {
    let mut all = Vec::new();
    for sid in unplaced_stories(p) {
        if p.story(sid).is_none_or(|s| s.text.trim().is_empty()) {
            continue;
        }
        let first = match p.pages.iter().position(|pg| pg.items.is_empty()) {
            Some(i) if i + 1 == p.pages.len() || p.pages.len() == 1 => i,
            _ => p.pages.len(),
        };
        all.extend(autoflow(p, sid, fonts, first, 2000)?);
    }
    Ok(all)
}

/// Places `story` in new column-sized text blocks on the margin columns of
/// pages, starting with page `first_page` (index; pages are appended as
/// needed), threading the blocks — PageMaker's autoflow. Returns the blocks.
pub fn autoflow(
    p: &mut Publication,
    story: StoryId,
    fonts: &FontSystem,
    first_page: usize,
    max_pages: usize,
) -> Result<Vec<ItemId>> {
    if p.story(story).is_none() {
        return Err(ConvertError::Invalid(format!("unknown story {story}")));
    }
    let font_map = FontMap::from_publication(p);
    let paras = story_paragraphs(p, story);
    let total = p.story(story).map_or(0, |s| s.text.len());
    let mut ctx = LayoutContext::new(fonts, &font_map);
    let lang = p.prefs.hyphenation_language.clone();
    ctx.default_language = Some(&lang);
    let mut ids = Vec::new();
    let mut offset = 0;
    let mut page_idx = first_page;
    let mut stalled = 0;
    let mut placed_pages = 0;
    loop {
        while p.pages.len() <= page_idx {
            p.add_page();
        }
        let number = p.pages[page_idx].number;
        let page_id = p.pages[page_idx].id;
        let before = offset;
        let mut done = false;
        for col in p.setup.column_rects(number) {
            let cb = ColumnBox {
                x: col.x,
                y: col.y,
                width: col.width,
                height: col.height,
            };
            let flow = flow_story(&ctx, &paras, &[cb], offset, VerticalAlign::Top)?;
            let mut tb = TextBlock::new(story);
            tb.columns.count = 1;
            tb.text_range_start = offset;
            let end = flow.overset_from.unwrap_or(total);
            tb.text_range_len = end.saturating_sub(offset);
            let item = Item::new(
                ItemId(0),
                Publication::DEFAULT_LAYER,
                ItemKind::TextBlock(tb),
                col,
            );
            ids.push(p.add_item(page_id, item)?);
            match flow.overset_from {
                Some(o) => offset = o,
                None => {
                    done = true;
                    break;
                }
            }
        }
        placed_pages += 1;
        if done {
            break;
        }
        if offset == before {
            stalled += 1;
        } else {
            stalled = 0;
        }
        if stalled >= 2 || placed_pages >= max_pages {
            p.metadata.import_warnings.push(format!(
                "autoflow stopped after {placed_pages} page(s); story {story} is overset"
            ));
            break;
        }
        page_idx += 1;
    }
    if ids.len() > 1 {
        p.thread_blocks(&ids)?;
    }
    Ok(ids)
}
