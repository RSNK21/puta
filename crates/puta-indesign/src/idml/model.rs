//! Typed IDML model. Every struct keeps unmodelled attributes in `extra` and
//! unmodelled children in an `Other` variant, so reading and writing a
//! package is lossless.

use crate::attrs::{
    attr_group, child_enum, string_enum, xml_struct, xml_struct_multi, AttrTaker, AttrValue, Child,
    XmlType,
};
use crate::xml::{Attrs, Element, Node};

/// Six-value affine matrix `a b c d tx ty` (IDML `ItemTransform`).
pub type Transform = [f64; 6];
/// `top left bottom right` (IDML `GeometricBounds`).
pub type Bounds = [f64; 4];

pub const IDENTITY: Transform = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Apply a transform to a point.
pub fn transform_point(m: &Transform, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Compose: apply `inner` first, then `outer`.
pub fn compose(outer: &Transform, inner: &Transform) -> Transform {
    [
        outer[0] * inner[0] + outer[2] * inner[1],
        outer[1] * inner[0] + outer[3] * inner[1],
        outer[0] * inner[2] + outer[2] * inner[3],
        outer[1] * inner[2] + outer[3] * inner[3],
        outer[0] * inner[4] + outer[2] * inner[5] + outer[4],
        outer[1] * inner[4] + outer[3] * inner[5] + outer[5],
    ]
}

/// Strip the `$ID/` built-in prefix.
pub fn strip_id_prefix(s: &str) -> &str {
    s.strip_prefix("$ID/").unwrap_or(s)
}

// ---------------------------------------------------------------------------
// World-Ready / Indic-relevant enumerations

/// Paragraph composer kind (`Composer` attribute).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ComposerKind {
    /// `HL Composer` — Adobe Paragraph Composer.
    AdobeParagraph,
    /// `HL Single` — Adobe Single-line Composer.
    AdobeSingleLine,
    /// `HL Composer Optyca` — Adobe World-Ready Paragraph Composer.
    WorldReadyParagraph,
    /// `HL Single Optyca` — Adobe World-Ready Single-line Composer.
    WorldReadySingleLine,
    Other(String),
}

/// `Composer` value; `id_prefix` records whether it was written as `$ID/…`
/// so the value round-trips exactly.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Composer {
    pub kind: ComposerKind,
    pub id_prefix: bool,
}

impl Composer {
    pub const WORLD_READY_PARAGRAPH: Composer = Composer {
        kind: ComposerKind::WorldReadyParagraph,
        id_prefix: false,
    };

    pub fn name(&self) -> &str {
        match &self.kind {
            ComposerKind::AdobeParagraph => "HL Composer",
            ComposerKind::AdobeSingleLine => "HL Single",
            ComposerKind::WorldReadyParagraph => "HL Composer Optyca",
            ComposerKind::WorldReadySingleLine => "HL Single Optyca",
            ComposerKind::Other(s) => s,
        }
    }

    pub fn is_world_ready(&self) -> bool {
        matches!(
            self.kind,
            ComposerKind::WorldReadyParagraph | ComposerKind::WorldReadySingleLine
        )
    }
}

impl AttrValue for Composer {
    fn parse_attr(s: &str) -> Option<Self> {
        let id_prefix = s.starts_with("$ID/");
        let kind = match strip_id_prefix(s) {
            "HL Composer" => ComposerKind::AdobeParagraph,
            "HL Single" => ComposerKind::AdobeSingleLine,
            "HL Composer Optyca" => ComposerKind::WorldReadyParagraph,
            "HL Single Optyca" => ComposerKind::WorldReadySingleLine,
            o => ComposerKind::Other(o.to_string()),
        };
        Some(Composer { kind, id_prefix })
    }
    fn format_attr(&self) -> String {
        if self.id_prefix {
            format!("$ID/{}", self.name())
        } else {
            self.name().to_string()
        }
    }
}

string_enum!(
    /// `CharacterDirection`.
    CharacterDirection {
        Default = "DefaultDirection",
        LeftToRight = "LeftToRightDirection",
        RightToLeft = "RightToLeftDirection",
    }
);

string_enum!(
    /// `ParagraphDirection`.
    ParagraphDirection {
        LeftToRight = "LeftToRightDirection",
        RightToLeft = "RightToLeftDirection",
    }
);

string_enum!(
    /// `DigitsType`.
    DigitsType {
        Default = "DefaultDigits",
        Arabic = "ArabicDigits",
        Hindi = "HindiDigits",
        Farsi = "FarsiDigits",
        FullFarsi = "FullFarsiDigits",
        Native = "NativeDigits",
        Devanagari = "DevanagariDigits",
        Bengali = "BengaliDigits",
        Gujarati = "GujaratiDigits",
        Gurmukhi = "GurmukhiDigits",
        Kannada = "KannadaDigits",
        Malayalam = "MalayalamDigits",
        Oriya = "OriyaDigits",
        Tamil = "TamilDigits",
        Telugu = "TeluguDigits",
        Thai = "ThaiDigits",
    }
);

string_enum!(
    /// `Kashidas`.
    Kashidas {
        Default = "DefaultKashidas",
        Off = "KashidasOff",
    }
);

string_enum!(
    /// `DiacriticPosition`.
    DiacriticPosition {
        Default = "DefaultPosition",
        Loose = "LoosePosition",
        Medium = "MediumPosition",
        Tight = "TightPosition",
        OpenType = "OpentypePosition",
        OpenTypeFromBaseline = "OpentypePositionFromBaseline",
    }
);

attr_group!(
    /// Text formatting attributes shared by paragraph/character style ranges
    /// and paragraph/character styles. Only explicitly present values are
    /// set; inherited defaults are never materialised.
    TextAttrs {
        font_style: String = "FontStyle",
        point_size: f64 = "PointSize",
        leading: f64 = "Leading",
        tracking: f64 = "Tracking",
        kerning_method: String = "KerningMethod",
        fill_color: String = "FillColor",
        fill_tint: f64 = "FillTint",
        stroke_color: String = "StrokeColor",
        stroke_weight: f64 = "StrokeWeight",
        capitalization: String = "Capitalization",
        position: String = "Position",
        underline: bool = "Underline",
        strike_thru: bool = "StrikeThru",
        ligatures: bool = "Ligatures",
        horizontal_scale: f64 = "HorizontalScale",
        vertical_scale: f64 = "VerticalScale",
        baseline_shift: f64 = "BaselineShift",
        skew: f64 = "Skew",
        justification: String = "Justification",
        first_line_indent: f64 = "FirstLineIndent",
        left_indent: f64 = "LeftIndent",
        right_indent: f64 = "RightIndent",
        last_line_indent: f64 = "LastLineIndent",
        space_before: f64 = "SpaceBefore",
        space_after: f64 = "SpaceAfter",
        hyphenation: bool = "Hyphenation",
        drop_cap_characters: i32 = "DropCapCharacters",
        drop_cap_lines: i32 = "DropCapLines",
        keep_with_next: i32 = "KeepWithNext",
        keep_lines_together: bool = "KeepLinesTogether",
        applied_language: String = "AppliedLanguage",
        composer: Composer = "Composer",
        character_direction: CharacterDirection = "CharacterDirection",
        paragraph_direction: ParagraphDirection = "ParagraphDirection",
        paragraph_justification: String = "ParagraphJustification",
        digits_type: DigitsType = "DigitsType",
        kashidas: Kashidas = "Kashidas",
        diacritic_position: DiacriticPosition = "DiacriticPosition",
        keyboard_direction: CharacterDirection = "KeyboardDirection",
    }
);

