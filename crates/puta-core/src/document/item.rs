//! Page items: text blocks, drawn shapes, frames, images and groups.

use serde::{Deserialize, Serialize};

use super::geometry::{Insets, Point, Rect, Transform};
use super::ids::{ColorId, ImageId, ItemId, LayerId, StoryId};
use super::resources::Color;
use super::setup::Columns;

/// Line style for strokes (PageMaker's line menu plus custom dashes).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum StrokeStyle {
    /// No line.
    None,
    /// Hairline-independent solid line.
    #[default]
    Solid,
    /// Dashed.
    Dashed,
    /// Dotted.
    Dotted,
    /// Square dots.
    SquareDots,
    /// Two equal lines.
    Double,
    /// Thick line above/left of a thin one.
    ThickThin,
    /// Thin line above/left of a thick one.
    ThinThick,
    /// Thin, thick, thin.
    Triple,
    /// Custom dash pattern: alternating on/off lengths in points.
    Custom(Vec<f64>),
}

/// Outline of a shape or line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// Line weight in points.
    pub width: f64,
    /// Line style.
    pub style: StrokeStyle,
    /// Colour.
    pub color: ColorId,
    /// Tint percent 0–100.
    pub tint: f64,
    /// Gaps in dashed/double lines are transparent rather than paper.
    pub transparent_bg: bool,
    /// Reverse (paper-coloured) line.
    pub reverse: bool,
    /// Overprint.
    pub overprint: bool,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            width: 1.0,
            style: StrokeStyle::Solid,
            color: Color::BLACK,
            tint: 100.0,
            transparent_bg: true,
            reverse: false,
            overprint: false,
        }
    }
}

/// Fill pattern (PageMaker's fill menu).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillPattern {
    /// Transparent.
    #[default]
    None,
    /// Opaque paper colour.
    Paper,
    /// Solid colour.
    Solid,
    /// Horizontal lines.
    Horizontal,
    /// Vertical lines.
    Vertical,
    /// Diagonal lines rising to the right.
    DiagonalUp,
    /// Diagonal lines falling to the right.
    DiagonalDown,
    /// Horizontal and vertical crosshatch.
    Cross,
    /// Diagonal crosshatch.
    DiagonalCross,
    /// An imported pattern without a direct equivalent; the raw index is kept.
    Other(u8),
}

/// Interior of a closed shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fill {
    /// Pattern.
    pub pattern: FillPattern,
    /// Colour.
    pub color: ColorId,
    /// Tint percent 0–100.
    pub tint: f64,
    /// Overprint.
    pub overprint: bool,
}

impl Default for Fill {
    fn default() -> Self {
        Self {
            pattern: FillPattern::None,
            color: Color::PAPER,
            tint: 100.0,
            overprint: false,
        }
    }
}

/// Rectangle corner treatment (PageMaker's rounded corners dialog and InDesign corner options).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum CornerStyle {
    /// Square corners.
    #[default]
    Square,
    /// Rounded with the given radius.
    Rounded(f64),
    /// Bevelled with the given size.
    Bevel(f64),
    /// Inset (concave square) with the given size.
    Inset(f64),
    /// Inverse rounded with the given radius.
    InverseRounded(f64),
    /// Decorative "fancy" corner with the given size.
    Fancy(f64),
}

/// How text wraps around an item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum WrapMode {
    /// Text ignores the item.
    #[default]
    None,
    /// Wrap around the bounding box plus standoff.
    Rectangular,
    /// Wrap around a custom boundary polygon in page coordinates.
    Custom(Vec<Point>),
}

/// How text flows past a wrapped item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WrapFlow {
    /// Text stops and continues in the next column.
    ColumnBreak,
    /// Text jumps over the item.
    JumpOver,
    /// Text wraps on all sides.
    #[default]
    AllSides,
}

