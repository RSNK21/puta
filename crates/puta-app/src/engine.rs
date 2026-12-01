//! Text engine glue: puta-text layout of stories into text blocks, cached per
//! document revision, plus a tiny-skia glyph rasteriser for painting blocks.

use std::collections::HashMap;

use egui::ColorImage;
use puta_core::document::ItemId;
use puta_core::document::{ColorId, Item, Rect, StoryId, TextBlock, VerticalAlignment};
use puta_core::Publication;
use puta_text::compose::GlyphRun;
use puta_text::flow::{flow_story, ColumnBox, FlowResult, VerticalAlign};
use puta_text::fonts::{FontSystem, PathCommand};
use puta_text::input::{story_paragraphs, FontMap, LayoutContext};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

const FONTS: [&[u8]; 5] = [
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansKannada-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansDevanagari-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansTamil-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansTelugu-Regular.ttf"),
];

pub struct TextEngine {
    pub fonts: FontSystem,
}

impl TextEngine {
    pub fn new() -> Self {
        let mut fonts = FontSystem::with_system_fonts();
        for f in FONTS {
            fonts.load_font_data(f.to_vec());
        }
        Self { fonts }
    }

    pub fn families(&self) -> Vec<String> {
        self.fonts.families()
    }
}

/// Result of flowing a story into one block of its thread.
#[derive(Clone, Debug)]
pub struct BlockFlow {
    pub flow: FlowResult,
    pub start: usize,
    /// Story text continues past this block and no further block exists.
    pub overset: bool,
    pub has_next: bool,
}

#[derive(Default)]
pub struct FlowCache {
    rev: u64,
    blocks: HashMap<ItemId, BlockFlow>,
}

pub fn column_boxes(item: &Item, tb: &TextBlock) -> Vec<ColumnBox> {
    let r = Rect::new(0.0, 0.0, item.bounds.width, item.bounds.height).inset(&tb.inset);
    tb.columns
        .split(&r)
        .into_iter()
        .map(|c| ColumnBox {
            x: c.x,
            y: c.y,
            width: c.width,
            height: c.height,
        })
        .collect()
}

fn valign(v: VerticalAlignment) -> VerticalAlign {
    match v {
        VerticalAlignment::Top => VerticalAlign::Top,
        VerticalAlignment::Center => VerticalAlign::Center,
        VerticalAlignment::Bottom => VerticalAlign::Bottom,
        VerticalAlignment::Justify => VerticalAlign::Justify,
    }
}

impl FlowCache {
    /// Flow of a text block item, computing the whole thread on a miss.
    pub fn block(
        &mut self,
        engine: &TextEngine,
        publ: &Publication,
        rev: u64,
        id: ItemId,
    ) -> Option<&BlockFlow> {
        if self.rev != rev {
            self.blocks.clear();
            self.rev = rev;
        }
        if !self.blocks.contains_key(&id) {
            let story = publ.find_item(id)?.text_block()?.story;
            self.compute_story(engine, publ, story);
            if !self.blocks.contains_key(&id) {
                self.compute_chain(engine, publ, story, vec![id]);
            }
        }
        self.blocks.get(&id)
    }

    fn compute_story(&mut self, engine: &TextEngine, publ: &Publication, story: StoryId) {
        let chain = publ.story_blocks(story);
        self.compute_chain(engine, publ, story, chain);
    }

    fn compute_chain(
        &mut self,
        engine: &TextEngine,
        publ: &Publication,
        story: StoryId,
        chain: Vec<ItemId>,
    ) {
        let paras = story_paragraphs(publ, story);
        let map = FontMap::from_publication(publ);
        let ctx = LayoutContext::new(&engine.fonts, &map);
        let mut start = 0;
        let n = chain.len();
        for (i, id) in chain.into_iter().enumerate() {
            let Some(item) = publ.find_item(id) else {
                continue;
            };
            let Some(tb) = item.text_block() else {
                continue;
            };
            let boxes = column_boxes(item, tb);
            let flow = flow_story(&ctx, &paras, &boxes, start, valign(tb.vertical_alignment))
                .unwrap_or_default();
            let end = flow.end_offset;
            let overset = i + 1 == n && flow.overset_from.is_some();
            self.blocks.insert(
                id,
                BlockFlow {
                    start,
                    overset,
                    has_next: i + 1 < n,
                    flow,
                },
            );
            start = end;
        }
    }
}