// ---------------------------------------------------------------------------
// Properties (nested typed values such as AppliedFont, BasedOn, PathGeometry)

xml_struct!(
    /// `<Properties>`: nested property elements, kept as generic XML with
    /// typed accessors.
    Properties = "Properties" {}
    children Node
);

impl Properties {
    pub fn get(&self, name: &str) -> Option<&Element> {
        self.children.iter().find_map(|n| match n {
            Node::Element(e) if e.name == name => Some(e),
            _ => None,
        })
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(Element::text)
    }

    /// Set `<name type="ty">value</name>`, replacing an existing entry.
    pub fn set_text(&mut self, name: &str, ty: &str, value: &str) {
        let mut e = Element::new(name);
        e.attrs.push(("type".into(), ty.into()));
        e.children.push(Node::Text(value.into()));
        match self
            .children
            .iter_mut()
            .find(|n| matches!(n, Node::Element(x) if x.name == name))
        {
            Some(slot) => *slot = Node::Element(e),
            None => self.children.push(Node::Element(e)),
        }
    }

    /// Path geometry (`PathGeometry/GeometryPathType`), in inner coordinates.
    pub fn path_geometry(&self) -> Vec<GeometryPath> {
        let Some(pg) = self.get("PathGeometry") else {
            return Vec::new();
        };
        pg.elements()
            .filter(|e| e.name == "GeometryPathType")
            .map(|gp| {
                let open = gp.attr("PathOpen") == Some("true");
                let mut points = Vec::new();
                if let Some(arr) = gp.child("PathPointArray") {
                    for p in arr.elements().filter(|e| e.name == "PathPointType") {
                        let pt = |k: &str| {
                            p.attr(k)
                                .and_then(<[f64; 2]>::parse_attr)
                                .map(|a| (a[0], a[1]))
                        };
                        if let Some(anchor) = pt("Anchor") {
                            points.push(PathPoint {
                                anchor,
                                left: pt("LeftDirection").unwrap_or(anchor),
                                right: pt("RightDirection").unwrap_or(anchor),
                            });
                        }
                    }
                }
                GeometryPath { open, points }
            })
            .collect()
    }

    /// Build a closed or open polyline/bezier `PathGeometry` element.
    pub fn set_path_geometry(&mut self, paths: &[GeometryPath]) {
        let mut pg = Element::new("PathGeometry");
        for path in paths {
            let mut gp = Element::new("GeometryPathType");
            gp.set_attr("PathOpen", path.open.to_string());
            let mut arr = Element::new("PathPointArray");
            for p in &path.points {
                let mut e = Element::new("PathPointType");
                let f = |(x, y): (f64, f64)| [x, y].format_attr();
                e.set_attr("Anchor", f(p.anchor));
                e.set_attr("LeftDirection", f(p.left));
                e.set_attr("RightDirection", f(p.right));
                arr.children.push(Node::Element(e));
            }
            gp.children.push(Node::Element(arr));
            pg.children.push(Node::Element(gp));
        }
        self.children
            .retain(|n| !matches!(n, Node::Element(x) if x.name == "PathGeometry"));
        self.children.push(Node::Element(pg));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathPoint {
    pub anchor: (f64, f64),
    pub left: (f64, f64),
    pub right: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeometryPath {
    pub open: bool,
    pub points: Vec<PathPoint>,
}

impl GeometryPath {
    /// Closed rectangle path with corner points `(left, top)`–`(right, bottom)`.
    pub fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        let p = |x, y| PathPoint {
            anchor: (x, y),
            left: (x, y),
            right: (x, y),
        };
        GeometryPath {
            open: false,
            points: vec![
                p(left, top),
                p(left, bottom),
                p(right, bottom),
                p(right, top),
            ],
        }
    }
}

// ---------------------------------------------------------------------------
// designmap.xml

/// Reference from designmap.xml to a package part (`<idPkg:Story src=…/>`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PackageRef {
    /// Element name, e.g. `idPkg:Story`.
    pub kind: String,
    pub src: String,
    pub extra: Attrs,
}

impl XmlType for PackageRef {
    fn accepts(name: &str) -> bool {
        name.starts_with("idPkg:")
    }
    fn from_element(e: Element) -> Self {
        let mut t = AttrTaker::new(e.attrs);
        PackageRef {
            kind: e.name,
            src: t.take("src").unwrap_or_default(),
            extra: t.finish(),
        }
    }
    fn to_element(&self) -> Element {
        let mut attrs = vec![("src".to_string(), self.src.clone())];
        attrs.extend(self.extra.iter().cloned());
        Element {
            name: self.kind.clone(),
            attrs,
            children: Vec::new(),
        }
    }
}

xml_struct!(
    Layer = "Layer" {
        self_id: String = "Self",
        name: String = "Name",
        visible: bool = "Visible",
        locked: bool = "Locked",
        printable: bool = "Printable",
    }
    children Node
);

xml_struct!(
    Section = "Section" {
        self_id: String = "Self",
        name: String = "Name",
        marker: String = "Marker",
        page_start: String = "PageStart",
        continue_numbering: bool = "ContinueNumbering",
        page_number_start: i32 = "PageNumberStart",
        include_section_prefix: bool = "IncludeSectionPrefix",
        section_prefix: String = "SectionPrefix",
    }
    children Node
);

xml_struct!(
    /// Index topic (nested).
    Topic = "Topic" {
        self_id: String = "Self",
        name: String = "Name",
        sort_order: String = "SortOrder",
    }
    children IndexChild
);

xml_struct!(
    Index = "Index" {
        self_id: String = "Self",
    }
    children IndexChild
);

child_enum!(IndexChild { Topic(Topic) });

xml_struct!(
    Language = "Language" {
        self_id: String = "Self",
        name: String = "Name",
    }
    children Node
);

child_enum!(DocChild {
    PackageRef(PackageRef),
    Language(Language),
    Layer(Layer),
    Section(Section),
    Index(Index),
});

xml_struct!(
    /// Root `<Document>` element of designmap.xml.
    DesignDocument = "Document" {
        dom_version: String = "DOMVersion",
        self_id: String = "Self",
        story_list: Vec<String> = "StoryList",
        zero_point: Vec<f64> = "ZeroPoint",
        active_layer: String = "ActiveLayer",
    }
    children DocChild
);

impl DesignDocument {
    pub fn package_refs(&self) -> impl Iterator<Item = &PackageRef> {
        self.children.iter().filter_map(|c| match c {
            DocChild::PackageRef(r) => Some(r),
            _ => None,
        })
    }
    pub fn layers(&self) -> impl Iterator<Item = &Layer> {
        self.children.iter().filter_map(|c| match c {
            DocChild::Layer(l) => Some(l),
            _ => None,
        })
    }
    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        self.children.iter().filter_map(|c| match c {
            DocChild::Section(s) => Some(s),
            _ => None,
        })
    }
    pub fn index(&self) -> Option<&Index> {
        self.children.iter().find_map(|c| match c {
            DocChild::Index(i) => Some(i),
            _ => None,
        })
    }
}

