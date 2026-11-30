//! Points, rectangles and affine transforms. Coordinates are PostScript points,
//! origin at the top-left of the page, y increasing downward.

use serde::{Deserialize, Serialize};

/// A point in page coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Horizontal position.
    pub x: f64,
    /// Vertical position (down is positive).
    pub y: f64,
}

impl Point {
    /// Creates a point.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Distance to another point.
    pub fn distance(self, o: Point) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }
}

impl std::ops::Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        Point::new(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }
}

/// Distances from each edge of a box, used for margins, insets and standoffs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Insets {
    /// Top edge.
    pub top: f64,
    /// Left edge.
    pub left: f64,
    /// Bottom edge.
    pub bottom: f64,
    /// Right edge.
    pub right: f64,
}

impl Insets {
    /// The same distance on every edge.
    pub const fn uniform(v: f64) -> Self {
        Self {
            top: v,
            left: v,
            bottom: v,
            right: v,
        }
    }
}

/// An axis-aligned rectangle (in the item's untransformed space).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width (non-negative when normalized).
    pub width: f64,
    /// Height (non-negative when normalized).
    pub height: f64,
}

impl Rect {
    /// Creates a rectangle from origin and size.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Creates a normalized rectangle from left, top, right, bottom edges.
    pub fn from_ltrb(l: f64, t: f64, r: f64, b: f64) -> Self {
        Self::new(l.min(r), t.min(b), (r - l).abs(), (b - t).abs())
    }

    /// Bounding box of a set of points; `None` when empty.
    pub fn from_points(points: &[Point]) -> Option<Self> {
        let first = points.first()?;
        let (mut l, mut t, mut r, mut b) = (first.x, first.y, first.x, first.y);
        for p in &points[1..] {
            l = l.min(p.x);
            t = t.min(p.y);
            r = r.max(p.x);
            b = b.max(p.y);
        }
        Some(Self::from_ltrb(l, t, r, b))
    }

    /// Left edge.
    pub fn left(&self) -> f64 {
        self.x
    }
    /// Top edge.
    pub fn top(&self) -> f64 {
        self.y
    }
    /// Right edge.
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    /// Bottom edge.
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    /// Centre point.
    pub fn center(&self) -> Point {
        Point::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
    /// The four corners clockwise from top-left.
    pub fn corners(&self) -> [Point; 4] {
        [
            Point::new(self.left(), self.top()),
            Point::new(self.right(), self.top()),
            Point::new(self.right(), self.bottom()),
            Point::new(self.left(), self.bottom()),
        ]
    }
    /// Whether the point lies inside or on the edge.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.left() && p.x <= self.right() && p.y >= self.top() && p.y <= self.bottom()
    }
    /// Whether the two rectangles overlap with positive area.
    pub fn intersects(&self, o: &Rect) -> bool {
        self.left() < o.right()
            && o.left() < self.right()
            && self.top() < o.bottom()
            && o.top() < self.bottom()
    }
    /// Overlapping area, if any.
    pub fn intersection(&self, o: &Rect) -> Option<Rect> {
        self.intersects(o).then(|| {
            Rect::from_ltrb(
                self.left().max(o.left()),
                self.top().max(o.top()),
                self.right().min(o.right()),
                self.bottom().min(o.bottom()),
            )
        })
    }
    /// Smallest rectangle containing both.
    pub fn union(&self, o: &Rect) -> Rect {
        Rect::from_ltrb(
            self.left().min(o.left()),
            self.top().min(o.top()),
            self.right().max(o.right()),
            self.bottom().max(o.bottom()),
        )
    }
    /// Shrinks by the insets (grows when negative); size is clamped at zero.
    pub fn inset(&self, i: &Insets) -> Rect {
        Rect::new(
            self.x + i.left,
            self.y + i.top,
            (self.width - i.left - i.right).max(0.0),
            (self.height - i.top - i.bottom).max(0.0),
        )
    }
    /// Moves by `dx`, `dy`.
    pub fn translate(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width, self.height)
    }
}

