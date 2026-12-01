//! On-screen rasterisation with tiny-skia.

use std::collections::HashMap;

use puta_core::document::{Affine, Rect};
use tiny_skia::{
    FillRule, FilterQuality, LineCap, Mask, Paint as SkPaint, Path, PathBuilder, Pattern, Pixmap,
    PixmapPaint, SpreadMode, Stroke, StrokeDash, Transform,
};

use crate::display::{
    DisplayItem, DisplayList, GlyphItem, GroupItem, ImageData, ImageItem, ImageSource, Paint,
    PathCmd, PathStroke,
};
use crate::error::RenderError;
use crate::stroke::stroke_layers;

const MAX_DIM: u32 = 16_384;

/// Paint `list` at `scale` pixels per point. `viewport` (page points) selects
/// a sub-rectangle; `None` renders the whole page.
pub fn render_to_pixmap(
    list: &DisplayList,
    scale: f32,
    viewport: Option<Rect>,
) -> Result<Pixmap, RenderError> {
    let vp = viewport.unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        width: list.width_pt,
        height: list.height_pt,
    });
    let w = (vp.width * scale as f64).ceil();
    let h = (vp.height * scale as f64).ceil();
    if !(w >= 1.0 && h >= 1.0 && w <= MAX_DIM as f64 && h <= MAX_DIM as f64) {
        return Err(RenderError::PixmapSize(
            w.clamp(0.0, u32::MAX as f64) as u32,
            h.clamp(0.0, u32::MAX as f64) as u32,
        ));
    }
    let mut pixmap =
        Pixmap::new(w as u32, h as u32).ok_or(RenderError::PixmapSize(w as u32, h as u32))?;
    let bg = list
        .background
        .as_ref()
        .map(|p| p.to_rgb())
        .unwrap_or([1.0, 1.0, 1.0]);
    pixmap.fill(color(bg, 1.0));

    let base = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        -(vp.x as f32) * scale,
        -(vp.y as f32) * scale,
    );
    let mut r = Renderer {
        faces: HashMap::new(),
        glyphs: HashMap::new(),
        images: HashMap::new(),
    };
    r.draw_items(&mut pixmap, &list.items, base, None);
    Ok(pixmap)
}

fn color(rgb: [f64; 3], alpha: f64) -> tiny_skia::Color {
    let c = |v: f64| v.clamp(0.0, 1.0) as f32;
    tiny_skia::Color::from_rgba(c(rgb[0]), c(rgb[1]), c(rgb[2]), c(alpha))
        .unwrap_or(tiny_skia::Color::BLACK)
}

fn affine(a: &Affine) -> Transform {
    Transform::from_row(
        a.a as f32, a.b as f32, a.c as f32, a.d as f32, a.e as f32, a.f as f32,
    )
}

fn build_path(cmds: &[PathCmd]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for c in cmds {
        match *c {
            PathCmd::MoveTo(x, y) => pb.move_to(x as f32, y as f32),
            PathCmd::LineTo(x, y) => pb.line_to(x as f32, y as f32),
            PathCmd::QuadTo(a, b, x, y) => pb.quad_to(a as f32, b as f32, x as f32, y as f32),
            PathCmd::CubicTo(a, b, c, d, x, y) => {
                pb.cubic_to(a as f32, b as f32, c as f32, d as f32, x as f32, y as f32)
            }
            PathCmd::Close => pb.close(),
        }
    }
    pb.finish()
}

type FontKey = (usize, u32);

struct Renderer<'a> {
    faces: HashMap<FontKey, Option<ttf_parser::Face<'a>>>,
    /// Outline of each glyph scaled to a 1-unit em, y up.
    glyphs: HashMap<(FontKey, u16), Option<Path>>,
    images: HashMap<usize, Option<Pixmap>>,
}

struct Outliner(PathBuilder);

impl ttf_parser::OutlineBuilder for Outliner {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

impl<'a> Renderer<'a> {
    fn draw_items(
        &mut self,
        pm: &mut Pixmap,
        items: &'a [DisplayItem],
        ts: Transform,
        mask: Option<&Mask>,
    ) {
        for item in items {
            match item {
                DisplayItem::Path { path, fill, stroke } => {
                    self.draw_path(pm, path, fill.as_ref(), stroke.as_ref(), ts, mask)
                }
                DisplayItem::Glyphs(g) => self.draw_glyphs(pm, g, ts, mask),
                DisplayItem::Image(i) => self.draw_image(pm, i, ts, mask),
                DisplayItem::Group(g) => self.draw_group(pm, g, ts, mask),
            }
        }
    }

    fn draw_path(
        &mut self,
        pm: &mut Pixmap,
        cmds: &[PathCmd],
        fill: Option<&Paint>,
        stroke: Option<&PathStroke>,
        ts: Transform,
        mask: Option<&Mask>,
    ) {
        if let Some(fill) = fill {
            if let Some(path) = build_path(cmds) {
                pm.fill_path(&path, &paint(fill), FillRule::Winding, ts, mask);
            }
        }
        if let Some(s) = stroke {
            for layer in stroke_layers(cmds, s.width, &s.style) {
                let Some(path) = build_path(&layer.path) else {
                    continue;
                };
                let mut st = Stroke {
                    width: layer.width as f32,
                    ..Stroke::default()
                };
                if layer.round_caps {
                    st.line_cap = LineCap::Round;
                }
                if !layer.dash.is_empty() {
                    let arr: Vec<f32> = layer.dash.iter().map(|v| *v as f32).collect();
                    // Odd-length arrays repeat per the PDF convention.
                    let arr = if arr.len() % 2 == 1 {
                        arr.iter().chain(arr.iter()).copied().collect()
                    } else {
                        arr
                    };
                    st.dash = StrokeDash::new(arr, 0.0);
                }
                pm.stroke_path(&path, &paint(&s.paint), &st, ts, mask);
            }
        }
    }