// ---------------------------------------------------------------------------
// Spreads, pages, guides, page items

xml_struct!(
    MarginPreference = "MarginPreference" {
        column_count: u32 = "ColumnCount",
        column_gutter: f64 = "ColumnGutter",
        top: f64 = "Top",
        bottom: f64 = "Bottom",
        left: f64 = "Left",
        right: f64 = "Right",
        column_direction: String = "ColumnDirection",
        columns_positions: Vec<f64> = "ColumnsPositions",
    }
    children Node
);

child_enum!(PageChild {
    Properties(Properties),
    MarginPreference(MarginPreference),
    Guide(Guide),
});

xml_struct!(
    Page = "Page" {
        self_id: String = "Self",
        name: String = "Name",
        applied_master: String = "AppliedMaster",
        item_transform: Transform = "ItemTransform",
        geometric_bounds: Bounds = "GeometricBounds",
        override_list: Vec<String> = "OverrideList",
        master_page_transform: Transform = "MasterPageTransform",
    }
    children PageChild
);

impl Page {
    pub fn margin_preference(&self) -> Option<&MarginPreference> {
        self.children.iter().find_map(|c| match c {
            PageChild::MarginPreference(m) => Some(m),
            _ => None,
        })
    }
    pub fn guides(&self) -> impl Iterator<Item = &Guide> {
        self.children.iter().filter_map(|c| match c {
            PageChild::Guide(g) => Some(g),
            _ => None,
        })
    }
    /// Width and height from `GeometricBounds`.
    pub fn size(&self) -> Option<(f64, f64)> {
        self.geometric_bounds.map(|b| (b[3] - b[1], b[2] - b[0]))
    }
}

xml_struct!(
    Guide = "Guide" {
        self_id: String = "Self",
        orientation: String = "Orientation",
        location: f64 = "Location",
        fit_to_page: bool = "FitToPage",
        item_layer: String = "ItemLayer",
        page_index: i32 = "PageIndex",
        locked: bool = "Locked",
    }
    children Node
);

xml_struct!(
    TextFramePreference = "TextFramePreference" {
        text_column_count: u32 = "TextColumnCount",
        text_column_gutter: f64 = "TextColumnGutter",
        text_column_fixed_width: f64 = "TextColumnFixedWidth",
        use_fixed_column_width: bool = "UseFixedColumnWidth",
        first_baseline_offset: String = "FirstBaselineOffset",
        vertical_justification: String = "VerticalJustification",
        inset_spacing: Vec<f64> = "InsetSpacing",
        auto_sizing_type: String = "AutoSizingType",
    }
    children Node
);

xml_struct!(
    Link = "Link" {
        self_id: String = "Self",
        link_resource_uri: String = "LinkResourceURI",
        link_resource_format: String = "LinkResourceFormat",
        stored_state: String = "StoredState",
        link_resource_size: String = "LinkResourceSize",
    }
    children Node
);

child_enum!(ImageChild {
    Properties(Properties),
    Link(Link),
});

xml_struct_multi!(
    /// Placed graphic: `Image`, `PDF`, `EPS`, `WMF`, `PICT`, `ImportedPage`.
    Image = ["Image", "PDF", "EPS", "WMF", "PICT", "ImportedPage"] {
        self_id: String = "Self",
        item_transform: Transform = "ItemTransform",
        actual_ppi: Vec<f64> = "ActualPpi",
        effective_ppi: Vec<f64> = "EffectivePpi",
        image_type_name: String = "ImageTypeName",
    }
    children ImageChild
);

impl Image {
    pub fn link(&self) -> Option<&Link> {
        self.children.iter().find_map(|c| match c {
            ImageChild::Link(l) => Some(l),
            _ => None,
        })
    }
    /// Base64 payload of an embedded image (`Properties/Contents`).
    pub fn embedded_contents(&self) -> Option<String> {
        self.children.iter().find_map(|c| match c {
            ImageChild::Properties(p) => p.text("Contents"),
            _ => None,
        })
    }
}

child_enum!(
    /// Child of a page item.
    ItemChild {
        Properties(Properties),
        TextFramePreference(TextFramePreference),
        Image(Image),
        Item(PageItem),
    }
);

xml_struct!(
    TextFrame = "TextFrame" {
        self_id: String = "Self",
        name: String = "Name",
        parent_story: String = "ParentStory",
        previous_text_frame: String = "PreviousTextFrame",
        next_text_frame: String = "NextTextFrame",
        content_type: String = "ContentType",
        item_layer: String = "ItemLayer",
        item_transform: Transform = "ItemTransform",
        applied_object_style: String = "AppliedObjectStyle",
        fill_color: String = "FillColor",
        stroke_color: String = "StrokeColor",
        stroke_weight: f64 = "StrokeWeight",
        visible: bool = "Visible",
        locked: bool = "Locked",
    }
    children ItemChild
);

