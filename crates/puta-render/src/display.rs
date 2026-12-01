//! The display list: a flat, device-independent description of one page.
//!
//! Geometry is in PostScript points, origin top-left, y down.

use std::ops::Range;
use std::sync::Arc;

use puta_core::document::{Affine, Color, ColorKind, ColorValue, StrokeStyle};

/// One page worth of painting operations.
#[derive(Debug, Clone, Default)]
pub struct DisplayList {
    /// Page width in points.
    pub width_pt: f64,
    /// Page height in points.
    pub height_pt: f64,
    /// Paper colour; `None` is white on screen and unpainted in PDF.
    pub background: Option<Paint>,
    /// Items in painting order.
    pub items: Vec<DisplayItem>,
}

impl DisplayList {
    /// Empty page of the given size.
    pub fn new(width_pt: f64, height_pt: f64) -> Self {
        Self {
            width_pt,
            height_pt,
            background: None,
            items: Vec::new(),
        }
    }
}

/// A path segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    /// Start a contour.
    MoveTo(f64, f64),
    /// Straight segment.
    LineTo(f64, f64),
    /// Quadratic Bézier (control, end).
    QuadTo(f64, f64, f64, f64),
    /// Cubic Bézier (control 1, control 2, end).
    CubicTo(f64, f64, f64, f64, f64, f64),
    /// Close the contour.
    Close,
}

impl PathCmd {
    /// Closed rectangle.
    pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<PathCmd> {
        vec![
            PathCmd::MoveTo(x, y),
            PathCmd::LineTo(x + w, y),
            PathCmd::LineTo(x + w, y + h),
            PathCmd::LineTo(x, y + h),
            PathCmd::Close,
        ]
    }
}

/// A colour to paint with. `tint` is a fraction (1.0 = full strength).
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// Device RGB, components 0–1.
    Rgb {
        /// Red.
        r: f64,
        /// Green.
        g: f64,
        /// Blue.
        b: f64,
    },
    /// Device CMYK, components 0–1, at a tint.
    Cmyk {
        /// Cyan.
        c: f64,
        /// Magenta.
        m: f64,
        /// Yellow.
        y: f64,
        /// Black.
        k: f64,
        /// Tint fraction.
        tint: f64,
    },
    /// A named spot ink with a CMYK alternate.
    Spot {
        /// Ink name.
        name: String,
        /// CMYK appearance at full strength.
        alt: [f64; 4],
        /// Tint fraction.
        tint: f64,
    },
}

impl Paint {
    /// Opaque black in CMYK.
    pub const BLACK: Paint = Paint::Cmyk {
        c: 0.0,
        m: 0.0,
        y: 0.0,
        k: 1.0,
        tint: 1.0,
    };

    /// Convert a swatch and a tint percentage (0–100).
    pub fn from_color(color: &Color, tint_percent: f64) -> Paint {
        let tint = (tint_percent / 100.0).clamp(0.0, 1.0);
        match (&color.kind, &color.value) {
            (ColorKind::Spot, v) => {
                let alt = match v {
                    ColorValue::Cmyk { c, m, y, k } => [*c, *m, *y, *k],
                    other => rgb_to_cmyk(other.to_rgb()),
                };
                Paint::Spot {
                    name: color.name.clone(),
                    alt,
                    tint,
                }
            }
            (_, ColorValue::Cmyk { c, m, y, k }) => Paint::Cmyk {
                c: *c,
                m: *m,
                y: *y,
                k: *k,
                tint,
            },
            (_, v) => {
                let [r, g, b] = v.to_rgb();
                let t = |x: f64| 1.0 - (1.0 - x) * tint;
                Paint::Rgb {
                    r: t(r),
                    g: t(g),
                    b: t(b),
                }
            }
        }
    }

    /// Approximate sRGB (0–1) for screen display.
    pub fn to_rgb(&self) -> [f64; 3] {
        match self {
            Paint::Rgb { r, g, b } => [*r, *g, *b],
            Paint::Cmyk { c, m, y, k, tint } => cmyk_to_rgb([*c, *m, *y, *k], *tint),
            Paint::Spot { alt, tint, .. } => cmyk_to_rgb(*alt, *tint),
        }
    }
}

fn rgb_to_cmyk([r, g, b]: [f64; 3]) -> [f64; 4] {
    let k = 1.0 - r.max(g).max(b);
    if k >= 1.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let d = 1.0 - k;
    [(1.0 - r - k) / d, (1.0 - g - k) / d, (1.0 - b - k) / d, k]
}