    fn glyph_path(&mut self, item: &'a GlyphItem, id: u16) -> Option<Path> {
        let key = item.font.key();
        if let Some(p) = self.glyphs.get(&(key, id)) {
            return p.clone();
        }
        let face = self
            .faces
            .entry(key)
            .or_insert_with(|| ttf_parser::Face::parse(&item.font.bytes, item.font.index).ok())
            .as_ref();
        let path = face.and_then(|f| {
            let upem = f.units_per_em() as f32;
            let mut o = Outliner(PathBuilder::new());
            f.outline_glyph(ttf_parser::GlyphId(id), &mut o)?;
            o.0.finish()?
                .transform(Transform::from_scale(1.0 / upem, 1.0 / upem))
        });
        self.glyphs.insert((key, id), path.clone());
        path
    }

    fn draw_glyphs(
        &mut self,
        pm: &mut Pixmap,
        g: &'a GlyphItem,
        ts: Transform,
        mask: Option<&Mask>,
    ) {
        let sk = paint(&g.paint);
        let size = g.size as f32;
        for glyph in &g.glyphs {
            let Some(path) = self.glyph_path(g, glyph.id) else {
                continue;
            };
            // em space (y up) → page: flip y, scale by size and x-scale, skew.
            let local = Transform::from_row(
                size * g.scale_x as f32,
                0.0,
                g.skew as f32 * size,
                -size,
                glyph.x as f32,
                glyph.y as f32,
            );
            pm.fill_path(&path, &sk, FillRule::Winding, ts.pre_concat(local), mask);
        }
    }

    fn image_pixmap(&mut self, data: &ImageData) -> Option<&Pixmap> {
        let key = data as *const ImageData as usize;
        self.images
            .entry(key)
            .or_insert_with(|| decode_pixmap(data))
            .as_ref()
    }

    fn draw_image(
        &mut self,
        pm: &mut Pixmap,
        img: &'a ImageItem,
        ts: Transform,
        mask: Option<&Mask>,
    ) {
        let clip = img.clip.as_deref().and_then(|c| clip_mask(pm, c, ts, mask));
        let mask = clip.as_ref().or(mask);
        let Some(src) = self.image_pixmap(&img.data) else {
            return;
        };
        let (w, h) = (src.width() as f32, src.height() as f32);
        let paint = SkPaint {
            anti_alias: true,
            shader: Pattern::new(
                src.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bicubic,
                1.0,
                Transform::from_scale(1.0 / w, 1.0 / h),
            ),
            ..SkPaint::default()
        };
        let Some(rect) = tiny_skia::Rect::from_xywh(0.0, 0.0, 1.0, 1.0) else {
            return;
        };
        pm.fill_rect(rect, &paint, ts.pre_concat(affine(&img.transform)), mask);
    }

    fn draw_group(
        &mut self,
        pm: &mut Pixmap,
        g: &'a GroupItem,
        ts: Transform,
        mask: Option<&Mask>,
    ) {
        let clip = g.clip.as_deref().and_then(|c| clip_mask(pm, c, ts, mask));
        let mask = clip.as_ref().or(mask);
        let inner = ts.pre_concat(affine(&g.transform));
        if g.opacity >= 1.0 {
            self.draw_items(pm, &g.items, inner, mask);
            return;
        }
        let Some(mut layer) = Pixmap::new(pm.width(), pm.height()) else {
            return;
        };
        self.draw_items(&mut layer, &g.items, inner, None);
        let pp = PixmapPaint {
            opacity: g.opacity.clamp(0.0, 1.0) as f32,
            ..PixmapPaint::default()
        };
        pm.draw_pixmap(0, 0, layer.as_ref(), &pp, Transform::identity(), mask);
    }
}

/// A mask for `cmds` intersected with the enclosing mask.
fn clip_mask(pm: &Pixmap, cmds: &[PathCmd], ts: Transform, outer: Option<&Mask>) -> Option<Mask> {
    let path = build_path(cmds)?;
    let mut m = match outer {
        Some(o) => o.clone(),
        None => {
            let mut m = Mask::new(pm.width(), pm.height())?;
            m.fill_path(
                &PathBuilder::from_rect(tiny_skia::Rect::from_xywh(
                    0.0,
                    0.0,
                    pm.width() as f32,
                    pm.height() as f32,
                )?),
                FillRule::Winding,
                false,
                Transform::identity(),
            );
            m
        }
    };
    m.intersect_path(&path, FillRule::Winding, true, ts);
    Some(m)
}

fn paint(p: &Paint) -> SkPaint<'static> {
    let mut sk = SkPaint {
        anti_alias: true,
        ..SkPaint::default()
    };
    sk.set_color(color(p.to_rgb(), 1.0));
    sk
}

fn decode_pixmap(d: &ImageData) -> Option<Pixmap> {
    let (w, h, rgba) = match &d.source {
        ImageSource::Rgba8(px) => {
            if px.len() as u64 != d.width as u64 * d.height as u64 * 4 {
                return None;
            }
            (d.width, d.height, px.clone())
        }
        ImageSource::Jpeg(b) | ImageSource::Png(b) => {
            let img = image::load_from_memory(b).ok()?.to_rgba8();
            (img.width(), img.height(), img.into_raw())
        }
    };
    let mut pm = Pixmap::new(w, h)?;
    for (dst, src) in pm.pixels_mut().iter_mut().zip(rgba.as_chunks::<4>().0) {
        *dst = tiny_skia::ColorU8::from_rgba(src[0], src[1], src[2], src[3]).premultiply();
    }
    Some(pm)
}