impl TextFrame {
    pub fn preference(&self) -> Option<&TextFramePreference> {
        self.children.iter().find_map(|c| match c {
            ItemChild::TextFramePreference(p) => Some(p),
            _ => None,
        })
    }
    pub fn previous(&self) -> Option<&str> {
        self.previous_text_frame.as_deref().filter(|s| *s != "n")
    }
    pub fn next(&self) -> Option<&str> {
        self.next_text_frame.as_deref().filter(|s| *s != "n")
    }
}

xml_struct_multi!(
    /// `Rectangle`, `Oval`, `Polygon` or `GraphicLine`.
    Shape = ["Rectangle", "Oval", "Polygon", "GraphicLine"] {
        self_id: String = "Self",
        name: String = "Name",
        content_type: String = "ContentType",
        item_layer: String = "ItemLayer",
        item_transform: Transform = "ItemTransform",
        applied_object_style: String = "AppliedObjectStyle",
        fill_color: String = "FillColor",
        stroke_color: String = "StrokeColor",
        stroke_weight: f64 = "StrokeWeight",
        visible: bool = "Visible",
        locked: bool = "Locked",
    }
    children ItemChild
);

impl Shape {
    pub fn images(&self) -> impl Iterator<Item = &Image> {
        self.children.iter().filter_map(|c| match c {
            ItemChild::Image(i) => Some(i),
            _ => None,
        })
    }
}

xml_struct!(
    Group = "Group" {
        self_id: String = "Self",
        name: String = "Name",
        item_layer: String = "ItemLayer",
        item_transform: Transform = "ItemTransform",
        applied_object_style: String = "AppliedObjectStyle",
        visible: bool = "Visible",
        locked: bool = "Locked",
    }
    children ItemChild
);

/// A page item on a spread, in a group, or anchored in text.
#[derive(Debug, Clone, PartialEq)]
pub enum PageItem {
    TextFrame(TextFrame),
    Shape(Shape),
    Group(Group),
}

impl XmlType for PageItem {
    fn accepts(name: &str) -> bool {
        TextFrame::accepts(name) || Shape::accepts(name) || Group::accepts(name)
    }
    fn from_element(e: Element) -> Self {
        if TextFrame::accepts(&e.name) {
            PageItem::TextFrame(TextFrame::from_element(e))
        } else if Group::accepts(&e.name) {
            PageItem::Group(Group::from_element(e))
        } else {
            PageItem::Shape(Shape::from_element(e))
        }
    }
    fn to_element(&self) -> Element {
        match self {
            PageItem::TextFrame(t) => t.to_element(),
            PageItem::Shape(s) => s.to_element(),
            PageItem::Group(g) => g.to_element(),
        }
    }
}

impl PageItem {
    pub fn self_id(&self) -> Option<&str> {
        match self {
            PageItem::TextFrame(t) => t.self_id.as_deref(),
            PageItem::Shape(s) => s.self_id.as_deref(),
            PageItem::Group(g) => g.self_id.as_deref(),
        }
    }
    pub fn item_transform(&self) -> Transform {
        match self {
            PageItem::TextFrame(t) => t.item_transform,
            PageItem::Shape(s) => s.item_transform,
            PageItem::Group(g) => g.item_transform,
        }
        .unwrap_or(IDENTITY)
    }
    pub fn children(&self) -> &[ItemChild] {
        match self {
            PageItem::TextFrame(t) => &t.children,
            PageItem::Shape(s) => &s.children,
            PageItem::Group(g) => &g.children,
        }
    }
    pub fn properties(&self) -> Option<&Properties> {
        self.children().iter().find_map(|c| match c {
            ItemChild::Properties(p) => Some(p),
            _ => None,
        })
    }
    /// Path geometry in the item's inner coordinate space.
    pub fn path_geometry(&self) -> Vec<GeometryPath> {
        self.properties()
            .map(Properties::path_geometry)
            .unwrap_or_default()
    }
    /// Bounding box `(left, top, right, bottom)` of the anchors in the
    /// parent's coordinate space (spread coordinates for spread items).
    pub fn bounds_in_parent(&self) -> Option<(f64, f64, f64, f64)> {
        let m = self.item_transform();
        let mut it = self
            .path_geometry()
            .into_iter()
            .flat_map(|p| p.points)
            .map(|p| transform_point(&m, p.anchor.0, p.anchor.1));
        let (x0, y0) = it.next()?;
        Some(it.fold((x0, y0, x0, y0), |(l, t, r, b), (x, y)| {
            (l.min(x), t.min(y), r.max(x), b.max(y))
        }))
    }
    /// Recursively collect this item and all nested items.
    pub fn walk<'a>(&'a self, out: &mut Vec<&'a PageItem>) {
        out.push(self);
        for c in self.children() {
            if let ItemChild::Item(i) = c {
                i.walk(out);
            }
        }
    }
}

child_enum!(SpreadChild {
    Page(Page),
    Guide(Guide),
    Item(PageItem),
});

xml_struct!(
    Spread = "Spread" {
        self_id: String = "Self",
        page_count: u32 = "PageCount",
        binding_location: i32 = "BindingLocation",
        item_transform: Transform = "ItemTransform",
        show_master_items: bool = "ShowMasterItems",
        allow_page_shuffle: bool = "AllowPageShuffle",
    }
    children SpreadChild
);

xml_struct!(
    MasterSpread = "MasterSpread" {
        self_id: String = "Self",
        name: String = "Name",
        name_prefix: String = "NamePrefix",
        base_name: String = "BaseName",
        based_on: String = "BasedOn",
        page_count: u32 = "PageCount",
        item_transform: Transform = "ItemTransform",
        show_master_items: bool = "ShowMasterItems",
    }
    children SpreadChild
);

macro_rules! spread_accessors {
    ($t:ty) => {
        impl $t {
            pub fn pages(&self) -> impl Iterator<Item = &Page> {
                self.children.iter().filter_map(|c| match c {
                    SpreadChild::Page(p) => Some(p),
                    _ => None,
                })
            }
            /// Guides on the spread's pages and on the pasteboard.
            pub fn guides(&self) -> impl Iterator<Item = &Guide> {
                self.children.iter().flat_map(|c| {
                    let (page, spread) = match c {
                        SpreadChild::Page(p) => (Some(p), None),
                        SpreadChild::Guide(g) => (None, Some(g)),
                        _ => (None, None),
                    };
                    page.into_iter().flat_map(Page::guides).chain(spread)
                })
            }
            /// Top-level page items.
            pub fn items(&self) -> impl Iterator<Item = &PageItem> {
                self.children.iter().filter_map(|c| match c {
                    SpreadChild::Item(i) => Some(i),
                    _ => None,
                })
            }
            /// All page items including nested ones (groups, frames).
            pub fn all_items(&self) -> Vec<&PageItem> {
                let mut out = Vec::new();
                for i in self.items() {
                    i.walk(&mut out);
                }
                out
            }
        }
    };
}
spread_accessors!(Spread);
spread_accessors!(MasterSpread);

