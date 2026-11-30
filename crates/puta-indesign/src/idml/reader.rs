//! Package → [`Document`].

use std::path::Path as FsPath;

use crate::idml::model::*;
use crate::idml::package::{Package, Part};
use crate::xml::{self, Attrs, Element, Node, XmlDocument};
use crate::{Error, Result};

pub fn read_idml(path: impl AsRef<FsPath>) -> Result<Document> {
    let bytes = std::fs::read(path)?;
    read_idml_bytes(&bytes)
}

pub fn read_idml_bytes(bytes: &[u8]) -> Result<Document> {
    let pkg = Package::read_bytes(bytes)?;
    from_package(&pkg)
}

// ------------------------------------------------------------ value parsing

pub(crate) fn parse_f64s(s: &str) -> Option<Vec<f64>> {
    s.split_whitespace().map(|t| t.parse::<f64>().ok()).collect()
}

pub(crate) fn parse_matrix(s: &str) -> Option<Matrix> {
    let v = parse_f64s(s)?;
    v.try_into().ok()
}

pub(crate) fn parse_bounds(s: &str) -> Option<Bounds> {
    let v = parse_f64s(s)?;
    match v.as_slice() {
        [top, left, bottom, right] => Some(Bounds {
            top: *top,
            left: *left,
            bottom: *bottom,
            right: *right,
        }),
        _ => None,
    }
}

pub(crate) fn parse_point(s: &str) -> Option<(f64, f64)> {
    match parse_f64s(s)?.as_slice() {
        [x, y] => Some((*x, *y)),
        _ => None,
    }
}

fn s(a: &Attrs, k: &str) -> Option<String> {
    a.get(k).map(str::to_string)
}
fn f(a: &Attrs, k: &str) -> Option<f64> {
    a.get(k).and_then(|v| v.trim().parse().ok())
}
fn u(a: &Attrs, k: &str) -> Option<u32> {
    a.get(k).and_then(|v| v.trim().parse().ok())
}
fn b(a: &Attrs, k: &str) -> Option<bool> {
    a.get(k).and_then(|v| v.parse().ok())
}
fn id(a: &Attrs) -> String {
    a.get("Self").unwrap_or_default().to_string()
}

// ---------------------------------------------------------------- package

fn parse_part(pkg: &Package, path: &str) -> Result<XmlDocument> {
    let data = pkg
        .get(path)
        .ok_or_else(|| Error::InvalidIdml(format!("missing part {path}")))?;
    xml::parse_bytes(data, path)
}

fn meta(path: &str, doc: &XmlDocument) -> PartMeta {
    PartMeta {
        path: path.to_string(),
        decl: doc.decl.clone(),
        prolog: doc.prolog.clone(),
        wrapper: Element {
            name: doc.root.name.clone(),
            attrs: doc.root.attrs.clone(),
            children: Vec::new(),
        },
    }
}

/// The single element inside an `idPkg:*` wrapper with the given name.
fn inner<'a>(doc: &'a XmlDocument, name: &str, path: &str) -> Result<&'a Element> {
    if doc.root.name == name {
        return Ok(&doc.root);
    }
    doc.root
        .child(name)
        .ok_or_else(|| Error::InvalidIdml(format!("{path}: no <{name}> element")))
}

pub fn from_package(pkg: &Package) -> Result<Document> {
    let dm = parse_part(pkg, "designmap.xml")?;
    if dm.root.name != "Document" {
        return Err(Error::InvalidIdml(format!(
            "designmap root is <{}>, expected <Document>",
            dm.root.name
        )));
    }
    let mut doc = Document {
        designmap: DesignMap {
            decl: dm.decl.clone(),
            prolog: dm.prolog.clone(),
            attrs: dm.root.attrs.clone(),
            children: Vec::new(),
            next_id: 0,
        },
        ..Default::default()
    };
    let mut referenced: Vec<String> = vec!["designmap.xml".into()];
    for n in &dm.root.children {
        let child = match n {
            Node::Element(e) if e.name.starts_with("idPkg:") && e.attr("src").is_some() => {
                let kind = e.local_name().to_string();
                let src = e.attr("src").unwrap_or_default().to_string();
                load_part(pkg, &mut doc, &kind, &src)?;
                referenced.push(src.clone());
                DesignMapChild::PartRef { kind, src }
            }
            Node::Element(e) if e.name == "Layer" => DesignMapChild::Layer(layer(e)),
            other => DesignMapChild::Other(other.clone()),
        };
        doc.designmap.children.push(child);
    }
    doc.other_files = pkg
        .parts
        .iter()
        .filter(|p| !referenced.contains(&p.path))
        .cloned()
        .collect::<Vec<Part>>();
    Ok(doc)
}

