//! Screen/world transform for the publication window.

use egui::{Pos2, Rect as ERect, Vec2};
use puta_core::document::{Affine, Point, Rect};

/// Maps pasteboard ("world") points to screen pixels.
#[derive(Clone, Copy, Debug)]
pub struct ViewTx {
    /// Top-left of the canvas on screen.
    pub origin: Pos2,
    /// World point shown at the canvas' top-left.
    pub scroll: Vec2,
    /// Screen points per world point.
    pub zoom: f32,
}

impl ViewTx {
    pub fn to_screen(self, w: Vec2) -> Pos2 {
        self.origin + (w - self.scroll) * self.zoom
    }
    pub fn to_world(self, s: Pos2) -> Vec2 {
        (s - self.origin) / self.zoom + self.scroll
    }
    pub fn rect_to_screen(&self, r: &Rect, origin: Vec2) -> ERect {
        ERect::from_min_size(
            self.to_screen(origin + Vec2::new(r.x as f32, r.y as f32)),
            Vec2::new(r.width as f32, r.height as f32) * self.zoom,
        )
    }
    /// Applies an item affine, then the page origin, then the view.
    pub fn affine_point(&self, a: &Affine, p: Point, origin: Vec2) -> Pos2 {
        let q = a.apply(p);
        self.to_screen(origin + Vec2::new(q.x as f32, q.y as f32))
    }
}

pub const ZOOM_LEVELS: [f32; 12] = [
    0.10, 0.25, 0.375, 0.50, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0,
];

pub fn next_zoom(z: f32, up: bool) -> f32 {
    if up {
        ZOOM_LEVELS
            .iter()
            .copied()
            .find(|l| *l > z * 1.001)
            .unwrap_or(8.0)
    } else {
        ZOOM_LEVELS
            .iter()
            .rev()
            .copied()
            .find(|l| *l < z * 0.999)
            .unwrap_or(0.1)
    }
}