// ---------------------------------------------------------------------------
// Stories

/// Special character carried as `<?ACE n?>` (n = hexadecimal code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpecialChar(pub u32);

impl SpecialChar {
    pub const END_NESTED_STYLE: SpecialChar = SpecialChar(0x03);
    pub const FOOTNOTE_MARKER: SpecialChar = SpecialChar(0x04);
    pub const INDENT_TO_HERE: SpecialChar = SpecialChar(0x07);
    pub const RIGHT_INDENT_TAB: SpecialChar = SpecialChar(0x08);
    pub const AUTO_PAGE_NUMBER: SpecialChar = SpecialChar(0x18);
    pub const SECTION_MARKER: SpecialChar = SpecialChar(0x19);

    pub fn name(&self) -> &'static str {
        match self.0 {
            0x03 => "EndNestedStyle",
            0x04 => "FootnoteMarker",
            0x07 => "IndentToHere",
            0x08 => "RightIndentTab",
            0x18 => "AutoPageNumber",
            0x19 => "SectionMarker",
            _ => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContentPart {
    Text(String),
    Special(SpecialChar),
    /// Any other node inside `<Content>`, kept verbatim.
    Other(Node),
}

impl Child for ContentPart {
    fn from_node(n: Node) -> Option<Self> {
        Some(match n {
            Node::Text(t) => ContentPart::Text(t),
            Node::PI(target, content) if target == "ACE" => {
                match u32::from_str_radix(content.trim(), 16) {
                    Ok(v) => ContentPart::Special(SpecialChar(v)),
                    Err(_) => ContentPart::Other(Node::PI(target, content)),
                }
            }
            other => ContentPart::Other(other),
        })
    }
    fn to_node(&self) -> Node {
        match self {
            ContentPart::Text(t) => Node::Text(t.clone()),
            ContentPart::Special(s) => Node::PI("ACE".into(), format!("{:x}", s.0)),
            ContentPart::Other(n) => n.clone(),
        }
    }
}

xml_struct!(
    /// `<Content>`: text with interleaved special characters.
    Content = "Content" {}
    children ContentPart
);

impl Content {
    pub fn from_text(s: &str) -> Self {
        Content {
            children: vec![ContentPart::Text(s.to_string())],
            ..Default::default()
        }
    }
    /// Plain text; special characters become their control code point.
    pub fn plain_text(&self) -> String {
        let mut s = String::new();
        for p in &self.children {
            match p {
                ContentPart::Text(t) => s.push_str(t),
                ContentPart::Special(c) => s.extend(char::from_u32(c.0)),
                ContentPart::Other(_) => {}
            }
        }
        s
    }
}

xml_struct!(Br = "Br" {} children Node);

xml_struct!(
    StoryPreference = "StoryPreference" {
        optical_margin_alignment: bool = "OpticalMarginAlignment",
        optical_margin_size: f64 = "OpticalMarginSize",
        frame_type: String = "FrameType",
        story_orientation: String = "StoryOrientation",
        story_direction: String = "StoryDirection",
    }
    children Node
);

xml_struct!(
    ParagraphStyleRange = "ParagraphStyleRange" {
        applied_paragraph_style: String = "AppliedParagraphStyle",
    }
    group text: TextAttrs;
    children TextNode
);

xml_struct!(
    CharacterStyleRange = "CharacterStyleRange" {
        applied_character_style: String = "AppliedCharacterStyle",
    }
    group text: TextAttrs;
    children TextNode
);

macro_rules! range_props {
    ($t:ty) => {
        impl $t {
            pub fn properties(&self) -> Option<&Properties> {
                self.children.iter().find_map(|c| match c {
                    TextNode::Properties(p) => Some(p),
                    _ => None,
                })
            }
            /// `Properties/AppliedFont`.
            pub fn applied_font(&self) -> Option<String> {
                self.properties().and_then(|p| p.text("AppliedFont"))
            }
        }
    };
}
range_props!(ParagraphStyleRange);
range_props!(CharacterStyleRange);

xml_struct!(
    Footnote = "Footnote" {
        self_id: String = "Self",
    }
    children TextNode
);

xml_struct!(
    Row = "Row" {
        self_id: String = "Self",
        name: String = "Name",
        single_row_height: f64 = "SingleRowHeight",
        minimum_height: f64 = "MinimumHeight",
    }
    children Node
);

xml_struct!(
    Column = "Column" {
        self_id: String = "Self",
        name: String = "Name",
        single_column_width: f64 = "SingleColumnWidth",
    }
    children Node
);

xml_struct!(
    Cell = "Cell" {
        self_id: String = "Self",
        name: String = "Name",
        row_span: i32 = "RowSpan",
        column_span: i32 = "ColumnSpan",
        applied_cell_style: String = "AppliedCellStyle",
    }
    children TextNode
);

impl Cell {
    /// `(column, row)` from `Name="c:r"`.
    pub fn position(&self) -> Option<(u32, u32)> {
        let (c, r) = self.name.as_deref()?.split_once(':')?;
        Some((c.parse().ok()?, r.parse().ok()?))
    }
}

child_enum!(TableChild {
    Properties(Properties),
    Row(Row),
    Column(Column),
    Cell(Cell),
});

xml_struct!(
    Table = "Table" {
        self_id: String = "Self",
        header_row_count: u32 = "HeaderRowCount",
        footer_row_count: u32 = "FooterRowCount",
        body_row_count: u32 = "BodyRowCount",
        column_count: u32 = "ColumnCount",
        applied_table_style: String = "AppliedTableStyle",
        table_direction: String = "TableDirection",
    }
    children TableChild
);

impl Table {
    pub fn cells(&self) -> impl Iterator<Item = &Cell> {
        self.children.iter().filter_map(|c| match c {
            TableChild::Cell(x) => Some(x),
            _ => None,
        })
    }
}

/// Any other element in text flow (XMLElement, HyperlinkTextSource, Note,
/// Change, …). Its children are parsed as text nodes so text inside it
/// stays reachable.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextContainer {
    pub name: String,
    pub attrs: Attrs,
    pub children: Vec<TextNode>,
}

/// A node in story text flow.
#[derive(Debug, Clone, PartialEq)]
pub enum TextNode {
    ParagraphStyleRange(ParagraphStyleRange),
    CharacterStyleRange(CharacterStyleRange),
    Content(Content),
    Br(Br),
    Properties(Properties),
    StoryPreference(StoryPreference),
    Table(Table),
    Footnote(Footnote),
    Item(PageItem),
    Container(TextContainer),
    /// Non-element node (stray text, comment, PI), kept verbatim.
    Other(Node),
}

impl Child for TextNode {
    fn from_node(n: Node) -> Option<Self> {
        let e = match n {
            Node::Element(e) => e,
            other => return Some(TextNode::Other(other)),
        };
        Some(match e.name.as_str() {
            "ParagraphStyleRange" => {
                TextNode::ParagraphStyleRange(ParagraphStyleRange::from_element(e))
            }
            "CharacterStyleRange" => {
                TextNode::CharacterStyleRange(CharacterStyleRange::from_element(e))
            }
            "Content" => TextNode::Content(Content::from_element(e)),
            "Br" => TextNode::Br(Br::from_element(e)),
            "Properties" => TextNode::Properties(Properties::from_element(e)),
            "StoryPreference" => TextNode::StoryPreference(StoryPreference::from_element(e)),
            "Table" => TextNode::Table(Table::from_element(e)),
            "Footnote" => TextNode::Footnote(Footnote::from_element(e)),
            n if PageItem::accepts(n) => TextNode::Item(PageItem::from_element(e)),
            _ => TextNode::Container(TextContainer {
                name: e.name,
                attrs: e.attrs,
                children: crate::attrs::children_from(e.children),
            }),
        })
    }
    fn to_node(&self) -> Node {
        Node::Element(match self {
            TextNode::ParagraphStyleRange(x) => x.to_element(),
            TextNode::CharacterStyleRange(x) => x.to_element(),
            TextNode::Content(x) => x.to_element(),
            TextNode::Br(x) => x.to_element(),
            TextNode::Properties(x) => x.to_element(),
            TextNode::StoryPreference(x) => x.to_element(),
            TextNode::Table(x) => x.to_element(),
            TextNode::Footnote(x) => x.to_element(),
            TextNode::Item(x) => x.to_element(),
            TextNode::Container(c) => Element {
                name: c.name.clone(),
                attrs: c.attrs.clone(),
                children: crate::attrs::children_to(&c.children),
            },
            TextNode::Other(n) => return n.clone(),
        })
    }
}

impl TextNode {
    fn children(&self) -> &[TextNode] {
        match self {
            TextNode::ParagraphStyleRange(x) => &x.children,
            TextNode::CharacterStyleRange(x) => &x.children,
            TextNode::Footnote(x) => &x.children,
            TextNode::Container(x) => &x.children,
            _ => &[],
        }
    }
}

/// Plain text of a node sequence: `Br` → `\n` (paragraph/line break as
/// stored), special characters → control code points. Footnote and table
/// text are included inline.
pub fn plain_text(nodes: &[TextNode]) -> String {
    fn walk(nodes: &[TextNode], out: &mut String) {
        for n in nodes {
            match n {
                TextNode::Content(c) => out.push_str(&c.plain_text()),
                TextNode::Br(_) => out.push('\n'),
                TextNode::Table(t) => {
                    for c in t.cells() {
                        walk(&c.children, out);
                        out.push('\t');
                    }
                }
                other => walk(other.children(), out),
            }
        }
    }
    let mut s = String::new();
    walk(nodes, &mut s);
    s
}

/// Visit every paragraph style range (depth first, including inside
/// containers, footnotes and table cells).
pub fn paragraph_ranges<'a>(nodes: &'a [TextNode], out: &mut Vec<&'a ParagraphStyleRange>) {
    for n in nodes {
        match n {
            TextNode::ParagraphStyleRange(p) => {
                out.push(p);
                paragraph_ranges(&p.children, out);
            }
            TextNode::Table(t) => {
                for c in t.cells() {
                    paragraph_ranges(&c.children, out);
                }
            }
            other => paragraph_ranges(other.children(), out),
        }
    }
}