/// Naive CMYK → RGB at a tint (ink amounts scale with the tint).
pub fn cmyk_to_rgb([c, m, y, k]: [f64; 4], tint: f64) -> [f64; 3] {
    let t = tint.clamp(0.0, 1.0);
    let f = |v: f64| (1.0 - (v * t).clamp(0.0, 1.0)) * (1.0 - (k * t).clamp(0.0, 1.0));
    [f(c), f(m), f(y)]
}

/// How a path is stroked: PageMaker line patterns over a weight and paint.
#[derive(Debug, Clone, PartialEq)]
pub struct PathStroke {
    /// Total line weight in points; zero or less means a hairline.
    pub width: f64,
    /// Pattern.
    pub style: StrokeStyle,
    /// Ink.
    pub paint: Paint,
}

/// Font bytes plus face index inside a collection.
#[derive(Debug, Clone)]
pub struct FontData {
    /// Raw font file.
    pub bytes: Arc<Vec<u8>>,
    /// Face index.
    pub index: u32,
}

impl FontData {
    /// Identity used for caching and de-duplication.
    pub(crate) fn key(&self) -> (usize, u32) {
        (Arc::as_ptr(&self.bytes) as usize, self.index)
    }
}

/// One positioned glyph; `x`, `y` is the pen origin on the baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedGlyph {
    /// Glyph id in the font.
    pub id: u16,
    /// Pen x in points.
    pub x: f64,
    /// Baseline y in points.
    pub y: f64,
}

/// Maps a range of glyphs back to the text they were shaped from.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphCluster {
    /// Glyph indices in the item's `glyphs`.
    pub glyphs: Range<usize>,
    /// Source text (several code points for an Indic conjunct).
    pub text: String,
}

/// A run of glyphs in one font, size and colour.
#[derive(Debug, Clone)]
pub struct GlyphItem {
    /// Font.
    pub font: FontData,
    /// Size in points.
    pub size: f64,
    /// Ink.
    pub paint: Paint,
    /// Glyphs.
    pub glyphs: Vec<PlacedGlyph>,
    /// Glyph → text mapping for copy/search.
    pub clusters: Vec<GlyphCluster>,
    /// Horizontal scale of outlines (1.0 = none).
    pub scale_x: f64,
    /// Horizontal shear (tan of the slant angle) for synthetic italic.
    pub skew: f64,
}

/// Pixel source of an image.
#[derive(Debug, Clone)]
pub enum ImageSource {
    /// Non-premultiplied RGBA, 8 bits, row-major.
    Rgba8(Vec<u8>),
    /// Encoded baseline/progressive JPEG (passed through to PDF).
    Jpeg(Vec<u8>),
    /// Encoded PNG.
    Png(Vec<u8>),
}

/// An image and its pixel size.
#[derive(Debug, Clone)]
pub struct ImageData {
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// Pixels.
    pub source: ImageSource,
}

/// An image drawn into the unit square of `transform`.
#[derive(Debug, Clone)]
pub struct ImageItem {
    /// Pixels.
    pub data: Arc<ImageData>,
    /// Maps the unit square (top-left origin, y down) to the page.
    pub transform: Affine,
    /// Optional clip in page coordinates.
    pub clip: Option<Vec<PathCmd>>,
    /// Target resolution; larger raw images are downsampled in PDF.
    pub dpi: Option<f64>,
}

/// A transformed, optionally clipped and translucent set of items.
#[derive(Debug, Clone)]
pub struct GroupItem {
    /// Children.
    pub items: Vec<DisplayItem>,
    /// Applied to the children.
    pub transform: Affine,
    /// 0–1.
    pub opacity: f64,
    /// Clip in the parent's coordinates.
    pub clip: Option<Vec<PathCmd>>,
}

/// One painting operation.
#[derive(Debug, Clone)]
pub enum DisplayItem {
    /// A filled and/or stroked path.
    Path {
        /// Outline.
        path: Vec<PathCmd>,
        /// Fill.
        fill: Option<Paint>,
        /// Stroke.
        stroke: Option<PathStroke>,
    },
    /// Text.
    Glyphs(GlyphItem),
    /// Bitmap.
    Image(ImageItem),
    /// Nested group.
    Group(GroupItem),
}