/// A 2-D affine matrix: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Affine {
    /// x scale / rotation component.
    pub a: f64,
    /// y shear / rotation component.
    pub b: f64,
    /// x shear / rotation component.
    pub c: f64,
    /// y scale / rotation component.
    pub d: f64,
    /// x translation.
    pub e: f64,
    /// y translation.
    pub f: f64,
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    /// The identity transform.
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// Translation.
    pub fn translate(dx: f64, dy: f64) -> Self {
        Affine {
            e: dx,
            f: dy,
            ..Self::IDENTITY
        }
    }

    /// Scale about the origin.
    pub fn scale(sx: f64, sy: f64) -> Self {
        Affine {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }

    /// Rotation about the origin; positive angles turn counter-clockwise on
    /// screen (PageMaker/InDesign convention) in the y-down space.
    pub fn rotate_deg(deg: f64) -> Self {
        let (s, c) = deg.to_radians().sin_cos();
        Affine {
            a: c,
            b: -s,
            c: s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Horizontal skew; positive angles lean the top edge to the right.
    pub fn skew_x_deg(deg: f64) -> Self {
        Affine {
            c: -deg.to_radians().tan(),
            ..Self::IDENTITY
        }
    }

    /// `self` followed by `next`.
    pub fn then(&self, next: &Affine) -> Affine {
        let m = self;
        let n = next;
        Affine {
            a: n.a * m.a + n.c * m.b,
            b: n.b * m.a + n.d * m.b,
            c: n.a * m.c + n.c * m.d,
            d: n.b * m.c + n.d * m.d,
            e: n.a * m.e + n.c * m.f + n.e,
            f: n.b * m.e + n.d * m.f + n.f,
        }
    }

    /// Applies the transform to a point.
    pub fn apply(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// Inverse transform; `None` when singular.
    pub fn inverse(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 || !det.is_finite() {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Affine {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }

    /// Axis-aligned bounding box of a transformed rectangle.
    pub fn transform_rect(&self, r: &Rect) -> Rect {
        let pts = r.corners().map(|p| self.apply(p));
        Rect::from_points(&pts).unwrap_or(*r)
    }

    /// Whether this is (numerically) the identity.
    pub fn is_identity(&self) -> bool {
        let i = Self::IDENTITY;
        [
            self.a - i.a,
            self.b - i.b,
            self.c - i.c,
            self.d - i.d,
            self.e,
            self.f,
        ]
        .iter()
        .all(|v| v.abs() < 1e-9)
    }
}

/// Reference point of an item's bounds that a transform pivots around
/// (PageMaker's proxy reference point).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReferencePoint {
    /// Top-left corner.
    TopLeft,
    /// Top edge centre.
    Top,
    /// Top-right corner.
    TopRight,
    /// Left edge centre.
    Left,
    /// Centre.
    #[default]
    Center,
    /// Right edge centre.
    Right,
    /// Bottom-left corner.
    BottomLeft,
    /// Bottom edge centre.
    Bottom,
    /// Bottom-right corner.
    BottomRight,
}

impl ReferencePoint {
    /// The point on `r` this reference names.
    pub fn on(&self, r: &Rect) -> Point {
        let (fx, fy) = match self {
            ReferencePoint::TopLeft => (0.0, 0.0),
            ReferencePoint::Top => (0.5, 0.0),
            ReferencePoint::TopRight => (1.0, 0.0),
            ReferencePoint::Left => (0.0, 0.5),
            ReferencePoint::Center => (0.5, 0.5),
            ReferencePoint::Right => (1.0, 0.5),
            ReferencePoint::BottomLeft => (0.0, 1.0),
            ReferencePoint::Bottom => (0.5, 1.0),
            ReferencePoint::BottomRight => (1.0, 1.0),
        };
        Point::new(r.x + r.width * fx, r.y + r.height * fy)
    }
}

/// Item transformation as edited in the control palette: applied to the
/// item's `bounds` around `origin` in the order flip → skew → rotate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// Rotation in degrees, counter-clockwise positive.
    pub rotation_deg: f64,
    /// Horizontal skew in degrees.
    pub skew_deg: f64,
    /// Mirrored left-to-right.
    pub flip_h: bool,
    /// Mirrored top-to-bottom.
    pub flip_v: bool,
    /// Pivot point in page coordinates; `None` uses the centre of the bounds.
    pub origin: Option<Point>,
}

impl Transform {
    /// Whether the transform leaves the item unchanged.
    pub fn is_identity(&self) -> bool {
        self.rotation_deg == 0.0 && self.skew_deg == 0.0 && !self.flip_h && !self.flip_v
    }

    /// The matrix mapping untransformed page coordinates of an item with
    /// `bounds` to final page coordinates.
    pub fn to_affine(&self, bounds: &Rect) -> Affine {
        if self.is_identity() {
            return Affine::IDENTITY;
        }
        let o = self.origin.unwrap_or_else(|| bounds.center());
        let sx = if self.flip_h { -1.0 } else { 1.0 };
        let sy = if self.flip_v { -1.0 } else { 1.0 };
        Affine::translate(-o.x, -o.y)
            .then(&Affine::scale(sx, sy))
            .then(&Affine::skew_x_deg(self.skew_deg))
            .then(&Affine::rotate_deg(self.rotation_deg))
            .then(&Affine::translate(o.x, o.y))
    }

    /// Bounding box of `bounds` after the transform.
    pub fn transformed_bounds(&self, bounds: &Rect) -> Rect {
        self.to_affine(bounds).transform_rect(bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        a.distance(b) < 1e-9
    }

    #[test]
    fn rect_ops() {
        let r = Rect::from_ltrb(10.0, 20.0, 0.0, 0.0);
        assert_eq!(r, Rect::new(0.0, 0.0, 10.0, 20.0));
        let s = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(r.intersection(&s), Some(Rect::new(5.0, 5.0, 5.0, 10.0)));
        assert_eq!(r.union(&s), Rect::new(0.0, 0.0, 15.0, 20.0));
        assert!(r.contains(Point::new(10.0, 20.0)));
        assert_eq!(
            r.inset(&Insets::uniform(2.0)),
            Rect::new(2.0, 2.0, 6.0, 16.0)
        );
        assert!(r.intersection(&Rect::new(50.0, 0.0, 1.0, 1.0)).is_none());
    }

    #[test]
    fn affine_math() {
        // 90° CCW on screen with y down: +x axis maps to -y (up).
        let r = Affine::rotate_deg(90.0);
        assert!(close(r.apply(Point::new(1.0, 0.0)), Point::new(0.0, -1.0)));
        let m = Affine::translate(3.0, 4.0)
            .then(&Affine::rotate_deg(30.0))
            .then(&Affine::scale(2.0, 0.5));
        let p = Point::new(7.0, -2.0);
        let inv = m.inverse().unwrap();
        assert!(close(inv.apply(m.apply(p)), p));
        assert!(m.then(&inv).is_identity());
        assert!(Affine::scale(0.0, 1.0).inverse().is_none());
        // Skew: top edge leans right.
        let k = Affine::skew_x_deg(45.0);
        assert!(close(k.apply(Point::new(0.0, -1.0)), Point::new(1.0, -1.0)));
    }

    #[test]
    fn transform_about_origin() {
        let b = Rect::new(0.0, 0.0, 100.0, 50.0);
        let t = Transform {
            rotation_deg: 180.0,
            ..Default::default()
        };
        let a = t.to_affine(&b);
        assert!(close(
            a.apply(Point::new(0.0, 0.0)),
            Point::new(100.0, 50.0)
        ));
        let tb = t.transformed_bounds(&b);
        assert!((tb.width - 100.0).abs() < 1e-9 && (tb.x).abs() < 1e-9);
        let f = Transform {
            flip_h: true,
            origin: Some(ReferencePoint::TopLeft.on(&b)),
            ..Default::default()
        };
        assert!(close(
            f.to_affine(&b).apply(Point::new(100.0, 0.0)),
            Point::new(-100.0, 0.0)
        ));
    }
}