xml_struct!(
    Story = "Story" {
        self_id: String = "Self",
        applied_toc_style: String = "AppliedTOCStyle",
        track_changes: bool = "TrackChanges",
        story_title: String = "StoryTitle",
        applied_named_grid: String = "AppliedNamedGrid",
        user_text: bool = "UserText",
    }
    children TextNode
);

impl Story {
    pub fn plain_text(&self) -> String {
        plain_text(&self.children)
    }
    pub fn paragraph_ranges(&self) -> Vec<&ParagraphStyleRange> {
        let mut v = Vec::new();
        paragraph_ranges(&self.children, &mut v);
        v
    }
}

// ---------------------------------------------------------------------------
// Styles.xml

child_enum!(StyleChildNode { Properties(Properties) });

xml_struct!(
    ParagraphStyle = "ParagraphStyle" {
        self_id: String = "Self",
        name: String = "Name",
        next_style: String = "NextStyle",
        imported: bool = "Imported",
    }
    group text: TextAttrs;
    children StyleChildNode
);

xml_struct!(
    CharacterStyle = "CharacterStyle" {
        self_id: String = "Self",
        name: String = "Name",
        imported: bool = "Imported",
    }
    group text: TextAttrs;
    children StyleChildNode
);

macro_rules! style_props {
    ($t:ty) => {
        impl $t {
            pub fn properties(&self) -> Option<&Properties> {
                self.children.iter().find_map(|c| match c {
                    StyleChildNode::Properties(p) => Some(p),
                    _ => None,
                })
            }
            /// `Properties/BasedOn`, as written.
            pub fn based_on(&self) -> Option<String> {
                self.properties().and_then(|p| p.text("BasedOn"))
            }
            pub fn applied_font(&self) -> Option<String> {
                self.properties().and_then(|p| p.text("AppliedFont"))
            }
        }
    };
}
style_props!(ParagraphStyle);
style_props!(CharacterStyle);

xml_struct!(
    ObjectStyle = "ObjectStyle" {
        self_id: String = "Self",
        name: String = "Name",
    }
    children Node
);

xml_struct!(
    TocStyle = "TOCStyle" {
        self_id: String = "Self",
        name: String = "Name",
        title: String = "Title",
        title_style: String = "TitleStyle",
    }
    children Node
);

xml_struct_multi!(
    /// Style groups at any depth (`RootParagraphStyleGroup`,
    /// `ParagraphStyleGroup`, `RootCharacterStyleGroup`, …).
    StyleGroup = [
        "RootCharacterStyleGroup",
        "RootParagraphStyleGroup",
        "RootCellStyleGroup",
        "RootTableStyleGroup",
        "RootObjectStyleGroup",
        "CharacterStyleGroup",
        "ParagraphStyleGroup",
        "CellStyleGroup",
        "TableStyleGroup",
        "ObjectStyleGroup"
    ] {
        self_id: String = "Self",
        name: String = "Name",
    }
    children StyleChild
);

