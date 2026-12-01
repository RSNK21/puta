//! Expands PageMaker line patterns into plain strokes shared by both backends.

use puta_core::document::StrokeStyle;

use crate::display::PathCmd;

/// Width used for zero-weight (hairline) strokes.
pub const HAIRLINE_PT: f64 = 0.25;

/// A single simple stroke: constant width, optional dash array.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeLayer {
    /// Geometry to stroke.
    pub path: Vec<PathCmd>,
    /// Line width in points.
    pub width: f64,
    /// Alternating on/off lengths; empty is solid.
    pub dash: Vec<f64>,
    /// Round caps (dotted lines).
    pub round_caps: bool,
}

/// Split `width` and `style` into simple strokes along `path`.
pub fn stroke_layers(path: &[PathCmd], width: f64, style: &StrokeStyle) -> Vec<StrokeLayer> {
    let w = if width > 0.0 { width } else { HAIRLINE_PT };
    let single = |width: f64, dash: Vec<f64>, round_caps: bool| {
        vec![StrokeLayer {
            path: path.to_vec(),
            width,
            dash,
            round_caps,
        }]
    };
    // (centre offset, width) as fractions of the total weight.
    let parallel: &[(f64, f64)] = match style {
        StrokeStyle::None => return Vec::new(),
        StrokeStyle::Solid => return single(w, vec![], false),
        StrokeStyle::Dashed => return single(w, vec![w.max(1.0) * 3.0, w.max(1.0) * 2.0], false),
        StrokeStyle::Dotted => return single(w, vec![0.0, w.max(1.0) * 2.0], true),
        StrokeStyle::SquareDots => return single(w, vec![w, w], false),
        StrokeStyle::Custom(d) => {
            let ok = d.len() >= 2 && d.iter().all(|v| v.is_finite() && *v >= 0.0);
            let sum: f64 = d.iter().sum();
            return single(w, if ok && sum > 0.0 { d.clone() } else { vec![] }, false);
        }
        StrokeStyle::Double => &[(-1.0 / 3.0, 1.0 / 3.0), (1.0 / 3.0, 1.0 / 3.0)],
        StrokeStyle::ThickThin => &[(-0.25, 0.5), (0.375, 0.25)],
        StrokeStyle::ThinThick => &[(-0.375, 0.25), (0.25, 0.5)],
        StrokeStyle::Triple => &[(-0.4, 0.2), (0.0, 0.4), (0.4, 0.2)],
    };
    let polys = flatten(path);
    parallel
        .iter()
        .map(|&(off, frac)| StrokeLayer {
            path: offset_polys(&polys, off * w),
            width: frac * w,
            dash: vec![],
            round_caps: false,
        })
        .collect()
}

struct Poly {
    pts: Vec<(f64, f64)>,
    closed: bool,
}

fn flatten(path: &[PathCmd]) -> Vec<Poly> {
    const STEPS: usize = 16;
    let mut out: Vec<Poly> = Vec::new();
    let mut cur: Option<Poly> = None;
    let mut last = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    let push = |cur: &mut Option<Poly>, p: (f64, f64)| {
        if let Some(c) = cur {
            if c.pts.last() != Some(&p) {
                c.pts.push(p);
            }
        }
    };
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(x, y) => {
                out.extend(cur.take());
                cur = Some(Poly {
                    pts: vec![(x, y)],
                    closed: false,
                });
                last = (x, y);
                start = last;
            }
            PathCmd::LineTo(x, y) => {
                push(&mut cur, (x, y));
                last = (x, y);
            }
            PathCmd::QuadTo(cx, cy, x, y) => {
                for i in 1..=STEPS {
                    let t = i as f64 / STEPS as f64;
                    let u = 1.0 - t;
                    push(
                        &mut cur,
                        (
                            u * u * last.0 + 2.0 * u * t * cx + t * t * x,
                            u * u * last.1 + 2.0 * u * t * cy + t * t * y,
                        ),
                    );
                }
                last = (x, y);
            }
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                for i in 1..=STEPS {
                    let t = i as f64 / STEPS as f64;
                    let u = 1.0 - t;
                    push(
                        &mut cur,
                        (
                            u * u * u * last.0
                                + 3.0 * u * u * t * x1
                                + 3.0 * u * t * t * x2
                                + t * t * t * x,
                            u * u * u * last.1
                                + 3.0 * u * u * t * y1
                                + 3.0 * u * t * t * y2
                                + t * t * t * y,
                        ),
                    );
                }
                last = (x, y);
            }
            PathCmd::Close => {
                if let Some(mut c) = cur.take() {
                    c.closed = true;
                    if c.pts.len() > 1 && c.pts.first() == c.pts.last() {
                        c.pts.pop();
                    }
                    out.push(c);
                    last = start;
                }
            }
        }
    }
    out.extend(cur);
    out
}

fn offset_polys(polys: &[Poly], d: f64) -> Vec<PathCmd> {
    let mut out = Vec::new();
    for p in polys {
        let n = p.pts.len();
        if n < 2 {
            continue;
        }
        let seg_normal = |i: usize, j: usize| {
            let (x0, y0) = p.pts[i];
            let (x1, y1) = p.pts[j];
            let (dx, dy) = (x1 - x0, y1 - y0);
            let len = dx.hypot(dy);
            if len == 0.0 {
                (0.0, 0.0)
            } else {
                (dy / len, -dx / len)
            }
        };
        let nsegs = if p.closed { n } else { n - 1 };
        for i in 0..n {
            let prev = if i == 0 {
                if p.closed {
                    Some(seg_normal(n - 1, 0))
                } else {
                    None
                }
            } else {
                Some(seg_normal(i - 1, i))
            };
            let next = if i < nsegs {
                Some(seg_normal(i, (i + 1) % n))
            } else {
                None
            };
            let (nx, ny) = match (prev, next) {
                (Some(a), Some(b)) => {
                    let k = 1.0 + a.0 * b.0 + a.1 * b.1;
                    if k < 0.1 {
                        a
                    } else {
                        ((a.0 + b.0) / k, (a.1 + b.1) / k)
                    }
                }
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => (0.0, 0.0),
            };
            let (x, y) = (p.pts[i].0 + nx * d, p.pts[i].1 + ny * d);
            out.push(if i == 0 {
                PathCmd::MoveTo(x, y)
            } else {
                PathCmd::LineTo(x, y)
            });
        }
        if p.closed {
            out.push(PathCmd::Close);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_line_has_two_parallel_layers() {
        let path = [PathCmd::MoveTo(0.0, 10.0), PathCmd::LineTo(100.0, 10.0)];
        let l = stroke_layers(&path, 6.0, &StrokeStyle::Double);
        assert_eq!(l.len(), 2);
        assert!((l[0].width - 2.0).abs() < 1e-9);
        let ys: Vec<f64> = l
            .iter()
            .map(|s| match s.path[0] {
                PathCmd::MoveTo(_, y) => y,
                _ => f64::NAN,
            })
            .collect();
        assert!((ys[0] - ys[1]).abs() - 4.0 < 1e-9 && ys[0] != ys[1]);
    }
}
