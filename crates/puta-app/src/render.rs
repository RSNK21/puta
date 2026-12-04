//! Page painting. `PageRenderer` is the seam where the raster renderer from
//! `puta-render` can replace the egui-painter implementation.

use std::collections::HashMap;

use egui::epaint::{Mesh, Vertex};
use egui::{Color32, Context, Painter, Pos2, Shape, Stroke, TextureHandle, TextureOptions, Vec2};
use puta_core::document::*;
use puta_core::Publication;

use crate::engine::{color_rgb, raster_block, FlowCache, TextEngine};
use crate::view::ViewTx;

pub trait PageRenderer {
    /// Paints one item (recursing into groups) at page origin `origin`.
    fn paint_item(
        &mut self,
        painter: &Painter,
        tx: &ViewTx,
        publ: &Publication,
        item: &Item,
        origin: Vec2,
    );
}

pub struct EguiRenderer<'a> {
    pub ctx: &'a Context,
    pub engine: &'a TextEngine,
    pub flows: &'a mut FlowCache,
    pub tex: &'a mut HashMap<(ItemId, u32), TextureHandle>,
    pub images: &'a mut HashMap<ImageId, Option<TextureHandle>>,
    pub rev: u64,
    pub show_nonprinting: bool,
}

pub fn c32(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn ellipse_points(r: &Rect) -> Vec<Point> {
    let c = r.center();
    (0..72)
        .map(|i| {
            let a = i as f64 / 72.0 * std::f64::consts::TAU;
            Point::new(
                c.x + a.cos() * r.width / 2.0,
                c.y + a.sin() * r.height / 2.0,
            )
        })
        .collect()
}

fn rounded_rect_points(r: &Rect, rad: f64) -> Vec<Point> {
    let rad = rad.min(r.width / 2.0).min(r.height / 2.0).max(0.0);
    if rad <= 0.0 {
        return r.corners().to_vec();
    }
    let mut v = Vec::new();
    let corners = [
        (r.right() - rad, r.top() + rad, -90.0),
        (r.right() - rad, r.bottom() - rad, 0.0),
        (r.left() + rad, r.bottom() - rad, 90.0),
        (r.left() + rad, r.top() + rad, 180.0),
    ];
    for (cx, cy, a0) in corners {
        for k in 0..=8 {
            let a = (a0 + k as f64 * 90.0 / 8.0).to_radians();
            v.push(Point::new(cx + a.cos() * rad, cy + a.sin() * rad));
        }
    }
    v
}

/// Regular polygon or star inscribed in `r`.
pub fn regular_polygon(r: &Rect, sides: u32, star_pct: f64) -> Vec<Point> {
    let n = sides.max(3);
    let c = r.center();
    let inner = (1.0 - star_pct / 100.0).clamp(0.05, 1.0);
    let steps = if star_pct > 0.0 { n * 2 } else { n };
    (0..steps)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + i as f64 / steps as f64 * std::f64::consts::TAU;
            let k = if star_pct > 0.0 && i % 2 == 1 {
                inner
            } else {
                1.0
            };
            Point::new(
                c.x + a.cos() * r.width / 2.0 * k,
                c.y + a.sin() * r.height / 2.0 * k,
            )
        })
        .collect()
}

fn fill_color(publ: &Publication, f: &Fill) -> Option<Color32> {
    match f.pattern {
        FillPattern::None => None,
        FillPattern::Paper => Some(Color32::WHITE),
        FillPattern::Solid => Some(c32(color_rgb(publ, f.color, f.tint))),
        _ => Some(c32(color_rgb(publ, f.color, f.tint * 0.35))),
    }
}

fn stroke_of(publ: &Publication, s: &Stroke_, zoom: f32) -> Option<Stroke> {
    if matches!(s.style, StrokeStyle::None) || s.width <= 0.0 {
        return None;
    }
    Some(Stroke::new(
        (s.width as f32 * zoom).max(1.0),
        c32(color_rgb(publ, s.color, s.tint)),
    ))
}

type Stroke_ = puta_core::document::Stroke;

