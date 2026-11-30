//! Crate-local intermediate representation of a PageMaker publication.
//!
//! All geometry is in PostScript points (f64), origin at the top-left corner
//! of the page the object sits on, y growing downwards.

use crate::bytes::ByteOrder;
use crate::header::PmVersion;

/// Raw twips (1/20 pt) → points.
pub fn twips(v: i32) -> f64 {
    f64::from(v) / 20.0
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }
    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }
}

/// How the payload was stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    /// PM 3/4/5: the file is the payload.
    Flat,
    /// PM 6.0+: OLE2 compound file, stream `PageMaker`.
    CompoundFile,
}

/// A decoded publication.
#[derive(Debug, Clone)]
pub struct PmDocument {
    pub version: PmVersion,
    pub byte_order: ByteOrder,
    pub container: Container,
    pub page_setup: Option<PageSetup>,
    pub pages: Vec<Page>,
    pub masters: Vec<MasterPage>,
    pub layers: Vec<Layer>,
    pub stories: Vec<Story>,
    pub images: Vec<Image>,
    pub fonts: Vec<Font>,
    pub colours: Vec<Colour>,
    pub styles: Vec<Style>,
    /// Linked-file records (type 0x10); association to shapes via `link_id`.
    pub links: Vec<Link>,
    /// True when only heuristic text recovery was possible (PM3, unknown
    /// versions): `stories` hold recovered text and nothing else is set.
    pub text_only: bool,
    /// Non-fatal problems and assumptions made while decoding.
    pub warnings: Vec<String>,
}