fn load_part(pkg: &Package, doc: &mut Document, kind: &str, src: &str) -> Result<()> {
    let x = parse_part(pkg, src)?;
    let m = meta(src, &x);
    match kind {
        "Spread" => doc
            .spreads
            .push(spread(m, inner(&x, "Spread", src)?, false)?),
        "MasterSpread" => doc
            .master_spreads
            .push(spread(m, inner(&x, "MasterSpread", src)?, true)?),
        "Story" => doc.stories.push(story(m, inner(&x, "Story", src)?)),
        "Graphic" => {
            doc.graphic = Graphic {
                meta: m,
                children: x.root.children.iter().map(graphic_node).collect(),
            }
        }
        "Fonts" => {
            doc.fonts = Fonts {
                meta: m,
                children: x.root.children.iter().map(fonts_node).collect(),
            }
        }
        "Styles" => {
            doc.styles = Styles {
                meta: m,
                children: x.root.children.iter().map(style_node).collect(),
            }
        }
        "Preferences" => {
            doc.preferences = Preferences {
                meta: m,
                children: x.root.children.clone(),
            }
        }
        "BackingStory" => {
            doc.backing_story = Some(XmlPart {
                meta: m,
                children: x.root.children.clone(),
            })
        }
        "Tags" => {
            doc.tags = Some(XmlPart {
                meta: m,
                children: x.root.children.clone(),
            })
        }
        other => doc.extra_parts.push((
            other.to_string(),
            XmlPart {
                meta: m,
                children: x.root.children.clone(),
            },
        )),
    }
    Ok(())
}

fn layer(e: &Element) -> Layer {
    let a = &e.attrs;
    Layer {
        self_id: id(a),
        name: s(a, "Name").unwrap_or_default(),
        visible: b(a, "Visible"),
        locked: b(a, "Locked"),
        printable: b(a, "Printable"),
        attrs: a.clone(),
        children: e.children.clone(),
    }
}

// ----------------------------------------------------------------- spreads

fn spread(meta: PartMeta, e: &Element, is_master: bool) -> Result<Spread> {
    let a = &e.attrs;
    Ok(Spread {
        meta,
        is_master,
        self_id: id(a),
        name: s(a, "Name"),
        item_transform: a.get("ItemTransform").and_then(parse_matrix),
        attrs: a.clone(),
        children: e
            .children
            .iter()
            .map(|n| match n {
                Node::Element(c) if c.name == "Page" => SpreadChild::Page(page(c)),
                Node::Element(c) if c.name == "Guide" => SpreadChild::Guide(guide(c)),
                Node::Element(c) => match page_item(c) {
                    Some(i) => SpreadChild::Item(i),
                    None => SpreadChild::Other(n.clone()),
                },
                other => SpreadChild::Other(other.clone()),
            })
            .collect(),
    })
}

pub(crate) fn margins(e: &Element) -> Option<Margins> {
    let a = &e.child("MarginPreference")?.attrs;
    Some(Margins {
        top: f(a, "Top")?,
        bottom: f(a, "Bottom")?,
        left: f(a, "Left")?,
        right: f(a, "Right")?,
        column_count: u(a, "ColumnCount").unwrap_or(1),
        column_gutter: f(a, "ColumnGutter").unwrap_or(0.0),
    })
}

fn page(e: &Element) -> Page {
    let a = &e.attrs;
    Page {
        self_id: id(a),
        name: s(a, "Name").unwrap_or_default(),
        applied_master: s(a, "AppliedMaster"),
        geometric_bounds: a.get("GeometricBounds").and_then(parse_bounds),
        item_transform: a.get("ItemTransform").and_then(parse_matrix),
        margins: margins(e),
        attrs: a.clone(),
        children: e
            .children
            .iter()
            .map(|n| match n {
                Node::Element(g) if g.name == "Guide" => PageChild::Guide(guide(g)),
                other => PageChild::Other(other.clone()),
            })
            .collect(),
    }
}