fn fill_polygon(painter: &Painter, pts: &[Pos2], convex: bool, color: Color32) {
    if pts.len() < 3 {
        return;
    }
    if convex {
        painter.add(Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
        return;
    }
    let c = pts.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / pts.len() as f32;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c.to_pos2(), color);
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

fn outline(painter: &Painter, pts: &[Pos2], closed: bool, stroke: Stroke, style: &StrokeStyle) {
    let mut v = pts.to_vec();
    if closed {
        if let Some(f) = v.first().copied() {
            v.push(f);
        }
    }
    let w = stroke.width;
    match style {
        StrokeStyle::Dashed => {
            painter.extend(Shape::dashed_line(&v, stroke, w * 4.0, w * 3.0));
        }
        StrokeStyle::Dotted | StrokeStyle::SquareDots => {
            painter.extend(Shape::dashed_line(&v, stroke, w, w * 2.0));
        }
        _ => {
            painter.add(Shape::line(v, stroke));
        }
    }
}

impl EguiRenderer<'_> {
    fn paint_text(
        &mut self,
        painter: &Painter,
        tx: &ViewTx,
        publ: &Publication,
        item: &Item,
        origin: Vec2,
    ) {
        let Some(bf) = self.flows.block(self.engine, publ, self.rev, item.id) else {
            return;
        };
        let ppp = self.ctx.pixels_per_point();
        let s = tx.zoom * ppp;
        let key = (item.id, (s * 8.0).round() as u32);
        if !self.tex.contains_key(&key) {
            let Some(img) = raster_block(
                self.engine,
                publ,
                (item.bounds.width, item.bounds.height),
                &bf.flow,
                s,
            ) else {
                return;
            };
            if self.tex.len() > 96 {
                self.tex.clear();
            }
            let name = format!("blk{}-{}", item.id, key.1);
            self.tex.insert(
                key,
                self.ctx.load_texture(name, img, TextureOptions::LINEAR),
            );
        }
        let tex = &self.tex[&key];
        let aff = item.transform.to_affine(&item.bounds);
        let b = &item.bounds;
        let corners = [
            (Point::new(b.left(), b.top()), Pos2::new(0.0, 0.0)),
            (Point::new(b.right(), b.top()), Pos2::new(1.0, 0.0)),
            (Point::new(b.right(), b.bottom()), Pos2::new(1.0, 1.0)),
            (Point::new(b.left(), b.bottom()), Pos2::new(0.0, 1.0)),
        ];
        let mut mesh = Mesh::with_texture(tex.id());
        for (p, uv) in corners {
            mesh.vertices.push(Vertex {
                pos: tx.affine_point(&aff, p, origin),
                uv,
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    }
}

impl EguiRenderer<'_> {
    fn image_texture(&mut self, publ: &Publication, id: ImageId) -> Option<TextureHandle> {
        if let Some(t) = self.images.get(&id) {
            return t.clone();
        }
        let tex = publ
            .images
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| image::load_from_memory(&a.data).ok())
            .map(|img| {
                let img = if img.width().max(img.height()) > 2048 {
                    img.thumbnail(2048, 2048)
                } else {
                    img
                };
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.ctx
                    .load_texture(format!("img{id}"), ci, TextureOptions::LINEAR)
            });
        self.images.insert(id, tex.clone());
        tex
    }

    /// Draws a placed graphic: the full image lies at `r.content_bounds`,
    /// `clip` (the item or frame bounds) crops it.
    #[allow(clippy::too_many_arguments)]
    fn paint_image(
        &mut self,
        painter: &Painter,
        tx: &ViewTx,
        publ: &Publication,
        item: &Item,
        r: &ImageRef,
        clip: Rect,
        origin: Vec2,
    ) -> bool {
        let Some(tex) = r.image.and_then(|id| self.image_texture(publ, id)) else {
            return false;
        };
        let cb = if r.content_bounds.width > 0.0 && r.content_bounds.height > 0.0 {
            r.content_bounds
        } else {
            clip
        };
        let (l, t) = (clip.left().max(cb.left()), clip.top().max(cb.top()));
        let (rt, b) = (clip.right().min(cb.right()), clip.bottom().min(cb.bottom()));
        if rt <= l || b <= t {
            return true;
        }
        let uv = |x: f64, y: f64| {
            Pos2::new(
                ((x - cb.x) / cb.width) as f32,
                ((y - cb.y) / cb.height) as f32,
            )
        };
        let aff = item.transform.to_affine(&item.bounds);
        let mut mesh = Mesh::with_texture(tex.id());
        for (x, y) in [(l, t), (rt, t), (rt, b), (l, b)] {
            mesh.vertices.push(Vertex {
                pos: tx.affine_point(&aff, Point::new(x, y), origin),
                uv: uv(x, y),
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
        true
    }
}

impl PageRenderer for EguiRenderer<'_> {
    fn paint_item(
        &mut self,
        painter: &Painter,
        tx: &ViewTx,
        publ: &Publication,
        item: &Item,
        origin: Vec2,
    ) {
        if item.non_printing && !self.show_nonprinting {
            return;
        }
        if publ.layers.iter().any(|l| l.id == item.layer && !l.visible) {
            return;
        }
        let aff = item.transform.to_affine(&item.bounds);
        let to_s = |pts: &[Point]| -> Vec<Pos2> {
            pts.iter()
                .map(|p| tx.affine_point(&aff, *p, origin))
                .collect()
        };
        let z = tx.zoom;
        let b = item.bounds;
        match &item.kind {
            ItemKind::Group(children) => {
                for c in children {
                    self.paint_item(painter, tx, publ, c, origin);
                }
            }
            ItemKind::Line(l) => {
                let pts = to_s(&[l.start, l.end]);
                if let Some(st) = stroke_of(publ, &l.stroke, z) {
                    outline(painter, &pts, false, st, &l.stroke.style);
                }
            }
            ItemKind::Rect(r) => {
                let rad = match r.corners {
                    CornerStyle::Rounded(v)
                    | CornerStyle::Bevel(v)
                    | CornerStyle::Inset(v)
                    | CornerStyle::InverseRounded(v)
                    | CornerStyle::Fancy(v) => v,
                    CornerStyle::Square => 0.0,
                };
                let pts = to_s(&rounded_rect_points(&b, rad));
                if let Some(c) = fill_color(publ, &r.fill) {
                    fill_polygon(painter, &pts, true, c);
                }
                if let Some(st) = stroke_of(publ, &r.stroke, z) {
                    outline(painter, &pts, true, st, &r.stroke.style);
                }
            }
            ItemKind::Ellipse(e) => {
                let pts = to_s(&ellipse_points(&b));
                if let Some(c) = fill_color(publ, &e.fill) {
                    fill_polygon(painter, &pts, true, c);
                }
                if let Some(st) = stroke_of(publ, &e.stroke, z) {
                    outline(painter, &pts, true, st, &e.stroke.style);
                }
            }
            ItemKind::Polygon(p) => {
                let local = if p.points.len() >= 3 {
                    p.points.clone()
                } else {
                    regular_polygon(&b, p.sides.unwrap_or(5), p.star_inset_pct)
                };
                let pts = to_s(&local);
                if p.closed || p.points.len() < 3 {
                    if let Some(c) = fill_color(publ, &p.fill) {
                        fill_polygon(painter, &pts, false, c);
                    }
                }
                if let Some(st) = stroke_of(publ, &p.stroke, z) {
                    outline(
                        painter,
                        &pts,
                        p.closed || p.points.len() < 3,
                        st,
                        &p.stroke.style,
                    );
                }
            }
            ItemKind::Frame(f) => {
                let local = match &f.shape {
                    FrameShape::Rect => b.corners().to_vec(),
                    FrameShape::Ellipse => ellipse_points(&b),
                    FrameShape::Polygon(p) => p.clone(),
                };
                let pts = to_s(&local);
                if let Some(c) = fill_color(publ, &f.fill) {
                    fill_polygon(painter, &pts, !matches!(f.shape, FrameShape::Polygon(_)), c);
                }
                let st = stroke_of(publ, &f.stroke, z)
                    .unwrap_or(Stroke::new(1.0, Color32::from_rgb(0x60, 0x60, 0x60)));
                outline(painter, &pts, true, st, &f.stroke.style);
                match &f.content {
                    Some(FrameContent::Text(_)) => self.paint_text(painter, tx, publ, item, origin),
                    Some(FrameContent::Image(r))
                        if self.paint_image(painter, tx, publ, item, r, b, origin) => {}
                    _ => {
                        let cs = to_s(&b.corners());
                        let thin = Stroke::new(1.0, Color32::from_rgb(0x80, 0x80, 0x80));
                        painter.line_segment([cs[0], cs[2]], thin);
                        painter.line_segment([cs[1], cs[3]], thin);
                    }
                }
            }
            ItemKind::Image(r) if self.paint_image(painter, tx, publ, item, r, b, origin) => {}
            ItemKind::Image(_) => {
                let cs = to_s(&b.corners());
                let st = Stroke::new(1.0, Color32::from_rgb(0x40, 0x40, 0x90));
                outline(painter, &cs, true, st, &StrokeStyle::Solid);
                painter.line_segment([cs[0], cs[2]], st);
                painter.line_segment([cs[1], cs[3]], st);
            }
            ItemKind::TextBlock(_) => self.paint_text(painter, tx, publ, item, origin),
        }
    }
}
