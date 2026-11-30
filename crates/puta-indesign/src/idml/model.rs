//! Typed, crate-local IDML model.
//!
//! Every typed object keeps its complete original attribute list (in order)
//! and any children it does not model, so a read/write cycle is lossless.
//! Typed fields are copied back onto the attribute list on write, and a value
//! is only re-formatted when it actually changed.

use crate::idml::package::Part;
use crate::xml::{Attrs, Decl, Element, Node};

pub type Matrix = [f64; 6];
pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `GeometricBounds` order: top, left, bottom, right (points).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

impl Bounds {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }
    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }
}

pub fn transform_point(m: &Matrix, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Matrix product: apply `a` first, then `b`.
pub fn concat(a: &Matrix, b: &Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

pub fn invert(m: &Matrix) -> Option<Matrix> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let a = m[3] / det;
    let b = -m[1] / det;
    let c = -m[2] / det;
    let d = m[0] / det;
    Some([a, b, c, d, -(m[4] * a + m[5] * c), -(m[4] * b + m[5] * d)])
}

/// File-level information for one XML part: path, declaration, prolog and
/// the `idPkg:*` wrapper element (attributes only).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartMeta {
    pub path: String,
    pub decl: Option<Decl>,
    pub prolog: Vec<Node>,
    pub wrapper: Element,
}

impl PartMeta {
    pub fn new(path: impl Into<String>, wrapper: &str) -> Self {
        PartMeta {
            path: path.into(),
            decl: Some(Decl {
                version: "1.0".into(),
                encoding: Some("UTF-8".into()),
                standalone: Some("yes".into()),
            }),
            prolog: Vec::new(),
            wrapper: Element::new(wrapper)
                .with_attr(
                    "xmlns:idPkg",
                    "http://ns.adobe.com/AdobeInDesign/idml/1.0/packaging",
                )
                .with_attr("DOMVersion", "7.5"),
        }
    }
}

/// An XML part kept as a tree (e.g. `XML/Tags.xml`, `XML/BackingStory.xml`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlPart {
    pub meta: PartMeta,
    pub children: Vec<Node>,
}

// ------------------------------------------------------------------ document

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub designmap: DesignMap,
    pub spreads: Vec<Spread>,
    pub master_spreads: Vec<Spread>,
    pub stories: Vec<Story>,
    pub graphic: Graphic,
    pub fonts: Fonts,
    pub styles: Styles,
    pub preferences: Preferences,
    pub backing_story: Option<XmlPart>,
    pub tags: Option<XmlPart>,
    /// Other `idPkg:*` parts referenced from designmap, kept as trees.
    pub extra_parts: Vec<(String, XmlPart)>,
    /// Files not referenced from designmap (META-INF/*, XML/Mapping.xml…),
    /// kept byte for byte.
    pub other_files: Vec<Part>,
}

impl Document {
    pub fn story(&self, id: &str) -> Option<&Story> {
        self.stories.iter().find(|s| s.self_id == id)
    }

    pub fn story_mut(&mut self, id: &str) -> Option<&mut Story> {
        self.stories.iter_mut().find(|s| s.self_id == id)
    }

    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        self.spreads.iter().flat_map(|s| s.pages())
    }

    pub fn page_count(&self) -> usize {
        self.pages().count()
    }

    pub fn dom_version(&self) -> Option<&str> {
        self.designmap.attrs.get("DOMVersion")
    }

    /// All text frames on spreads and master spreads, including nested ones.
    pub fn text_frames(&self) -> Vec<&TextFrame> {
        let mut out = Vec::new();
        for s in self.spreads.iter().chain(&self.master_spreads) {
            for c in &s.children {
                if let SpreadChild::Item(i) = c {
                    i.collect_text_frames(&mut out);
                }
            }
        }
        out
    }

    /// The frames of a story in threading order (PreviousTextFrame/NextTextFrame).
    pub fn story_frames(&self, story_id: &str) -> Vec<&TextFrame> {
        let frames: Vec<&TextFrame> = self
            .text_frames()
            .into_iter()
            .filter(|f| f.parent_story.as_deref() == Some(story_id))
            .collect();
        let Some(first) = frames
            .iter()
            .find(|f| is_none_ref(f.previous_text_frame.as_deref()))
        else {
            return frames;
        };
        let mut out = vec![*first];
        while out.len() < frames.len() {
            let Some(last) = out.last() else { break };
            let next = last.next_text_frame.as_deref();
            if is_none_ref(next) {
                break;
            }
            match frames.iter().find(|f| Some(f.common.self_id.as_str()) == next) {
                Some(f) if !out.iter().any(|o| o.common.self_id == f.common.self_id) => {
                    out.push(f)
                }
                _ => break,
            }
        }
        out
    }

    pub fn layers(&self) -> impl Iterator<Item = &Layer> {
        self.designmap.children.iter().filter_map(|c| match c {
            DesignMapChild::Layer(l) => Some(l),
            _ => None,
        })
    }

    /// Index topics (designmap `Index` element), if any.
    pub fn index(&self) -> Option<Index> {
        self.designmap.children.iter().find_map(|c| match c {
            DesignMapChild::Other(Node::Element(e)) if e.name == "Index" => Some(Index::from(e)),
            _ => None,
        })
    }

    /// A unique `Self` id not used anywhere in the model, `u<hex>` style.
    pub fn new_id(&mut self) -> String {
        self.designmap.next_id = self.designmap.next_id.max(0x10000) + 1;
        format!("upu{:x}", self.designmap.next_id)
    }
}