pub fn color_rgb(publ: &Publication, id: ColorId, tint: f64) -> [u8; 3] {
    let rgb = publ.color(id).map_or([0.0; 3], |c| c.value.to_rgb());
    let t = (tint / 100.0).clamp(0.0, 1.0);
    let f = |v: f64| ((1.0 - t + v * t).clamp(0.0, 1.0) * 255.0).round() as u8;
    [f(rgb[0]), f(rgb[1]), f(rgb[2])]
}

fn push_path(
    pb: &mut PathBuilder,
    cmds: &[PathCommand],
    x0: f64,
    y0: f64,
    sx: f64,
    italic: bool,
    s: f32,
) {
    let tx = |x: f64, y: f64| {
        (
            (x0 + x * sx + if italic { -0.2 * y } else { 0.0 }) as f32 * s,
            (y0 + y) as f32 * s,
        )
    };
    for c in cmds {
        match *c {
            PathCommand::MoveTo(x, y) => {
                let p = tx(x, y);
                pb.move_to(p.0, p.1);
            }
            PathCommand::LineTo(x, y) => {
                let p = tx(x, y);
                pb.line_to(p.0, p.1);
            }
            PathCommand::QuadTo(a, b, x, y) => {
                let (c1, p) = (tx(a, b), tx(x, y));
                pb.quad_to(c1.0, c1.1, p.0, p.1);
            }
            PathCommand::CurveTo(a, b, c, d, x, y) => {
                let (c1, c2, p) = (tx(a, b), tx(c, d), tx(x, y));
                pb.cubic_to(c1.0, c1.1, c2.0, c2.1, p.0, p.1);
            }
            PathCommand::Close => pb.close(),
        }
    }
}

fn paint_rgb(rgb: [u8; 3]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
    p.anti_alias = true;
    p
}

fn draw_run(pm: &mut Pixmap, engine: &TextEngine, publ: &Publication, run: &GlyphRun, s: f32) {
    let rgb = color_rgb(publ, run.color, run.tint);
    let paint = paint_rgb(rgb);
    let mut pen = run.x;
    for g in &run.glyphs {
        if let Some(cmds) = engine
            .fonts
            .glyph_outline(run.font_id, g.glyph_id, run.size)
        {
            let mut pb = PathBuilder::new();
            push_path(
                &mut pb,
                &cmds,
                pen + g.x_offset,
                run.baseline + g.y_offset,
                if run.scale_x > 0.0 { run.scale_x } else { 1.0 },
                run.synthetic_italic,
                s,
            );
            if let Some(path) = pb.finish() {
                pm.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                if run.synthetic_bold {
                    let st = Stroke {
                        width: (run.size as f32 * 0.03 * s).max(0.3),
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &st, Transform::identity(), None);
                }
            }
        }
        pen += g.x_advance;
    }
    let w = (pen - run.x) as f32;
    let line = |pm: &mut Pixmap, dy: f64| {
        let th = (run.size as f32 * 0.05).max(0.5);
        let y = (run.baseline + dy) as f32;
        if let Some(r) = tiny_skia::Rect::from_xywh(run.x as f32 * s, y * s, w * s, th * s) {
            pm.fill_rect(r, &paint, Transform::identity(), None);
        }
    };
    if run.underline {
        line(pm, run.size * 0.12);
    }
    if run.strikethrough {
        line(pm, -run.size * 0.3);
    }
}

/// Rasterises a block's flowed text in item-local space at `s` pixels per point.
pub fn raster_block(
    engine: &TextEngine,
    publ: &Publication,
    size: (f64, f64),
    flow: &FlowResult,
    s: f32,
) -> Option<ColorImage> {
    let mut s = s.max(0.05);
    let max_dim = (size.0.max(size.1) as f32 * s).max(1.0);
    if max_dim > 4096.0 {
        s *= 4096.0 / max_dim;
    }
    let (w, h) = (
        (size.0 as f32 * s).ceil().max(1.0) as u32,
        (size.1 as f32 * s).ceil().max(1.0) as u32,
    );
    let mut pm = Pixmap::new(w, h)?;
    for pl in &flow.lines {
        for run in &pl.line.runs {
            draw_run(&mut pm, engine, publ, run, s);
        }
    }
    for r in &flow.rules {
        let paint = paint_rgb(color_rgb(publ, r.rule.color, r.rule.tint));
        if let Some(rc) = tiny_skia::Rect::from_xywh(
            r.x0 as f32 * s,
            r.y as f32 * s,
            ((r.x1 - r.x0) as f32 * s).max(1.0),
            (r.rule.width as f32 * s).max(1.0),
        ) {
            pm.fill_rect(rc, &paint, Transform::identity(), None);
        }
    }
    Some(ColorImage::from_rgba_premultiplied(
        [w as usize, h as usize],
        pm.data(),
    ))
}