fn guide(e: &Element) -> Guide {
    let a = &e.attrs;
    Guide {
        self_id: id(a),
        orientation: s(a, "Orientation").unwrap_or_default(),
        location: f(a, "Location").unwrap_or(0.0),
        page_index: u(a, "PageIndex"),
        item_layer: s(a, "ItemLayer"),
        attrs: a.clone(),
        children: e.children.clone(),
    }
}

pub(crate) fn paths_of(children: &[Node]) -> Vec<Path> {
    let Some(geom) = children
        .iter()
        .filter_map(Node::as_element)
        .find(|e| e.name == "Properties")
        .and_then(|p| p.child("PathGeometry"))
    else {
        return Vec::new();
    };
    geom.elements()
        .filter(|g| g.name == "GeometryPathType")
        .map(|g| Path {
            open: g.attr("PathOpen") == Some("true"),
            points: g
                .child("PathPointArray")
                .map(|arr| {
                    arr.elements()
                        .filter(|p| p.name == "PathPointType")
                        .filter_map(|p| {
                            let anchor = parse_point(p.attr("Anchor")?)?;
                            Some(PathPoint {
                                anchor,
                                left: p.attr("LeftDirection").and_then(parse_point).unwrap_or(anchor),
                                right: p
                                    .attr("RightDirection")
                                    .and_then(parse_point)
                                    .unwrap_or(anchor),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect()
}

fn common(e: &Element) -> ItemCommon {
    let a = &e.attrs;
    ItemCommon {
        self_id: id(a),
        item_transform: a.get("ItemTransform").and_then(parse_matrix),
        item_layer: s(a, "ItemLayer"),
        applied_object_style: s(a, "AppliedObjectStyle"),
        fill_color: s(a, "FillColor"),
        stroke_color: s(a, "StrokeColor"),
        stroke_weight: f(a, "StrokeWeight"),
        paths: paths_of(&e.children),
    }
}

pub(crate) fn columns(children: &[Node]) -> ColumnSettings {
    let Some(p) = children
        .iter()
        .filter_map(Node::as_element)
        .find(|e| e.name == "TextFramePreference")
    else {
        return ColumnSettings::default();
    };
    let a = &p.attrs;
    ColumnSettings {
        column_count: u(a, "TextColumnCount"),
        column_gutter: f(a, "TextColumnGutter"),
        fixed_width: f(a, "TextColumnFixedWidth"),
        use_fixed_width: b(a, "UseFixedColumnWidth"),
        inset_spacing: a.get("InsetSpacing").and_then(parse_f64s),
    }
}

pub(crate) fn page_item(e: &Element) -> Option<PageItem> {
    if e.name == "TextFrame" {
        let a = &e.attrs;
        return Some(PageItem::TextFrame(TextFrame {
            common: common(e),
            parent_story: s(a, "ParentStory"),
            previous_text_frame: s(a, "PreviousTextFrame"),
            next_text_frame: s(a, "NextTextFrame"),
            columns: columns(&e.children),
            attrs: a.clone(),
            children: e.children.clone(),
        }));
    }
    if let Some(kind) = ShapeKind::from_name(&e.name) {
        return Some(PageItem::Shape(Shape {
            kind,
            common: common(e),
            attrs: e.attrs.clone(),
            children: e.children.iter().map(frame_child).collect(),
        }));
    }
    if e.name == "Group" {
        return Some(PageItem::Group(Group {
            common: common(e),
            attrs: e.attrs.clone(),
            children: e.children.iter().map(frame_child).collect(),
        }));
    }
    None
}

fn frame_child(n: &Node) -> FrameChild {
    match n {
        Node::Element(e) if GRAPHIC_KINDS.contains(&e.name.as_str()) => {
            FrameChild::Graphic(placed_graphic(e))
        }
        Node::Element(e) => match page_item(e) {
            Some(i) => FrameChild::Item(i),
            None => FrameChild::Other(n.clone()),
        },
        other => FrameChild::Other(other.clone()),
    }
}

fn placed_graphic(e: &Element) -> PlacedGraphic {
    let a = &e.attrs;
    let link = e.child("Link").map(|l| Link {
        self_id: id(&l.attrs),
        uri: s(&l.attrs, "LinkResourceURI"),
        stored_state: s(&l.attrs, "StoredState"),
        attrs: l.attrs.clone(),
        children: l.children.clone(),
    });
    PlacedGraphic {
        kind: e.name.clone(),
        self_id: id(a),
        item_transform: a.get("ItemTransform").and_then(parse_matrix),
        link,
        attrs: a.clone(),
        // Link is re-inserted by the writer at the position it had.
        children: e.children.clone(),
    }
}

// ----------------------------------------------------------------- stories

fn story(meta: PartMeta, e: &Element) -> Story {
    Story {
        meta,
        self_id: id(&e.attrs),
        attrs: e.attrs.clone(),
        children: story_nodes(&e.children),
    }
}

pub(crate) fn text_attrs(a: &Attrs) -> TextAttrs {
    TextAttrs {
        composer: a.get("Composer").map(Composer::parse),
        character_direction: s(a, "CharacterDirection"),
        paragraph_direction: s(a, "ParagraphDirection"),
        digits_type: s(a, "DigitsType"),
        kashidas: s(a, "Kashidas"),
        diacritic_position: s(a, "DiacriticPosition"),
        applied_language: s(a, "AppliedLanguage"),
        point_size: f(a, "PointSize"),
        font_style: s(a, "FontStyle"),
        justification: s(a, "Justification"),
        fill_color: s(a, "FillColor"),
    }
}

fn ace_code(target: &str, content: &str) -> Option<u32> {
    if target == "ACE" {
        content.trim().parse().ok()
    } else {
        None
    }
}

pub(crate) fn story_nodes(nodes: &[Node]) -> Vec<StoryNode> {
    let mut out = Vec::with_capacity(nodes.len());
    for n in nodes {
        let sn = match n {
            Node::Text(t) if t.chars().all(char::is_whitespace) => continue,
            Node::PI { target, content } => match ace_code(target, content) {
                Some(c) => StoryNode::Special(c),
                None => StoryNode::Other(n.clone()),
            },
            Node::Element(e) => story_element(e).unwrap_or_else(|| StoryNode::Other(n.clone())),
            other => StoryNode::Other(other.clone()),
        };
        out.push(sn);
    }
    out
}

fn style_range(e: &Element, style_attr: &str) -> StyleRange {
    StyleRange {
        applied_style: s(&e.attrs, style_attr),
        text: text_attrs(&e.attrs),
        attrs: e.attrs.clone(),
        children: story_nodes(&e.children),
    }
}

fn story_element(e: &Element) -> Option<StoryNode> {
    Some(match e.name.as_str() {
        "ParagraphStyleRange" => StoryNode::Paragraph(style_range(e, "AppliedParagraphStyle")),
        "CharacterStyleRange" => StoryNode::Character(style_range(e, "AppliedCharacterStyle")),
        "Content" if e.attrs.is_empty() && e.children.iter().all(|c| !matches!(c, Node::Element(_))) => {
            StoryNode::Content(
                e.children
                    .iter()
                    .map(|c| match c {
                        Node::Text(t) | Node::CData(t) => ContentPart::Text(t.clone()),
                        Node::PI { target, content } => match ace_code(target, content) {
                            Some(code) => ContentPart::Special(code),
                            None => ContentPart::Raw(c.clone()),
                        },
                        other => ContentPart::Raw(other.clone()),
                    })
                    .collect(),
            )
        }
        "Br" if e.attrs.is_empty() && e.children.is_empty() => StoryNode::Br,
        "Table" => StoryNode::Table(table(e)),
        "Footnote" => StoryNode::Footnote(container(e)),
        "XMLElement" | "HyperlinkTextSource" | "Change" | "Note" | "XMLComment" => {
            StoryNode::Container(container(e))
        }
        _ => StoryNode::Item(page_item(e)?),
    })
}

fn container(e: &Element) -> Container {
    Container {
        name: e.name.clone(),
        attrs: e.attrs.clone(),
        children: story_nodes(&e.children),
    }
}

fn table(e: &Element) -> Table {
    let a = &e.attrs;
    Table {
        self_id: id(a),
        header_row_count: u(a, "HeaderRowCount"),
        footer_row_count: u(a, "FooterRowCount"),
        body_row_count: u(a, "BodyRowCount"),
        column_count: u(a, "ColumnCount"),
        attrs: a.clone(),
        children: e
            .children
            .iter()
            .map(|n| match n {
                Node::Element(c) if c.name == "Row" => TableChild::Row(c.clone()),
                Node::Element(c) if c.name == "Column" => TableChild::Column(c.clone()),
                Node::Element(c) if c.name == "Cell" => TableChild::Cell(Cell {
                    name: s(&c.attrs, "Name").unwrap_or_default(),
                    row_span: u(&c.attrs, "RowSpan"),
                    column_span: u(&c.attrs, "ColumnSpan"),
                    attrs: c.attrs.clone(),
                    children: story_nodes(&c.children),
                }),
                other => TableChild::Other(other.clone()),
            })
            .collect(),
    }
}

// ------------------------------------------------------------------ styles

pub(crate) fn based_on(children: &[Node]) -> Option<String> {
    children
        .iter()
        .filter_map(Node::as_element)
        .find(|e| e.name == "Properties")
        .and_then(|p| p.child("BasedOn"))
        .map(|b| b.text())
}

fn style_node(n: &Node) -> StyleNode {
    match n {
        Node::Element(e) if e.name.ends_with("StyleGroup") => StyleNode::Group(StyleGroup {
            element: e.name.clone(),
            attrs: e.attrs.clone(),
            children: e.children.iter().map(style_node).collect(),
        }),
        Node::Element(e) => match StyleKind::from_name(&e.name) {
            Some(kind) => StyleNode::Style(Style {
                kind,
                self_id: id(&e.attrs),
                name: s(&e.attrs, "Name").unwrap_or_default(),
                based_on: based_on(&e.children),
                next_style: s(&e.attrs, "NextStyle"),
                text: text_attrs(&e.attrs),
                attrs: e.attrs.clone(),
                children: e.children.clone(),
            }),
            None => StyleNode::Other(n.clone()),
        },
        other => StyleNode::Other(other.clone()),
    }
}

// ----------------------------------------------------------- graphic/fonts

fn graphic_node(n: &Node) -> GraphicNode {
    match n {
        Node::Element(e) if e.name == "Color" => {
            let a = &e.attrs;
            GraphicNode::Color(Color {
                self_id: id(a),
                name: s(a, "Name").unwrap_or_default(),
                model: s(a, "Model"),
                space: s(a, "Space"),
                value: a.get("ColorValue").and_then(parse_f64s).unwrap_or_default(),
                attrs: a.clone(),
                children: e.children.clone(),
            })
        }
        Node::Element(e) if e.name == "Tint" => {
            let a = &e.attrs;
            GraphicNode::Tint(Tint {
                self_id: id(a),
                name: s(a, "Name"),
                base_color: s(a, "BaseColor"),
                tint_value: f(a, "TintValue"),
                attrs: a.clone(),
                children: e.children.clone(),
            })
        }
        other => GraphicNode::Other(other.clone()),
    }
}

fn fonts_node(n: &Node) -> FontsNode {
    match n {
        Node::Element(e) if e.name == "FontFamily" => FontsNode::Family(FontFamily {
            self_id: id(&e.attrs),
            name: s(&e.attrs, "Name").unwrap_or_default(),
            attrs: e.attrs.clone(),
            children: e
                .children
                .iter()
                .map(|c| match c {
                    Node::Element(fe) if fe.name == "Font" => {
                        let a = &fe.attrs;
                        FontNode::Font(Font {
                            self_id: id(a),
                            font_family: s(a, "FontFamily"),
                            name: s(a, "Name"),
                            postscript_name: s(a, "PostScriptName"),
                            font_style_name: s(a, "FontStyleName"),
                            font_type: s(a, "FontType"),
                            status: s(a, "Status"),
                            attrs: a.clone(),
                            children: fe.children.clone(),
                        })
                    }
                    other => FontNode::Other(other.clone()),
                })
                .collect(),
        }),
        other => FontsNode::Other(other.clone()),
    }
}