/// Page numbering style stored in the document settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNumbering {
    Arabic,
    UpperRoman,
    LowerRoman,
    UpperAlpha,
    LowerAlpha,
    Other(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementUnit {
    Picas,
    Inches,
    DecimalInches,
    Millimetres,
    Ciceros,
    Other(u16),
}

/// Distances from the page edges, in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Margins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageSetup {
    /// Single-page trim size in points.
    pub width: f64,
    pub height: f64,
    pub page_count: u16,
    pub start_page: u16,
    pub current_page: u16,
    pub numbering: PageNumbering,
    pub unit: MeasurementUnit,
    pub output_resolution_dpi: u16,
    /// Margins of left (even) and right (odd) pages.
    pub left_page_margins: Option<Margins>,
    pub right_page_margins: Option<Margins>,
    /// Raw option bits (facing/double-sided meaning is unresolved, see docs).
    pub options: u8,
    /// Page boxes in raw twips, page-centre origin: left page, right page.
    pub left_page_box_twips: [i32; 4],
    pub right_page_box_twips: [i32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSide {
    Left,
    Right,
}

/// Column guides of one page side.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Columns {
    pub count: u16,
    pub gutter: f64,
    /// `(left, right)` x of each column, in page points.
    pub edges: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub index: usize,
    /// Printed page number (start page + index).
    pub number: u32,
    pub side: PageSide,
    pub columns: Option<Columns>,
    pub margins: Option<Margins>,
    /// Objects in stacking order (first = bottom).
    pub shapes: Vec<Shape>,
    /// Members of each group, as indices into `shapes` (nested groups listed separately).
    pub groups: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MasterPage {
    pub id: u32,
    pub name: String,
    pub columns: Option<Columns>,
    pub margins: Option<Margins>,
    pub shapes: Vec<Shape>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: u32,
    pub name: String,
}

/// Rotation/skew of a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    /// Degrees, counter-clockwise as seen on the page.
    pub rotation: f64,
    /// Degrees (stored, but PageMaker viewers rarely draw it).
    pub skew: f64,
    /// Centre of the unrotated frame, page points.
    pub centre: Point,
    /// Unrotated frame size.
    pub width: f64,
    pub height: f64,
    /// Where the frame's unrotated top-left corner lands after rotation.
    pub pivot: Point,
}

impl Transform {
    /// The unrotated frame, in page points.
    pub fn frame(&self) -> Rect {
        Rect {
            left: self.centre.x - self.width / 2.0,
            top: self.centre.y - self.height / 2.0,
            right: self.centre.x + self.width / 2.0,
            bottom: self.centre.y + self.height / 2.0,
        }
    }

    /// Affine `[a, b, c, d, e, f]` (x' = a·x + c·y + e, y' = b·x + d·y + f)
    /// mapping the unrotated frame onto the page (rotation about the centre;
    /// skew is ignored).
    pub fn matrix(&self) -> [f64; 6] {
        let (s, c) = self.rotation.to_radians().sin_cos();
        let (cx, cy) = (self.centre.x, self.centre.y);
        // y-down, counter-clockwise: x' = x cos + y sin, y' = -x sin + y cos.
        [c, -s, s, c, cx - c * cx - s * cy, cy + s * cx - c * cy]
    }

    pub fn apply(&self, p: Point) -> Point {
        let m = self.matrix();
        Point {
            x: m[0] * p.x + m[2] * p.y + m[4],
            y: m[1] * p.x + m[3] * p.y + m[5],
        }
    }

    /// Corners of the rotated frame: top-left, top-right, bottom-right, bottom-left.
    pub fn corners(&self) -> [Point; 4] {
        let f = self.frame();
        [
            Point {
                x: f.left,
                y: f.top,
            },
            Point {
                x: f.right,
                y: f.top,
            },
            Point {
                x: f.right,
                y: f.bottom,
            },
            Point {
                x: f.left,
                y: f.bottom,
            },
        ]
        .map(|p| self.apply(p))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeStyle {
    Single,
    DoubleThin,
    ThickThin,
    ThinThick,
    Triple,
    Dashed,
    SquareDots,
    RoundDots,
    Other(u8),
}

impl StrokeStyle {
    pub fn from_code(c: u8) -> Self {
        match c {
            0 => Self::Single,
            1 => Self::DoubleThin,
            2 => Self::ThickThin,
            3 => Self::ThinThick,
            4 => Self::Triple,
            5 => Self::Dashed,
            6 => Self::SquareDots,
            7 => Self::RoundDots,
            o => Self::Other(o),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub style: StrokeStyle,
    /// Points.
    pub width: f64,
    /// Index into [`PmDocument::colours`].
    pub colour: usize,
    /// Percent.
    pub tint: u8,
    pub overprint: bool,
    pub reversed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillKind {
    None,
    Paper,
    Solid,
    VerticalLines,
    TightVerticalLines,
    HorizontalLines,
    TightHorizontalLines,
    DiagonalLines,
    TightDiagonalLines,
    Grid,
    TightGrid,
    Other(u8),
}

impl FillKind {
    pub fn from_code(c: u8) -> Self {
        match c {
            0 => Self::None,
            1 => Self::Paper,
            2 => Self::Solid,
            3 => Self::VerticalLines,
            4 => Self::TightVerticalLines,
            5 => Self::HorizontalLines,
            6 => Self::TightHorizontalLines,
            7 => Self::DiagonalLines,
            8 => Self::TightDiagonalLines,
            9 => Self::Grid,
            10 => Self::TightGrid,
            o => Self::Other(o),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    pub kind: FillKind,
    pub colour: usize,
    pub tint: u8,
    pub overprint: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShapeKind {
    /// `story` indexes [`PmDocument::stories`]; `chars` is this frame's slice
    /// of the story when frame records allow threading.
    TextFrame {
        story: Option<usize>,
        story_id: u32,
        frame_id: Option<u32>,
        chars: Option<std::ops::Range<usize>>,
    },
    Line {
        start: Point,
        end: Point,
    },
    Rectangle {
        corner_preset: u8,
    },
    Ellipse,
    Polygon {
        points: Vec<Point>,
        closed: bool,
    },
    /// Bitmap (TIFF) or metafile/PICT; `image` indexes [`PmDocument::images`].
    Image {
        image: Option<usize>,
        metafile: bool,
    },
    GroupStart,
    GroupEnd,
    Unknown(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub id: u32,
    pub kind: ShapeKind,
    /// Bounding box on the page (for rotated shapes: of the rotated outline).
    pub bounds: Rect,
    pub transform: Option<Transform>,
    pub stroke: Option<Stroke>,
    pub fill: Option<Fill>,
    pub locked: bool,
    pub non_printing: bool,
    /// Raw record bytes for fields not decoded yet.
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Tiff,
    Jpeg,
    Wmf,
    Pict,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub shape_id: u32,
    pub format: ImageFormat,
    /// Embedded bytes (full image or the stored preview of a linked one).
    pub data: Vec<u8>,
    /// Crop `(left, top, right, bottom)` in image pixels, if stored.
    pub crop: Option<[u16; 4]>,
    /// Original pixel size, if stored.
    pub original_size: Option<(u16, u16)>,
    pub link_id: Option<u32>,
    /// Path of the linked original, when a matching link record exists.
    pub link_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub id: u32,
    pub path: String,
    pub raw_path: Vec<u8>,
}

/// Text encoding used for 8-bit story bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Windows1252,
    MacRoman,
}

/// One laid-out line as stored by PageMaker (points).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextLine {
    pub chars: u16,
    pub advance: f64,
    pub ascent: f64,
    pub x_offset: f64,
    pub ink_width: f64,
    pub column_width: f64,
}

/// A text frame's share of a story.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryFrame {
    pub frame_id: u32,
    pub chars: u32,
    pub lines: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Story {
    pub id: u32,
    /// Decoded text, one `char` per stored byte (paragraph ends are `\n`).
    pub text: String,
    /// Stored bytes, undecoded.
    pub raw: Vec<u8>,
    pub encoding: TextEncoding,
    pub char_runs: Vec<CharRun>,
    pub para_runs: Vec<ParaRun>,
    /// Frame records in threading order.
    pub frames: Vec<StoryFrame>,
    pub lines: Vec<TextLine>,
    /// Ids of shapes displaying this story.
    pub shape_ids: Vec<u32>,
    /// Undecoded tab-ruler records (type 0x0C).
    pub tab_records: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub outline: bool,
    pub shadow: bool,
    pub strikethrough: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub all_caps: bool,
    pub small_caps: bool,
}

impl CharStyle {
    pub fn from_bits(f: u16) -> Self {
        Self {
            bold: f & 0x1 != 0,
            italic: f & 0x2 != 0,
            underline: f & 0x4 != 0,
            outline: f & 0x8 != 0,
            shadow: f & 0x10 != 0,
            strikethrough: f & 0x100 != 0,
            superscript: f & 0x200 != 0,
            subscript: f & 0x400 != 0,
            all_caps: f & 0x800 != 0,
            small_caps: f & 0x1000 != 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CharRun {
    /// Start/length in story characters (== bytes).
    pub start: usize,
    pub len: usize,
    pub text: String,
    /// Story bytes covered by this run, for legacy-font conversion.
    pub raw: Vec<u8>,
    pub font_index: u16,
    pub font_name: String,
    /// Points.
    pub size: f64,
    /// Points; `None` = auto.
    pub leading: Option<f64>,
    pub colour: u16,
    pub tint: Option<u16>,
    pub style: CharStyle,
    pub flags: u16,
    /// Percent; `None` = normal.
    pub horizontal_scale: Option<f64>,
    /// −2 very tight … 2 very loose; `None` = no tracking.
    pub tracking: Option<i8>,
    pub no_break: bool,
    /// Manual kerning in 1/1000 em.
    pub kerning: Option<i16>,
    /// Points, positive = up.
    pub baseline_shift: Option<f64>,
    /// Percentages of the point size.
    pub small_caps_size: Option<f64>,
    pub super_sub_size: Option<f64>,
    pub subscript_position: Option<f64>,
    pub superscript_position: Option<f64>,
    pub raw_record: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Right,
    Centre,
    Justify,
    ForceJustify,
    Other(u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParagraphRule {
    pub width_of_text: bool,
    pub style: StrokeStyle,
    pub width: f64,
    pub colour: u16,
    pub tint: u16,
    pub left_indent: f64,
    pub right_indent: f64,
    /// Points; `None` = auto.
    pub offset: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParaRun {
    pub start: usize,
    pub len: usize,
    pub alignment: Alignment,
    pub style_id: Option<u32>,
    pub style_name: Option<String>,
    /// Points.
    pub left_indent: f64,
    pub first_line_indent: f64,
    pub right_indent: f64,
    pub space_before: Option<f64>,
    pub space_after: Option<f64>,
    pub pair_kerning: Option<bool>,
    pub hyphenate: Option<bool>,
    pub include_in_toc: Option<bool>,
    pub auto_leading_percent: Option<i16>,
    /// `[min, max, desired]` percent.
    pub word_spacing: Option<[i16; 3]>,
    pub letter_spacing: Option<[i16; 3]>,
    pub hyphenation_zone: Option<f64>,
    pub hyphen_limit: Option<u8>,
    pub leading_method: Option<u8>,
    pub keep_together: Option<bool>,
    pub keep_with_next: Option<u8>,
    pub widows: Option<u8>,
    pub orphans: Option<u8>,
    pub page_break_before: Option<bool>,
    pub column_break_before: Option<bool>,
    pub rule_above: Option<ParagraphRule>,
    pub rule_below: Option<ParagraphRule>,
    pub raw_record: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub name: String,
    pub raw_name: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourModel {
    Rgb,
    Cmyk,
    /// Stored in CMYK form.
    Hls,
    Unknown(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Colour {
    pub name: String,
    pub model: ColourModel,
    /// Display approximation.
    pub rgb: [u8; 3],
    /// 0.0–1.0 per component when stored as CMYK (or HLS).
    pub cmyk: Option<[f64; 4]>,
    pub process: bool,
    pub overprint: bool,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub id: u32,
    pub name: String,
    /// Undecoded paragraph/character attribute block.
    pub raw: Vec<u8>,
}