child_enum!(StyleChild {
    Group(StyleGroup),
    ParagraphStyle(ParagraphStyle),
    CharacterStyle(CharacterStyle),
    ObjectStyle(ObjectStyle),
});

child_enum!(StylesChild {
    Group(StyleGroup),
    TocStyle(TocStyle),
});

// ---------------------------------------------------------------------------
// Graphic.xml

xml_struct!(
    Color = "Color" {
        self_id: String = "Self",
        name: String = "Name",
        model: String = "Model",
        space: String = "Space",
        color_value: Vec<f64> = "ColorValue",
        color_editable: bool = "ColorEditable",
        color_removable: bool = "ColorRemovable",
        visible: bool = "Visible",
    }
    children Node
);

xml_struct!(
    Tint = "Tint" {
        self_id: String = "Self",
        name: String = "Name",
        base_color: String = "BaseColor",
        tint_value: f64 = "TintValue",
    }
    children Node
);

xml_struct!(
    Swatch = "Swatch" {
        self_id: String = "Self",
        name: String = "Name",
    }
    children Node
);

xml_struct!(
    Gradient = "Gradient" {
        self_id: String = "Self",
        name: String = "Name",
        gradient_type: String = "Type",
    }
    children Node
);

child_enum!(GraphicChild {
    Color(Color),
    Tint(Tint),
    Swatch(Swatch),
    Gradient(Gradient),
});

// ---------------------------------------------------------------------------
// Fonts.xml

xml_struct!(
    Font = "Font" {
        self_id: String = "Self",
        font_family: String = "FontFamily",
        name: String = "Name",
        postscript_name: String = "PostScriptName",
        status: String = "Status",
        font_style_name: String = "FontStyleName",
        font_type: String = "FontType",
        writing_script: i32 = "WritingScript",
    }
    children Node
);

child_enum!(FontFamilyChild { Font(Font) });

xml_struct!(
    FontFamily = "FontFamily" {
        self_id: String = "Self",
        name: String = "Name",
    }
    children FontFamilyChild
);

impl FontFamily {
    pub fn fonts(&self) -> impl Iterator<Item = &Font> {
        self.children.iter().filter_map(|c| match c {
            FontFamilyChild::Font(f) => Some(f),
            _ => None,
        })
    }
}

child_enum!(FontsChild { FontFamily(FontFamily) });

// ---------------------------------------------------------------------------
// Preferences.xml

xml_struct!(
    DocumentPreference = "DocumentPreference" {
        page_height: f64 = "PageHeight",
        page_width: f64 = "PageWidth",
        pages_per_document: u32 = "PagesPerDocument",
        facing_pages: bool = "FacingPages",
        document_bleed_top_offset: f64 = "DocumentBleedTopOffset",
        document_bleed_bottom_offset: f64 = "DocumentBleedBottomOffset",
        document_bleed_inside_or_left_offset: f64 = "DocumentBleedInsideOrLeftOffset",
        document_bleed_outside_or_right_offset: f64 = "DocumentBleedOutsideOrRightOffset",
        page_binding: String = "PageBinding",
        intent: String = "Intent",
    }
    children Node
);

child_enum!(PreferencesChild { DocumentPreference(DocumentPreference) });

// ---------------------------------------------------------------------------
// Package-level containers

/// Root wrapper and XML prolog of a package part file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartHeader {
    /// Path inside the package, e.g. `Stories/Story_u11b.xml`.
    pub path: String,
    pub decl: Option<String>,
    pub prolog: Vec<Node>,
    /// Root element name, e.g. `idPkg:Story`.
    pub root_name: String,
    /// Root attributes (namespace declaration, `DOMVersion`).
    pub root_attrs: Attrs,
}

/// A package part: header plus typed children of the root element.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part<C> {
    pub header: PartHeader,
    pub children: Vec<C>,
}

child_enum!(SpreadPartChild { Spread(Spread) });
child_enum!(MasterSpreadPartChild { MasterSpread(MasterSpread) });
child_enum!(StoryPartChild { Story(Story) });

pub type SpreadPart = Part<SpreadPartChild>;
pub type MasterSpreadPart = Part<MasterSpreadPartChild>;
pub type StoryPart = Part<StoryPartChild>;
pub type GraphicPart = Part<GraphicChild>;
pub type FontsPart = Part<FontsChild>;
pub type StylesPart = Part<StylesChild>;
pub type PreferencesPart = Part<PreferencesChild>;
/// Part kept as generic XML (BackingStory, Tags, Mapping, …).
pub type XmlPart = Part<Node>;

/// designmap.xml.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesignMap {
    pub decl: Option<String>,
    /// Usually the `<?aid …?>` processing instruction.
    pub prolog: Vec<Node>,
    pub document: DesignDocument,
}

impl DesignMap {
    /// `type` from the `<?aid …?>` PI (`document`, `template`, …).
    pub fn aid_type(&self) -> Option<String> {
        self.prolog.iter().find_map(|n| match n {
            Node::PI(t, c) if t == "aid" => {
                let i = c.find("type=\"")? + 6;
                let rest = &c[i..];
                Some(rest[..rest.find('"')?].to_string())
            }
            _ => None,
        })
    }
}

/// A complete IDML package.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IdmlDocument {
    pub mimetype: String,
    pub designmap: DesignMap,
    pub graphic: Option<GraphicPart>,
    pub fonts: Option<FontsPart>,
    pub styles: Option<StylesPart>,
    pub preferences: Option<PreferencesPart>,
    pub master_spreads: Vec<MasterSpreadPart>,
    pub spreads: Vec<SpreadPart>,
    pub stories: Vec<StoryPart>,
    pub backing_story: Option<XmlPart>,
    /// Other referenced XML parts (`XML/Tags.xml`, `XML/Mapping.xml`, …).
    pub xml_parts: Vec<XmlPart>,
    /// Files kept byte-for-byte (META-INF/*, unreferenced entries).
    pub other_files: Vec<(String, Vec<u8>)>,
}