/// Text wrap settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Wrap {
    /// Wrap mode.
    pub mode: WrapMode,
    /// Distance kept between the item and text.
    pub standoff: Insets,
    /// Flow option.
    pub flow: WrapFlow,
}

/// Vertical placement of text inside a block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerticalAlignment {
    /// Top.
    #[default]
    Top,
    /// Centre.
    Center,
    /// Bottom.
    Bottom,
    /// Spread lines to fill the block.
    Justify,
}

/// State of the windowshade handles of a PageMaker text block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Windowshade {
    /// Top handle shows "+": text precedes this block in the story.
    pub top_full: bool,
    /// Bottom handle shows a red triangle: the story is overset after this block.
    pub bottom_overset: bool,
}

/// A threaded text block (PageMaker) or text frame (InDesign) showing part of a story.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    /// Story displayed.
    pub story: StoryId,
    /// Position of this block in its story's thread (0 = first).
    pub column_index: u32,
    /// Previous block in the thread.
    pub prev: Option<ItemId>,
    /// Next block in the thread.
    pub next: Option<ItemId>,
    /// Byte offset of the first story character shown, as last composed.
    /// Recomputed by the text engine; importers may fill it from the source.
    pub text_range_start: usize,
    /// Number of story bytes shown, as last composed.
    #[serde(default)]
    pub text_range_len: usize,
    /// Inset between block edge and text.
    pub inset: Insets,
    /// Columns inside the block.
    pub columns: Columns,
    /// Vertical alignment.
    pub vertical_alignment: VerticalAlignment,
    /// Windowshade state.
    pub windowshade: Windowshade,
}

impl TextBlock {
    /// An unthreaded single-column block showing `story` from the start.
    pub fn new(story: StoryId) -> Self {
        Self {
            story,
            column_index: 0,
            prev: None,
            next: None,
            text_range_start: 0,
            text_range_len: 0,
            inset: Insets::default(),
            columns: Columns {
                count: 1,
                gutter: 12.0,
            },
            vertical_alignment: VerticalAlignment::Top,
            windowshade: Windowshade::default(),
        }
    }
}

/// A straight line from `start` to `end`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LineShape {
    /// Start point in page coordinates.
    pub start: Point,
    /// End point in page coordinates.
    pub end: Point,
    /// Stroke.
    pub stroke: Stroke,
}

/// A rectangle filling the item's bounds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RectShape {
    /// Outline.
    pub stroke: Stroke,
    /// Interior.
    pub fill: Fill,
    /// Corner style.
    pub corners: CornerStyle,
}

/// An ellipse inscribed in the item's bounds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EllipseShape {
    /// Outline.
    pub stroke: Stroke,
    /// Interior.
    pub fill: Fill,
}

/// A polygon or polyline; regular polygons and stars keep their settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PolygonShape {
    /// Vertices in page coordinates.
    pub points: Vec<Point>,
    /// Closed polygon (otherwise an open polyline).
    pub closed: bool,
    /// Number of sides for a regular polygon created with the polygon tool.
    pub sides: Option<u32>,
    /// Star inset percent (0 = plain polygon).
    pub star_inset_pct: f64,
    /// Outline.
    pub stroke: Stroke,
    /// Interior.
    pub fill: Fill,
}

/// Outline of a frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum FrameShape {
    /// Rectangle (the item's bounds).
    #[default]
    Rect,
    /// Ellipse inscribed in the bounds.
    Ellipse,
    /// Polygon with vertices in page coordinates.
    Polygon(Vec<Point>),
}

/// What a frame contains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FrameContent {
    /// A placed image.
    Image(ImageRef),
    /// Text from a story.
    Text(TextBlock),
}

/// A PageMaker 6.5+ frame: a shape that holds an image or text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameItem {
    /// Outline shape.
    pub shape: FrameShape,
    /// Contents, if any.
    pub content: Option<FrameContent>,
    /// Outline stroke.
    pub stroke: Stroke,
    /// Interior.
    pub fill: Fill,
}