pub fn is_none_ref(r: Option<&str>) -> bool {
    matches!(r, None | Some("n") | Some(""))
}

// ----------------------------------------------------------------- designmap

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesignMap {
    pub decl: Option<Decl>,
    pub prolog: Vec<Node>,
    /// Root `Document` attributes (DOMVersion, Self, StoryList…).
    pub attrs: Attrs,
    pub children: Vec<DesignMapChild>,
    /// Counter for [`Document::new_id`]; not serialized.
    pub next_id: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DesignMapChild {
    Layer(Layer),
    /// `idPkg:<kind> src="…"` reference to a package part.
    PartRef {
        kind: String,
        src: String,
    },
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layer {
    pub self_id: String,
    pub name: String,
    pub visible: Option<bool>,
    pub locked: Option<bool>,
    pub printable: Option<bool>,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

/// Read-only view of the document index.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Index {
    pub self_id: String,
    pub topics: Vec<Topic>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Topic {
    pub self_id: String,
    pub name: String,
    pub sort_order: Option<String>,
    pub topics: Vec<Topic>,
    /// `PageReference` ids under this topic.
    pub page_references: Vec<String>,
}

impl From<&Element> for Index {
    fn from(e: &Element) -> Self {
        fn topic(e: &Element) -> Topic {
            Topic {
                self_id: e.attr("Self").unwrap_or_default().to_string(),
                name: e.attr("Name").unwrap_or_default().to_string(),
                sort_order: e.attr("SortOrder").map(str::to_string),
                topics: e.elements().filter(|c| c.name == "Topic").map(topic).collect(),
                page_references: e
                    .elements()
                    .filter(|c| c.name == "PageReference")
                    .filter_map(|c| c.attr("Self").map(str::to_string))
                    .collect(),
            }
        }
        Index {
            self_id: e.attr("Self").unwrap_or_default().to_string(),
            topics: e.elements().filter(|c| c.name == "Topic").map(topic).collect(),
        }
    }
}

// -------------------------------------------------------------------- spread

/// A `Spread` or `MasterSpread`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spread {
    pub meta: PartMeta,
    pub is_master: bool,
    pub self_id: String,
    /// MasterSpread `Name` (e.g. "A-Master").
    pub name: Option<String>,
    pub item_transform: Option<Matrix>,
    pub attrs: Attrs,
    pub children: Vec<SpreadChild>,
}

impl Spread {
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        self.children.iter().filter_map(|c| match c {
            SpreadChild::Page(p) => Some(p),
            _ => None,
        })
    }

    /// Guides on the spread and on its pages.
    pub fn guides(&self) -> impl Iterator<Item = &Guide> {
        self.children.iter().flat_map(|c| {
            let v: Vec<&Guide> = match c {
                SpreadChild::Guide(g) => vec![g],
                SpreadChild::Page(p) => p.guides().collect(),
                _ => Vec::new(),
            };
            v
        })
    }

    pub fn items(&self) -> impl Iterator<Item = &PageItem> {
        self.children.iter().filter_map(|c| match c {
            SpreadChild::Item(i) => Some(i),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpreadChild {
    Page(Page),
    Guide(Guide),
    Item(PageItem),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub self_id: String,
    pub name: String,
    pub applied_master: Option<String>,
    pub geometric_bounds: Option<Bounds>,
    pub item_transform: Option<Matrix>,
    /// From the `MarginPreference` child.
    pub margins: Option<Margins>,
    pub attrs: Attrs,
    pub children: Vec<PageChild>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageChild {
    Guide(Guide),
    Other(Node),
}

impl Page {
    pub fn guides(&self) -> impl Iterator<Item = &Guide> {
        self.children.iter().filter_map(|c| match c {
            PageChild::Guide(g) => Some(g),
            PageChild::Other(_) => None,
        })
    }

    pub fn width(&self) -> Option<f64> {
        self.geometric_bounds.map(|b| b.width())
    }
    pub fn height(&self) -> Option<f64> {
        self.geometric_bounds.map(|b| b.height())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Margins {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
    pub column_count: u32,
    pub column_gutter: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Guide {
    pub self_id: String,
    /// "Horizontal" or "Vertical".
    pub orientation: String,
    pub location: f64,
    pub page_index: Option<u32>,
    pub item_layer: Option<String>,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

// ---------------------------------------------------------------- page items

#[derive(Debug, Clone, PartialEq)]
pub enum PageItem {
    TextFrame(TextFrame),
    Shape(Shape),
    Group(Group),
    Other(Element),
}

impl PageItem {
    pub fn common(&self) -> Option<&ItemCommon> {
        match self {
            PageItem::TextFrame(t) => Some(&t.common),
            PageItem::Shape(s) => Some(&s.common),
            PageItem::Group(g) => Some(&g.common),
            PageItem::Other(_) => None,
        }
    }

    pub(crate) fn collect_text_frames<'a>(&'a self, out: &mut Vec<&'a TextFrame>) {
        match self {
            PageItem::TextFrame(t) => out.push(t),
            PageItem::Shape(s) => {
                for c in &s.children {
                    if let FrameChild::Item(i) = c {
                        i.collect_text_frames(out)
                    }
                }
            }
            PageItem::Group(g) => {
                for c in &g.children {
                    if let FrameChild::Item(i) = c {
                        i.collect_text_frames(out)
                    }
                }
            }
            PageItem::Other(_) => {}
        }
    }
}

/// Attributes shared by every page item.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemCommon {
    pub self_id: String,
    pub item_transform: Option<Matrix>,
    pub item_layer: Option<String>,
    pub applied_object_style: Option<String>,
    pub fill_color: Option<String>,
    pub stroke_color: Option<String>,
    pub stroke_weight: Option<f64>,
    /// Outline from `Properties/PathGeometry`, in the item's own coordinates.
    pub paths: Vec<Path>,
}

impl ItemCommon {
    /// Bounding box of the path anchors in the parent (spread) coordinates.
    pub fn bounds_in_parent(&self) -> Option<Bounds> {
        let m = self.item_transform.unwrap_or(IDENTITY);
        let mut it = self
            .paths
            .iter()
            .flat_map(|p| p.points.iter())
            .map(|p| transform_point(&m, p.anchor.0, p.anchor.1));
        let (x0, y0) = it.next()?;
        let mut b = Bounds {
            top: y0,
            left: x0,
            bottom: y0,
            right: x0,
        };
        for (x, y) in it {
            b.top = b.top.min(y);
            b.bottom = b.bottom.max(y);
            b.left = b.left.min(x);
            b.right = b.right.max(x);
        }
        Some(b)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    pub open: bool,
    pub points: Vec<PathPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PathPoint {
    pub anchor: (f64, f64),
    pub left: (f64, f64),
    pub right: (f64, f64),
}

impl Path {
    /// Closed rectangle path from bounds (corner points, no curves).
    pub fn rect(b: Bounds) -> Path {
        let pt = |x, y| PathPoint {
            anchor: (x, y),
            left: (x, y),
            right: (x, y),
        };
        Path {
            open: false,
            points: vec![
                pt(b.left, b.top),
                pt(b.left, b.bottom),
                pt(b.right, b.bottom),
                pt(b.right, b.top),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextFrame {
    pub common: ItemCommon,
    pub parent_story: Option<String>,
    pub previous_text_frame: Option<String>,
    pub next_text_frame: Option<String>,
    /// From the `TextFramePreference` child.
    pub columns: ColumnSettings,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColumnSettings {
    pub column_count: Option<u32>,
    pub column_gutter: Option<f64>,
    pub fixed_width: Option<f64>,
    pub use_fixed_width: Option<bool>,
    pub inset_spacing: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShapeKind {
    #[default]
    Rectangle,
    Oval,
    Polygon,
    GraphicLine,
}

impl ShapeKind {
    pub fn element_name(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "Rectangle",
            ShapeKind::Oval => "Oval",
            ShapeKind::Polygon => "Polygon",
            ShapeKind::GraphicLine => "GraphicLine",
        }
    }

    pub fn from_name(name: &str) -> Option<ShapeKind> {
        Some(match name {
            "Rectangle" => ShapeKind::Rectangle,
            "Oval" => ShapeKind::Oval,
            "Polygon" => ShapeKind::Polygon,
            "GraphicLine" => ShapeKind::GraphicLine,
            _ => return None,
        })
    }
}

/// Rectangle, Oval, Polygon or GraphicLine, possibly holding a graphic.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape {
    pub kind: ShapeKind,
    pub common: ItemCommon,
    pub attrs: Attrs,
    pub children: Vec<FrameChild>,
}

impl Shape {
    pub fn graphics(&self) -> impl Iterator<Item = &PlacedGraphic> {
        self.children.iter().filter_map(|c| match c {
            FrameChild::Graphic(g) => Some(g),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Group {
    pub common: ItemCommon,
    pub attrs: Attrs,
    pub children: Vec<FrameChild>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FrameChild {
    Graphic(PlacedGraphic),
    Item(PageItem),
    Other(Node),
}

pub const GRAPHIC_KINDS: &[&str] = &["Image", "EPS", "PDF", "WMF", "PICT", "ImportedPage", "SVG"];

/// Placed `Image`, `EPS`, `PDF`… inside a frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlacedGraphic {
    /// Element name: Image, EPS, PDF, WMF, PICT, ImportedPage, SVG.
    pub kind: String,
    pub self_id: String,
    pub item_transform: Option<Matrix>,
    pub link: Option<Link>,
    pub attrs: Attrs,
    /// Children other than `Link`.
    pub children: Vec<Node>,
}

impl PlacedGraphic {
    /// Base64 payload of an embedded graphic (`Properties/Contents`).
    pub fn embedded_contents(&self) -> Option<String> {
        self.children
            .iter()
            .filter_map(Node::as_element)
            .find(|e| e.name == "Properties")
            .and_then(|p| p.child("Contents"))
            .map(|c| c.text())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Link {
    pub self_id: String,
    pub uri: Option<String>,
    pub stored_state: Option<String>,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

// --------------------------------------------------------------------- story

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Story {
    pub meta: PartMeta,
    pub self_id: String,
    pub attrs: Attrs,
    pub children: Vec<StoryNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StoryNode {
    Paragraph(StyleRange),
    Character(StyleRange),
    Content(Vec<ContentPart>),
    /// `<Br/>`: paragraph end.
    Br,
    /// `<?ACE n?>` special character marker.
    Special(u32),
    Table(Table),
    Footnote(Container),
    /// XMLElement, HyperlinkTextSource, Change, Note… with story content inside.
    Container(Container),
    /// Anchored/inline frames.
    Item(PageItem),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContentPart {
    Text(String),
    /// `<?ACE n?>` inside `<Content>`.
    Special(u32),
    /// Any other processing instruction or comment, verbatim.
    Raw(Node),
}

/// Known `<?ACE n?>` codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialChar {
    EndNestedStyle,
    FootnoteMarker,
    IndentToHere,
    RightIndentTab,
    AutoPageNumber,
    SectionMarker,
    Other(u32),
}

impl SpecialChar {
    pub fn from_ace(code: u32) -> SpecialChar {
        match code {
            3 => SpecialChar::EndNestedStyle,
            4 => SpecialChar::FootnoteMarker,
            7 => SpecialChar::IndentToHere,
            8 => SpecialChar::RightIndentTab,
            18 => SpecialChar::AutoPageNumber,
            19 => SpecialChar::SectionMarker,
            n => SpecialChar::Other(n),
        }
    }

    /// Plain-text stand-in used by text extraction.
    pub fn as_text(self) -> &'static str {
        match self {
            SpecialChar::RightIndentTab => "\t",
            _ => "",
        }
    }
}

/// `ParagraphStyleRange` or `CharacterStyleRange`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleRange {
    /// `AppliedParagraphStyle` / `AppliedCharacterStyle`.
    pub applied_style: Option<String>,
    pub text: TextAttrs,
    pub attrs: Attrs,
    pub children: Vec<StoryNode>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Container {
    pub name: String,
    pub attrs: Attrs,
    pub children: Vec<StoryNode>,
}

/// Text formatting attributes shared by ranges and styles. Values are kept
/// verbatim; World-Ready related ones matter for Indic text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextAttrs {
    pub composer: Option<Composer>,
    pub character_direction: Option<String>,
    pub paragraph_direction: Option<String>,
    pub digits_type: Option<String>,
    pub kashidas: Option<String>,
    pub diacritic_position: Option<String>,
    pub applied_language: Option<String>,
    pub point_size: Option<f64>,
    pub font_style: Option<String>,
    pub justification: Option<String>,
    pub fill_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerKind {
    /// `HL Composer` (Adobe Paragraph Composer).
    Paragraph,
    /// `HL Single`.
    SingleLine,
    /// `HL Composer J`.
    JapaneseParagraph,
    /// `HL Single J`.
    JapaneseSingleLine,
    /// `HL Composer Optyca` (World-Ready Paragraph Composer).
    WorldReadyParagraph,
    /// `HL Single Optyca` (World-Ready Single-line Composer).
    WorldReadySingleLine,
    Other(String),
}

/// `Composer` attribute value, remembering an optional `$ID/` prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Composer {
    pub kind: ComposerKind,
    pub id_prefix: bool,
}

impl Composer {
    pub const WORLD_READY_PARAGRAPH: Composer = Composer {
        kind: ComposerKind::WorldReadyParagraph,
        id_prefix: false,
    };

    pub fn parse(s: &str) -> Composer {
        let (id_prefix, name) = match s.strip_prefix("$ID/") {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let kind = match name {
            "HL Composer" => ComposerKind::Paragraph,
            "HL Single" => ComposerKind::SingleLine,
            "HL Composer J" => ComposerKind::JapaneseParagraph,
            "HL Single J" => ComposerKind::JapaneseSingleLine,
            "HL Composer Optyca" => ComposerKind::WorldReadyParagraph,
            "HL Single Optyca" => ComposerKind::WorldReadySingleLine,
            other => ComposerKind::Other(other.to_string()),
        };
        Composer { kind, id_prefix }
    }

    pub fn name(&self) -> &str {
        match &self.kind {
            ComposerKind::Paragraph => "HL Composer",
            ComposerKind::SingleLine => "HL Single",
            ComposerKind::JapaneseParagraph => "HL Composer J",
            ComposerKind::JapaneseSingleLine => "HL Single J",
            ComposerKind::WorldReadyParagraph => "HL Composer Optyca",
            ComposerKind::WorldReadySingleLine => "HL Single Optyca",
            ComposerKind::Other(s) => s,
        }
    }

    pub fn to_attr(&self) -> String {
        if self.id_prefix {
            format!("$ID/{}", self.name())
        } else {
            self.name().to_string()
        }
    }

    pub fn is_world_ready(&self) -> bool {
        matches!(
            self.kind,
            ComposerKind::WorldReadyParagraph | ComposerKind::WorldReadySingleLine
        )
    }
}

/// True when `text` contains characters of an Indic script (Devanagari to
/// Malayalam/Sinhala, plus Vedic and extended blocks).
pub fn contains_indic(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c as u32,
            0x0900..=0x0DFF | 0x1CD0..=0x1CFF | 0xA830..=0xA83F | 0xA8E0..=0xA8FF | 0x11000..=0x111FF)
    })
}

impl StyleRange {
    /// A new paragraph range holding `text` and a closing `<Br/>`. Indic text
    /// gets the World-Ready Paragraph Composer.
    pub fn paragraph(style: &str, text: &str) -> StyleRange {
        let mut p = StyleRange {
            applied_style: Some(style.to_string()),
            ..Default::default()
        };
        if contains_indic(text) {
            p.text.composer = Some(Composer::WORLD_READY_PARAGRAPH);
        }
        p.children.push(StoryNode::Character(StyleRange {
            applied_style: Some("CharacterStyle/$ID/[No character style]".into()),
            children: vec![
                StoryNode::Content(vec![ContentPart::Text(text.to_string())]),
                StoryNode::Br,
            ],
            ..Default::default()
        }));
        p
    }

    /// `Properties/AppliedFont` text, when set on this range.
    pub fn applied_font(&self) -> Option<String> {
        self.children.iter().find_map(|n| match n {
            StoryNode::Other(Node::Element(e)) if e.name == "Properties" => {
                e.child("AppliedFont").map(|f| f.text())
            }
            _ => None,
        })
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        collect_text(&self.children, &mut s);
        s
    }
}

pub(crate) fn collect_text(nodes: &[StoryNode], out: &mut String) {
    for n in nodes {
        match n {
            StoryNode::Paragraph(r) | StoryNode::Character(r) => collect_text(&r.children, out),
            StoryNode::Content(parts) => {
                for p in parts {
                    match p {
                        ContentPart::Text(t) => out.push_str(t),
                        ContentPart::Special(c) => out.push_str(SpecialChar::from_ace(*c).as_text()),
                        ContentPart::Raw(_) => {}
                    }
                }
            }
            StoryNode::Br => out.push('\n'),
            StoryNode::Special(c) => out.push_str(SpecialChar::from_ace(*c).as_text()),
            StoryNode::Container(c) if c.name != "Note" => collect_text(&c.children, out),
            _ => {}
        }
    }
}

impl Story {
    /// Plain text of the main flow; `<Br/>` becomes `\n`. Tables, footnotes,
    /// notes and anchored frames are left out.
    pub fn text(&self) -> String {
        let mut s = String::new();
        collect_text(&self.children, &mut s);
        s
    }

    /// Paragraph ranges in reading order (inside XMLElement containers too).
    pub fn paragraphs(&self) -> Vec<&StyleRange> {
        fn walk<'a>(nodes: &'a [StoryNode], out: &mut Vec<&'a StyleRange>) {
            for n in nodes {
                match n {
                    StoryNode::Paragraph(p) => out.push(p),
                    StoryNode::Container(c) if c.name != "Note" => walk(&c.children, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.children, &mut out);
        out
    }

    pub fn tables(&self) -> Vec<&Table> {
        fn walk<'a>(nodes: &'a [StoryNode], out: &mut Vec<&'a Table>) {
            for n in nodes {
                match n {
                    StoryNode::Table(t) => out.push(t),
                    StoryNode::Paragraph(r) | StoryNode::Character(r) => walk(&r.children, out),
                    StoryNode::Container(c) | StoryNode::Footnote(c) => walk(&c.children, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.children, &mut out);
        out
    }

    pub fn footnotes(&self) -> Vec<&Container> {
        fn walk<'a>(nodes: &'a [StoryNode], out: &mut Vec<&'a Container>) {
            for n in nodes {
                match n {
                    StoryNode::Footnote(f) => out.push(f),
                    StoryNode::Paragraph(r) | StoryNode::Character(r) => walk(&r.children, out),
                    StoryNode::Container(c) => walk(&c.children, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.children, &mut out);
        out
    }

    /// A new, empty story part.
    pub fn new(self_id: &str) -> Story {
        Story {
            meta: PartMeta::new(format!("Stories/Story_{self_id}.xml"), "idPkg:Story"),
            self_id: self_id.to_string(),
            attrs: Attrs(vec![("Self".into(), self_id.to_string())]),
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub self_id: String,
    pub header_row_count: Option<u32>,
    pub footer_row_count: Option<u32>,
    pub body_row_count: Option<u32>,
    pub column_count: Option<u32>,
    pub attrs: Attrs,
    pub children: Vec<TableChild>,
}

impl Table {
    pub fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.children.iter().filter_map(|c| match c {
            TableChild::Cell(c) => Some(c),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TableChild {
    Row(Element),
    Column(Element),
    Cell(Cell),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    /// `Name="col:row"`.
    pub name: String,
    pub row_span: Option<u32>,
    pub column_span: Option<u32>,
    pub attrs: Attrs,
    pub children: Vec<StoryNode>,
}

impl Cell {
    /// (column, row) from the `Name`.
    pub fn position(&self) -> Option<(u32, u32)> {
        let (c, r) = self.name.split_once(':')?;
        Some((c.parse().ok()?, r.parse().ok()?))
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        collect_text(&self.children, &mut s);
        s
    }
}

// -------------------------------------------------------------------- styles

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Styles {
    pub meta: PartMeta,
    pub children: Vec<StyleNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StyleNode {
    Group(StyleGroup),
    Style(Style),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleGroup {
    /// e.g. RootParagraphStyleGroup, ParagraphStyleGroup.
    pub element: String,
    pub attrs: Attrs,
    pub children: Vec<StyleNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    Paragraph,
    Character,
    Object,
    Table,
    Cell,
    Toc,
}

impl StyleKind {
    pub fn element_name(self) -> &'static str {
        match self {
            StyleKind::Paragraph => "ParagraphStyle",
            StyleKind::Character => "CharacterStyle",
            StyleKind::Object => "ObjectStyle",
            StyleKind::Table => "TableStyle",
            StyleKind::Cell => "CellStyle",
            StyleKind::Toc => "TOCStyle",
        }
    }

    pub fn from_name(n: &str) -> Option<StyleKind> {
        Some(match n {
            "ParagraphStyle" => StyleKind::Paragraph,
            "CharacterStyle" => StyleKind::Character,
            "ObjectStyle" => StyleKind::Object,
            "TableStyle" => StyleKind::Table,
            "CellStyle" => StyleKind::Cell,
            "TOCStyle" => StyleKind::Toc,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub kind: StyleKind,
    pub self_id: String,
    pub name: String,
    /// `Properties/BasedOn`.
    pub based_on: Option<String>,
    pub next_style: Option<String>,
    pub text: TextAttrs,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

impl Style {
    /// A new paragraph style. Pass `indic` to default it to the World-Ready
    /// Paragraph Composer.
    pub fn new_paragraph(name: &str, indic: bool) -> Style {
        let self_id = format!("ParagraphStyle/{name}");
        let mut s = Style {
            kind: StyleKind::Paragraph,
            self_id: self_id.clone(),
            name: name.to_string(),
            based_on: Some("$ID/[No paragraph style]".into()),
            next_style: Some(self_id.clone()),
            text: TextAttrs::default(),
            attrs: Attrs(vec![("Self".into(), self_id), ("Name".into(), name.into())]),
            children: Vec::new(),
        };
        if indic {
            s.text.composer = Some(Composer::WORLD_READY_PARAGRAPH);
        }
        s
    }

    pub fn applied_font(&self) -> Option<String> {
        self.children
            .iter()
            .filter_map(Node::as_element)
            .find(|e| e.name == "Properties")
            .and_then(|p| p.child("AppliedFont"))
            .map(|f| f.text())
    }
}

impl Styles {
    pub fn all(&self) -> Vec<&Style> {
        fn walk<'a>(nodes: &'a [StyleNode], out: &mut Vec<&'a Style>) {
            for n in nodes {
                match n {
                    StyleNode::Style(s) => out.push(s),
                    StyleNode::Group(g) => walk(&g.children, out),
                    StyleNode::Other(_) => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.children, &mut out);
        out
    }

    pub fn of_kind(&self, kind: StyleKind) -> Vec<&Style> {
        self.all().into_iter().filter(|s| s.kind == kind).collect()
    }

    pub fn get(&self, self_id: &str) -> Option<&Style> {
        self.all().into_iter().find(|s| s.self_id == self_id)
    }

    /// The style and its BasedOn ancestors, nearest first. `BasedOn` may be a
    /// full id (`ParagraphStyle/x`) or a bare name (`$ID/[No paragraph style]`).
    pub fn chain(&self, self_id: &str) -> Vec<&Style> {
        let mut out: Vec<&Style> = Vec::new();
        let mut cur = self.get(self_id);
        while let Some(s) = cur {
            if out.iter().any(|o| o.self_id == s.self_id) {
                break;
            }
            out.push(s);
            cur = s.based_on.as_deref().and_then(|b| {
                self.get(b)
                    .or_else(|| self.get(&format!("{}/{}", s.kind.element_name(), b)))
            });
        }
        out
    }

    /// First value found along the inheritance chain.
    pub fn resolve<T>(&self, self_id: &str, f: impl Fn(&Style) -> Option<T>) -> Option<T> {
        self.chain(self_id).into_iter().find_map(f)
    }

    pub fn effective_composer(&self, self_id: &str) -> Option<Composer> {
        self.resolve(self_id, |s| s.text.composer.clone())
    }

    /// Append a style to the matching root group (created if missing).
    pub fn add(&mut self, style: Style) {
        let root = match style.kind {
            StyleKind::Paragraph => "RootParagraphStyleGroup",
            StyleKind::Character => "RootCharacterStyleGroup",
            StyleKind::Object => "RootObjectStyleGroup",
            StyleKind::Table => "RootTableStyleGroup",
            StyleKind::Cell => "RootCellStyleGroup",
            StyleKind::Toc => {
                self.children.push(StyleNode::Style(style));
                return;
            }
        };
        for n in &mut self.children {
            if let StyleNode::Group(g) = n {
                if g.element == root {
                    g.children.push(StyleNode::Style(style));
                    return;
                }
            }
        }
        self.children.push(StyleNode::Group(StyleGroup {
            element: root.into(),
            attrs: Attrs::new(),
            children: vec![StyleNode::Style(style)],
        }));
    }
}

// ------------------------------------------------------------------- graphic

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Graphic {
    pub meta: PartMeta,
    pub children: Vec<GraphicNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GraphicNode {
    Color(Color),
    Tint(Tint),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Color {
    pub self_id: String,
    pub name: String,
    /// `Model`: Process, Spot, Registration, MixedInkModel.
    pub model: Option<String>,
    /// `Space`: CMYK, RGB, LAB.
    pub space: Option<String>,
    pub value: Vec<f64>,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tint {
    pub self_id: String,
    pub name: Option<String>,
    pub base_color: Option<String>,
    pub tint_value: Option<f64>,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

/// A swatch as listed in the Swatches panel.
#[derive(Debug, Clone, PartialEq)]
pub struct SwatchInfo {
    pub self_id: String,
    pub name: String,
    /// Color, Tint, Swatch, Gradient, MixedInk.
    pub kind: String,
    /// `Visible="false"` swatches are internal and not shown in the panel.
    pub visible: bool,
}

impl Graphic {
    pub fn colors(&self) -> impl Iterator<Item = &Color> {
        self.children.iter().filter_map(|c| match c {
            GraphicNode::Color(c) => Some(c),
            _ => None,
        })
    }

    pub fn tints(&self) -> impl Iterator<Item = &Tint> {
        self.children.iter().filter_map(|c| match c {
            GraphicNode::Tint(t) => Some(t),
            _ => None,
        })
    }

    pub fn swatches(&self) -> Vec<SwatchInfo> {
        let mut out = Vec::new();
        for c in &self.children {
            match c {
                GraphicNode::Color(c) => out.push(SwatchInfo {
                    self_id: c.self_id.clone(),
                    name: c.name.clone(),
                    kind: "Color".into(),
                    visible: c.attrs.get("Visible") != Some("false"),
                }),
                GraphicNode::Tint(t) => out.push(SwatchInfo {
                    self_id: t.self_id.clone(),
                    name: t.name.clone().unwrap_or_default(),
                    kind: "Tint".into(),
                    visible: t.attrs.get("Visible") != Some("false"),
                }),
                GraphicNode::Other(Node::Element(e))
                    if matches!(e.name.as_str(), "Swatch" | "Gradient" | "MixedInk") =>
                {
                    out.push(SwatchInfo {
                        self_id: e.attr("Self").unwrap_or_default().into(),
                        name: e.attr("Name").unwrap_or_default().into(),
                        kind: e.name.clone(),
                        visible: e.attr("Visible") != Some("false"),
                    })
                }
                _ => {}
            }
        }
        out
    }
}

// --------------------------------------------------------------------- fonts

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fonts {
    pub meta: PartMeta,
    pub children: Vec<FontsNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FontsNode {
    Family(FontFamily),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FontFamily {
    pub self_id: String,
    pub name: String,
    pub attrs: Attrs,
    pub children: Vec<FontNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FontNode {
    Font(Font),
    Other(Node),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Font {
    pub self_id: String,
    pub font_family: Option<String>,
    pub name: Option<String>,
    pub postscript_name: Option<String>,
    pub font_style_name: Option<String>,
    pub font_type: Option<String>,
    pub status: Option<String>,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

impl Fonts {
    pub fn families(&self) -> impl Iterator<Item = &FontFamily> {
        self.children.iter().filter_map(|c| match c {
            FontsNode::Family(f) => Some(f),
            _ => None,
        })
    }

    pub fn fonts(&self) -> impl Iterator<Item = &Font> {
        self.families().flat_map(|f| {
            f.children.iter().filter_map(|c| match c {
                FontNode::Font(f) => Some(f),
                _ => None,
            })
        })
    }
}

// --------------------------------------------------------------- preferences

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preferences {
    pub meta: PartMeta,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocumentPreference {
    pub page_width: Option<f64>,
    pub page_height: Option<f64>,
    pub facing_pages: Option<bool>,
    pub pages_per_document: Option<u32>,
    pub page_binding: Option<String>,
}

impl Preferences {
    pub fn element(&self, name: &str) -> Option<&Element> {
        self.children
            .iter()
            .filter_map(Node::as_element)
            .find(|e| e.name == name)
    }

    pub fn document_preference(&self) -> Option<DocumentPreference> {
        let e = self.element("DocumentPreference")?;
        Some(DocumentPreference {
            page_width: e.attr("PageWidth").and_then(|v| v.parse().ok()),
            page_height: e.attr("PageHeight").and_then(|v| v.parse().ok()),
            facing_pages: e.attr("FacingPages").and_then(|v| v.parse().ok()),
            pages_per_document: e.attr("PagesPerDocument").and_then(|v| v.parse().ok()),
            page_binding: e.attr("PageBinding").map(str::to_string),
        })
    }
}