impl IdmlDocument {
    pub fn spread_list(&self) -> impl Iterator<Item = &Spread> {
        self.spreads.iter().flat_map(|p| {
            p.children.iter().filter_map(|c| match c {
                SpreadPartChild::Spread(s) => Some(s),
                _ => None,
            })
        })
    }
    pub fn master_spread_list(&self) -> impl Iterator<Item = &MasterSpread> {
        self.master_spreads.iter().flat_map(|p| {
            p.children.iter().filter_map(|c| match c {
                MasterSpreadPartChild::MasterSpread(s) => Some(s),
                _ => None,
            })
        })
    }
    pub fn story_list(&self) -> impl Iterator<Item = &Story> {
        self.stories.iter().flat_map(|p| {
            p.children.iter().filter_map(|c| match c {
                StoryPartChild::Story(s) => Some(s),
                _ => None,
            })
        })
    }
    pub fn story(&self, id: &str) -> Option<&Story> {
        self.story_list().find(|s| s.self_id.as_deref() == Some(id))
    }
    /// Document pages (not master pages), in spread order.
    pub fn pages(&self) -> Vec<&Page> {
        self.spread_list().flat_map(|s| s.pages()).collect()
    }
    pub fn page_count(&self) -> usize {
        self.pages().len()
    }

    /// Text frames of a story in thread order (following
    /// `PreviousTextFrame`/`NextTextFrame`), across all spreads.
    pub fn story_frames(&self, story_id: &str) -> Vec<&TextFrame> {
        let mut frames: Vec<&TextFrame> = Vec::new();
        for s in self.spread_list() {
            for i in s.all_items() {
                if let PageItem::TextFrame(t) = i {
                    if t.parent_story.as_deref() == Some(story_id) {
                        frames.push(t);
                    }
                }
            }
        }
        let Some(start) = frames.iter().position(|f| f.previous().is_none()) else {
            return frames;
        };
        let mut ordered = vec![frames[start]];
        while ordered.len() < frames.len() {
            let Some(next) = ordered.last().and_then(|f| f.next()) else {
                break;
            };
            match frames.iter().find(|f| f.self_id.as_deref() == Some(next)) {
                Some(f) if !ordered.iter().any(|o| std::ptr::eq(*o, *f)) => ordered.push(f),
                _ => break,
            }
        }
        // Frames not reachable from the thread head keep document order.
        for f in frames {
            if !ordered.iter().any(|o| std::ptr::eq(*o, f)) {
                ordered.push(f);
            }
        }
        ordered
    }

    fn style_nodes(&self) -> Vec<&StyleChild> {
        fn walk<'a>(c: &'a [StyleChild], out: &mut Vec<&'a StyleChild>) {
            for x in c {
                out.push(x);
                if let StyleChild::Group(g) = x {
                    walk(&g.children, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(st) = &self.styles {
            for c in &st.children {
                if let StylesChild::Group(g) = c {
                    walk(&g.children, &mut out);
                }
            }
        }
        out
    }

    pub fn paragraph_styles(&self) -> Vec<&ParagraphStyle> {
        self.style_nodes()
            .into_iter()
            .filter_map(|c| match c {
                StyleChild::ParagraphStyle(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    pub fn character_styles(&self) -> Vec<&CharacterStyle> {
        self.style_nodes()
            .into_iter()
            .filter_map(|c| match c {
                StyleChild::CharacterStyle(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    pub fn toc_styles(&self) -> Vec<&TocStyle> {
        self.styles
            .iter()
            .flat_map(|s| s.children.iter())
            .filter_map(|c| match c {
                StylesChild::TocStyle(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    /// Effective attributes of a paragraph style following its `BasedOn`
    /// chain (cycles are cut).
    pub fn resolved_paragraph_style(&self, id: &str) -> Option<TextAttrs> {
        let styles = self.paragraph_styles();
        let find = |id: &str| {
            styles
                .iter()
                .find(|s| s.self_id.as_deref() == Some(id))
                .or_else(|| {
                    let alt = format!("ParagraphStyle/{id}");
                    styles.iter().find(|s| s.self_id.as_deref() == Some(&alt))
                })
                .copied()
        };
        let mut cur = find(id)?;
        let mut out = cur.text.clone();
        let mut seen = vec![cur.self_id.clone()];
        while let Some(parent) = cur.based_on().and_then(|b| find(&b)) {
            if seen.contains(&parent.self_id) {
                break;
            }
            seen.push(parent.self_id.clone());
            out.inherit_from(&parent.text);
            cur = parent;
        }
        Some(out)
    }

    /// Effective attributes of a character style following `BasedOn`.
    pub fn resolved_character_style(&self, id: &str) -> Option<TextAttrs> {
        let styles = self.character_styles();
        let find = |id: &str| {
            styles
                .iter()
                .find(|s| s.self_id.as_deref() == Some(id))
                .or_else(|| {
                    let alt = format!("CharacterStyle/{id}");
                    styles.iter().find(|s| s.self_id.as_deref() == Some(&alt))
                })
                .copied()
        };
        let mut cur = find(id)?;
        let mut out = cur.text.clone();
        let mut seen = vec![cur.self_id.clone()];
        while let Some(parent) = cur.based_on().and_then(|b| find(&b)) {
            if seen.contains(&parent.self_id) {
                break;
            }
            seen.push(parent.self_id.clone());
            out.inherit_from(&parent.text);
            cur = parent;
        }
        Some(out)
    }

    pub fn colors(&self) -> Vec<&Color> {
        self.graphic
            .iter()
            .flat_map(|g| g.children.iter())
            .filter_map(|c| match c {
                GraphicChild::Color(x) => Some(x),
                _ => None,
            })
            .collect()
    }

    pub fn tints(&self) -> Vec<&Tint> {
        self.graphic
            .iter()
            .flat_map(|g| g.children.iter())
            .filter_map(|c| match c {
                GraphicChild::Tint(x) => Some(x),
                _ => None,
            })
            .collect()
    }

    pub fn swatches(&self) -> Vec<&Swatch> {
        self.graphic
            .iter()
            .flat_map(|g| g.children.iter())
            .filter_map(|c| match c {
                GraphicChild::Swatch(x) => Some(x),
                _ => None,
            })
            .collect()
    }

    pub fn font_families(&self) -> Vec<&FontFamily> {
        self.fonts
            .iter()
            .flat_map(|g| g.children.iter())
            .filter_map(|c| match c {
                FontsChild::FontFamily(x) => Some(x),
                _ => None,
            })
            .collect()
    }

    pub fn document_preference(&self) -> Option<&DocumentPreference> {
        self.preferences
            .as_ref()?
            .children
            .iter()
            .find_map(|c| match c {
                PreferencesChild::DocumentPreference(d) => Some(d),
                _ => None,
            })
    }

    pub fn layers(&self) -> Vec<&Layer> {
        self.designmap.document.layers().collect()
    }
}