/// A placed graphic.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageRef {
    /// Embedded copy in the package, if stored.
    pub image: Option<ImageId>,
    /// Original link path.
    pub link: Option<String>,
    /// Format hint, e.g. `tiff`, `wmf`, `eps`, `png`.
    pub format: String,
    /// Pixel width when known.
    pub pixel_width: u32,
    /// Pixel height when known.
    pub pixel_height: u32,
    /// Where the full, uncropped image lies in page coordinates (before the
    /// item transform). The item's bounds act as the crop.
    pub content_bounds: Rect,
}

/// The kind-specific part of an [`Item`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ItemKind {
    /// Threaded text block.
    TextBlock(TextBlock),
    /// Straight line.
    Line(LineShape),
    /// Rectangle.
    Rect(RectShape),
    /// Ellipse.
    Ellipse(EllipseShape),
    /// Polygon or polyline.
    Polygon(PolygonShape),
    /// Frame holding an image or text.
    Frame(FrameItem),
    /// Independent (unframed) placed graphic.
    Image(ImageRef),
    /// Group of items, bottom to top.
    Group(Vec<Item>),
}

/// An object on a page, master page, or inline in a story.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Id.
    pub id: ItemId,
    /// Layer.
    pub layer: LayerId,
    /// Cannot be moved or edited.
    pub locked: bool,
    /// Not printed or exported.
    #[serde(default)]
    pub non_printing: bool,
    /// Optional user-visible name.
    #[serde(default)]
    pub name: Option<String>,
    /// Kind-specific data.
    pub kind: ItemKind,
    /// Rotation/skew/flip applied to `bounds`.
    pub transform: Transform,
    /// Untransformed bounding box in page coordinates.
    pub bounds: Rect,
    /// Text wrap.
    #[serde(default)]
    pub wrap: Wrap,
}

impl Item {
    /// Creates an untransformed, unlocked item.
    pub fn new(id: ItemId, layer: LayerId, kind: ItemKind, bounds: Rect) -> Self {
        Self {
            id,
            layer,
            locked: false,
            non_printing: false,
            name: None,
            kind,
            transform: Transform::default(),
            bounds,
            wrap: Wrap::default(),
        }
    }

    /// The text block this item displays, whether a plain block or a text frame.
    pub fn text_block(&self) -> Option<&TextBlock> {
        match &self.kind {
            ItemKind::TextBlock(tb) => Some(tb),
            ItemKind::Frame(FrameItem {
                content: Some(FrameContent::Text(tb)),
                ..
            }) => Some(tb),
            _ => None,
        }
    }

    /// Mutable access to the text block, see [`Item::text_block`].
    pub fn text_block_mut(&mut self) -> Option<&mut TextBlock> {
        match &mut self.kind {
            ItemKind::TextBlock(tb) => Some(tb),
            ItemKind::Frame(FrameItem {
                content: Some(FrameContent::Text(tb)),
                ..
            }) => Some(tb),
            _ => None,
        }
    }

    /// Bounding box after the item transform.
    pub fn visual_bounds(&self) -> Rect {
        self.transform.transformed_bounds(&self.bounds)
    }

    /// Calls `f` for this item and every nested group member, depth first.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Item)) {
        f(self);
        if let ItemKind::Group(children) = &self.kind {
            for c in children {
                c.walk(f);
            }
        }
    }

    /// Finds this item or a nested group member by id.
    pub fn find(&self, id: ItemId) -> Option<&Item> {
        if self.id == id {
            return Some(self);
        }
        match &self.kind {
            ItemKind::Group(children) => children.iter().find_map(|c| c.find(id)),
            _ => None,
        }
    }

    /// Mutable version of [`Item::find`].
    pub fn find_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        if self.id == id {
            return Some(self);
        }
        match &mut self.kind {
            ItemKind::Group(children) => children.iter_mut().find_map(|c| c.find_mut(id)),
            _ => None,
        }
    }
}
