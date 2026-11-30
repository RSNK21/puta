//! [`Document`] → package.

use std::path::Path as FsPath;

use crate::idml::model::*;
use crate::idml::package::{Package, Part};
use crate::idml::reader::{
    based_on, columns, margins, parse_bounds, parse_f64s, parse_matrix, paths_of, text_attrs,
};
use crate::xml::{self, Attrs, Element, Node, XmlDocument};
use crate::Result;

/// Export options.
#[derive(Debug, Clone)]
pub struct WriteOptions {
    /// Give paragraphs with Indic text and no composer (explicit or inherited
    /// World-Ready one) the World-Ready Paragraph Composer. Default on.
    pub default_indic_world_ready: bool,
}

impl Default for WriteOptions {
    fn default() -> Self {
        WriteOptions {
            default_indic_world_ready: true,
        }
    }
}

pub fn write_idml(doc: &Document, path: impl AsRef<FsPath>) -> Result<()> {
    write_idml_with(doc, path, &WriteOptions::default())
}

pub fn write_idml_with(doc: &Document, path: impl AsRef<FsPath>, opts: &WriteOptions) -> Result<()> {
    let bytes = write_idml_bytes_with(doc, opts)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

pub fn write_idml_bytes(doc: &Document) -> Result<Vec<u8>> {
    write_idml_bytes_with(doc, &WriteOptions::default())
}

pub fn write_idml_bytes_with(doc: &Document, opts: &WriteOptions) -> Result<Vec<u8>> {
    to_package(doc, opts).to_bytes()
}

// ------------------------------------------------------------ attr syncing

pub(crate) fn fmt_f64(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    format!("{v}")
}

fn fmt_f64s(v: &[f64]) -> String {
    v.iter().map(|x| fmt_f64(*x)).collect::<Vec<_>>().join(" ")
}

fn sync_str(a: &mut Attrs, k: &str, v: &Option<String>) {
    match v {
        Some(v) => {
            if a.get(k) != Some(v.as_str()) {
                a.set(k, v.clone())
            }
        }
        None => {
            a.remove(k);
        }
    }
}

/// Keep the original spelling when it still parses to the same value.
fn sync_parsed<T: PartialEq>(
    a: &mut Attrs,
    k: &str,
    v: Option<T>,
    parse: impl Fn(&str) -> Option<T>,
    fmt: impl Fn(&T) -> String,
) {
    match v {
        Some(v) => {
            if a.get(k).and_then(&parse).as_ref() != Some(&v) {
                a.set(k, fmt(&v));
            }
        }
        None => {
            a.remove(k);
        }
    }
}

fn sync_f64(a: &mut Attrs, k: &str, v: Option<f64>) {
    sync_parsed(a, k, v, |s| s.trim().parse().ok(), |v| fmt_f64(*v));
}
fn sync_u32(a: &mut Attrs, k: &str, v: Option<u32>) {
    sync_parsed(a, k, v, |s| s.trim().parse().ok(), |v| v.to_string());
}
fn sync_bool(a: &mut Attrs, k: &str, v: Option<bool>) {
    sync_parsed(a, k, v, |s| s.parse().ok(), |v| v.to_string());
}
fn sync_matrix(a: &mut Attrs, k: &str, v: Option<Matrix>) {
    sync_parsed(a, k, v, parse_matrix, |m| fmt_f64s(m));
}
fn sync_bounds(a: &mut Attrs, k: &str, v: Option<Bounds>) {
    sync_parsed(a, k, v, parse_bounds, |b| {
        fmt_f64s(&[b.top, b.left, b.bottom, b.right])
    });
}
fn sync_f64s(a: &mut Attrs, k: &str, v: Option<Vec<f64>>) {
    sync_parsed(a, k, v, parse_f64s, |v| fmt_f64s(v));
}

fn sync_text_attrs(a: &mut Attrs, t: &TextAttrs) {
    let current = text_attrs(a);
    if current.composer != t.composer {
        match &t.composer {
            Some(c) => a.set("Composer", c.to_attr()),
            None => {
                a.remove("Composer");
            }
        }
    }
    sync_str(a, "CharacterDirection", &t.character_direction);
    sync_str(a, "ParagraphDirection", &t.paragraph_direction);
    sync_str(a, "DigitsType", &t.digits_type);
    sync_str(a, "Kashidas", &t.kashidas);
    sync_str(a, "DiacriticPosition", &t.diacritic_position);
    sync_str(a, "AppliedLanguage", &t.applied_language);
    sync_f64(a, "PointSize", t.point_size);
    sync_str(a, "FontStyle", &t.font_style);
    sync_str(a, "Justification", &t.justification);
    sync_str(a, "FillColor", &t.fill_color);
}

fn el(name: &str, attrs: Attrs, children: Vec<Node>) -> Element {
    Element {
        name: name.to_string(),
        attrs,
        children,
    }
}

fn set_self(a: &mut Attrs, id: &str) {
    if a.get("Self") != Some(id) {
        a.set("Self", id);
    }
}

// ----------------------------------------------------------------- package

fn part(meta: &PartMeta, children: Vec<Node>) -> Part {
    let mut root = meta.wrapper.clone();
    root.children = children;
    let doc = XmlDocument {
        decl: meta.decl.clone(),
        prolog: meta.prolog.clone(),
        root,
    };
    Part {
        path: meta.path.clone(),
        data: xml::write(&doc).into_bytes(),
    }
}

pub fn to_package(doc: &Document, opts: &WriteOptions) -> Package {
    let mut doc_owned;
    let doc = if opts.default_indic_world_ready {
        doc_owned = doc.clone();
        apply_indic_composer(&mut doc_owned);
        &doc_owned
    } else {
        doc
    };

    // Parts by kind, keyed by path.
    let mut parts: Vec<(String, Part)> = Vec::new();
    parts.push(("Graphic".into(), graphic_part(&doc.graphic)));
    parts.push(("Fonts".into(), fonts_part(&doc.fonts)));
    parts.push(("Styles".into(), styles_part(&doc.styles)));
    parts.push((
        "Preferences".into(),
        part(&doc.preferences.meta, doc.preferences.children.clone()),
    ));
    if let Some(t) = &doc.tags {
        parts.push(("Tags".into(), part(&t.meta, t.children.clone())));
    }
    for s in &doc.master_spreads {
        parts.push(("MasterSpread".into(), spread_part(s)));
    }
    for s in &doc.spreads {
        parts.push(("Spread".into(), spread_part(s)));
    }
    if let Some(b) = &doc.backing_story {
        parts.push(("BackingStory".into(), part(&b.meta, b.children.clone())));
    }
    for s in &doc.stories {
        parts.push(("Story".into(), story_part(s)));
    }
    for (kind, p) in &doc.extra_parts {
        parts.push((kind.clone(), part(&p.meta, p.children.clone())));
    }

    // designmap: keep reference positions, drop stale ones, append new ones.
    let mut children: Vec<Node> = Vec::new();
    let mut emitted: Vec<String> = Vec::new();
    for c in &doc.designmap.children {
        match c {
            DesignMapChild::PartRef { kind, src } => {
                if parts.iter().any(|(_, p)| &p.path == src) && !emitted.contains(src) {
                    children.push(Node::Element(part_ref(kind, src)));
                    emitted.push(src.clone());
                }
            }
            DesignMapChild::Layer(l) => children.push(Node::Element(layer_el(l))),
            DesignMapChild::Other(n) => children.push(n.clone()),
        }
    }
    for (kind, p) in &parts {
        if !emitted.contains(&p.path) {
            children.push(Node::Element(part_ref(kind, &p.path)));
            emitted.push(p.path.clone());
        }
    }
    let mut attrs = doc.designmap.attrs.clone();
    if attrs.get("xmlns:idPkg").is_none() {
        attrs.set(
            "xmlns:idPkg",
            "http://ns.adobe.com/AdobeInDesign/idml/1.0/packaging",
        );
    }
    let ids: Vec<&str> = doc.stories.iter().map(|s| s.self_id.as_str()).collect();
    let mut current: Vec<&str> = attrs
        .get("StoryList")
        .map(|v| v.split_whitespace().collect())
        .unwrap_or_default();
    current.retain(|id| !id.is_empty());
    // StoryList also lists the backing story id, so only add missing stories.
    let missing: Vec<&str> = ids.iter().copied().filter(|i| !current.contains(i)).collect();
    if !missing.is_empty() {
        let mut all = current.clone();
        all.extend(missing);
        attrs.set("StoryList", all.join(" "));
    }
    let dm = XmlDocument {
        decl: doc.designmap.decl.clone(),
        prolog: doc.designmap.prolog.clone(),
        root: el("Document", attrs, children),
    };

    let mut out = Package::default();
    out.parts.push(Part {
        path: "designmap.xml".into(),
        data: xml::write(&dm).into_bytes(),
    });
    out.parts.extend(parts.into_iter().map(|(_, p)| p));
    let has_container = doc
        .other_files
        .iter()
        .any(|p| p.path == crate::idml::package::CONTAINER_XML);
    if !has_container {
        out.parts.push(Part {
            path: crate::idml::package::CONTAINER_XML.into(),
            data: crate::idml::package::default_container_xml().into_bytes(),
        });
    }
    out.parts.extend(doc.other_files.iter().cloned());
    out
}

fn part_ref(kind: &str, src: &str) -> Element {
    Element::new(format!("idPkg:{kind}")).with_attr("src", src)
}

fn layer_el(l: &Layer) -> Element {
    let mut a = l.attrs.clone();
    set_self(&mut a, &l.self_id);
    sync_str(&mut a, "Name", &Some(l.name.clone()));
    sync_bool(&mut a, "Visible", l.visible);
    sync_bool(&mut a, "Locked", l.locked);
    sync_bool(&mut a, "Printable", l.printable);
    el("Layer", a, l.children.clone())
}

/// Set the World-Ready Paragraph Composer on paragraphs that contain Indic
/// text and would otherwise be composed with a non-World-Ready composer.
pub fn apply_indic_composer(doc: &mut Document) {
    let styles = doc.styles.clone();
    fn walk(nodes: &mut [StoryNode], styles: &Styles) {
        for n in nodes {
            match n {
                StoryNode::Paragraph(p) => {
                    if p.text.composer.is_none() && contains_indic(&p.text()) {
                        let inherited = p
                            .applied_style
                            .as_deref()
                            .and_then(|s| styles.effective_composer(s));
                        if !inherited.is_some_and(|c| c.is_world_ready()) {
                            p.text.composer = Some(Composer::WORLD_READY_PARAGRAPH);
                        }
                    }
                }
                StoryNode::Container(c) | StoryNode::Footnote(c) => walk(&mut c.children, styles),
                StoryNode::Table(t) => {
                    for tc in &mut t.children {
                        if let TableChild::Cell(c) = tc {
                            walk(&mut c.children, styles)
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for s in &mut doc.stories {
        walk(&mut s.children, &styles);
    }
}

// ----------------------------------------------------------------- spreads

fn spread_part(s: &Spread) -> Part {
    part(&s.meta, vec![Node::Element(spread_el(s))])
}

pub(crate) fn spread_el(s: &Spread) -> Element {
    let mut a = s.attrs.clone();
    set_self(&mut a, &s.self_id);
    if s.is_master {
        sync_str(&mut a, "Name", &s.name);
    }
    sync_matrix(&mut a, "ItemTransform", s.item_transform);
    let children = s
        .children
        .iter()
        .map(|c| match c {
            SpreadChild::Page(p) => Node::Element(page_el(p)),
            SpreadChild::Guide(g) => Node::Element(guide_el(g)),
            SpreadChild::Item(i) => Node::Element(item_el(i)),
            SpreadChild::Other(n) => n.clone(),
        })
        .collect();
    el(if s.is_master { "MasterSpread" } else { "Spread" }, a, children)
}

fn page_el(p: &Page) -> Element {
    let mut a = p.attrs.clone();
    set_self(&mut a, &p.self_id);
    sync_str(&mut a, "Name", &Some(p.name.clone()));
    sync_str(&mut a, "AppliedMaster", &p.applied_master);
    sync_bounds(&mut a, "GeometricBounds", p.geometric_bounds);
    sync_matrix(&mut a, "ItemTransform", p.item_transform);
    let children = p
        .children
        .iter()
        .map(|c| match c {
            PageChild::Guide(g) => Node::Element(guide_el(g)),
            PageChild::Other(n) => n.clone(),
        })
        .collect();
    let mut e = el("Page", a, children);
    if margins(&e) != p.margins {
        match p.margins {
            Some(m) => {
                let mp = e.child_or_insert("MarginPreference");
                sync_f64(&mut mp.attrs, "Top", Some(m.top));
                sync_f64(&mut mp.attrs, "Bottom", Some(m.bottom));
                sync_f64(&mut mp.attrs, "Left", Some(m.left));
                sync_f64(&mut mp.attrs, "Right", Some(m.right));
                sync_u32(&mut mp.attrs, "ColumnCount", Some(m.column_count));
                sync_f64(&mut mp.attrs, "ColumnGutter", Some(m.column_gutter));
            }
            None => e.remove_child("MarginPreference"),
        }
    }
    e
}

fn guide_el(g: &Guide) -> Element {
    let mut a = g.attrs.clone();
    set_self(&mut a, &g.self_id);
    sync_str(&mut a, "Orientation", &Some(g.orientation.clone()));
    sync_f64(&mut a, "Location", Some(g.location));
    sync_u32(&mut a, "PageIndex", g.page_index);
    sync_str(&mut a, "ItemLayer", &g.item_layer);
    el("Guide", a, g.children.clone())
}

fn sync_common(a: &mut Attrs, children: &mut Vec<Node>, c: &ItemCommon) {
    set_self(a, &c.self_id);
    sync_matrix(a, "ItemTransform", c.item_transform);
    sync_str(a, "ItemLayer", &c.item_layer);
    sync_str(a, "AppliedObjectStyle", &c.applied_object_style);
    sync_str(a, "FillColor", &c.fill_color);
    sync_str(a, "StrokeColor", &c.stroke_color);
    sync_f64(a, "StrokeWeight", c.stroke_weight);
    if paths_of(children) != c.paths {
        let idx = children
            .iter()
            .position(|n| matches!(n, Node::Element(e) if e.name == "Properties"));
        let idx = match idx {
            Some(i) => i,
            None => {
                children.insert(0, Node::Element(Element::new("Properties")));
                0
            }
        };
        if let Node::Element(props) = &mut children[idx] {
            props.remove_child("PathGeometry");
            if !c.paths.is_empty() {
                props.children.insert(0, Node::Element(path_geometry(&c.paths)));
            }
        }
    }
}

fn path_geometry(paths: &[Path]) -> Element {
    let mut g = Element::new("PathGeometry");
    for p in paths {
        let mut arr = Element::new("PathPointArray");
        for pt in &p.points {
            arr = arr.with_child(
                Element::new("PathPointType")
                    .with_attr("Anchor", fmt_f64s(&[pt.anchor.0, pt.anchor.1]))
                    .with_attr("LeftDirection", fmt_f64s(&[pt.left.0, pt.left.1]))
                    .with_attr("RightDirection", fmt_f64s(&[pt.right.0, pt.right.1])),
            );
        }
        g = g.with_child(
            Element::new("GeometryPathType")
                .with_attr("PathOpen", p.open.to_string())
                .with_child(arr),
        );
    }
    g
}

pub(crate) fn item_el(i: &PageItem) -> Element {
    match i {
        PageItem::TextFrame(t) => {
            let mut a = t.attrs.clone();
            let mut children = t.children.clone();
            sync_common(&mut a, &mut children, &t.common);
            sync_str(&mut a, "ParentStory", &t.parent_story);
            sync_str(&mut a, "PreviousTextFrame", &t.previous_text_frame);
            sync_str(&mut a, "NextTextFrame", &t.next_text_frame);
            if columns(&children) != t.columns {
                let mut e = el("TextFrame", Attrs::new(), children);
                let p = e.child_or_insert("TextFramePreference");
                let c = &t.columns;
                sync_u32(&mut p.attrs, "TextColumnCount", c.column_count);
                sync_f64(&mut p.attrs, "TextColumnGutter", c.column_gutter);
                sync_f64(&mut p.attrs, "TextColumnFixedWidth", c.fixed_width);
                sync_bool(&mut p.attrs, "UseFixedColumnWidth", c.use_fixed_width);
                sync_f64s(&mut p.attrs, "InsetSpacing", c.inset_spacing.clone());
                children = e.children;
            }
            el("TextFrame", a, children)
        }
        PageItem::Shape(s) => {
            let mut a = s.attrs.clone();
            let mut children = frame_children(&s.children);
            sync_common(&mut a, &mut children, &s.common);
            el(s.kind.element_name(), a, children)
        }
        PageItem::Group(g) => {
            let mut a = g.attrs.clone();
            let mut children = frame_children(&g.children);
            sync_common(&mut a, &mut children, &g.common);
            el("Group", a, children)
        }
        PageItem::Other(e) => e.clone(),
    }
}

fn frame_children(c: &[FrameChild]) -> Vec<Node> {
    c.iter()
        .map(|c| match c {
            FrameChild::Graphic(g) => Node::Element(graphic_el(g)),
            FrameChild::Item(i) => Node::Element(item_el(i)),
            FrameChild::Other(n) => n.clone(),
        })
        .collect()
}

fn graphic_el(g: &PlacedGraphic) -> Element {
    let mut a = g.attrs.clone();
    set_self(&mut a, &g.self_id);
    sync_matrix(&mut a, "ItemTransform", g.item_transform);
    let mut children = g.children.clone();
    let pos = children
        .iter()
        .position(|n| matches!(n, Node::Element(e) if e.name == "Link"));
    match (&g.link, pos) {
        (Some(l), Some(i)) => children[i] = Node::Element(link_el(l)),
        (Some(l), None) => children.push(Node::Element(link_el(l))),
        (None, Some(i)) => {
            children.remove(i);
        }
        (None, None) => {}
    }
    el(&g.kind, a, children)
}

fn link_el(l: &Link) -> Element {
    let mut a = l.attrs.clone();
    set_self(&mut a, &l.self_id);
    sync_str(&mut a, "LinkResourceURI", &l.uri);
    sync_str(&mut a, "StoredState", &l.stored_state);
    el("Link", a, l.children.clone())
}

// ----------------------------------------------------------------- stories

fn story_part(s: &Story) -> Part {
    let mut a = s.attrs.clone();
    set_self(&mut a, &s.self_id);
    part(&s.meta, vec![Node::Element(el("Story", a, story_nodes_out(&s.children)))])
}

pub(crate) fn story_nodes_out(nodes: &[StoryNode]) -> Vec<Node> {
    nodes.iter().map(story_node_out).collect()
}

fn range_el(name: &str, style_attr: &str, r: &StyleRange) -> Element {
    let mut a = r.attrs.clone();
    sync_str(&mut a, style_attr, &r.applied_style);
    sync_text_attrs(&mut a, &r.text);
    el(name, a, story_nodes_out(&r.children))
}

fn container_el(c: &Container) -> Element {
    el(&c.name, c.attrs.clone(), story_nodes_out(&c.children))
}

fn story_node_out(n: &StoryNode) -> Node {
    match n {
        StoryNode::Paragraph(r) => Node::Element(range_el(
            "ParagraphStyleRange",
            "AppliedParagraphStyle",
            r,
        )),
        StoryNode::Character(r) => Node::Element(range_el(
            "CharacterStyleRange",
            "AppliedCharacterStyle",
            r,
        )),
        StoryNode::Content(parts) => {
            let mut children: Vec<Node> = Vec::new();
            for p in parts {
                match p {
                    ContentPart::Text(t) => match children.last_mut() {
                        Some(Node::Text(prev)) => prev.push_str(t),
                        _ => children.push(Node::Text(t.clone())),
                    },
                    ContentPart::Special(c) => children.push(Node::PI {
                        target: "ACE".into(),
                        content: c.to_string(),
                    }),
                    ContentPart::Raw(n) => children.push(n.clone()),
                }
            }
            Node::Element(el("Content", Attrs::new(), children))
        }
        StoryNode::Br => Node::Element(Element::new("Br")),
        StoryNode::Special(c) => Node::PI {
            target: "ACE".into(),
            content: c.to_string(),
        },
        StoryNode::Table(t) => Node::Element(table_el(t)),
        StoryNode::Footnote(c) | StoryNode::Container(c) => Node::Element(container_el(c)),
        StoryNode::Item(i) => Node::Element(item_el(i)),
        StoryNode::Other(n) => n.clone(),
    }
}

fn table_el(t: &Table) -> Element {
    let mut a = t.attrs.clone();
    set_self(&mut a, &t.self_id);
    sync_u32(&mut a, "HeaderRowCount", t.header_row_count);
    sync_u32(&mut a, "FooterRowCount", t.footer_row_count);
    sync_u32(&mut a, "BodyRowCount", t.body_row_count);
    sync_u32(&mut a, "ColumnCount", t.column_count);
    let children = t
        .children
        .iter()
        .map(|c| match c {
            TableChild::Row(e) | TableChild::Column(e) => Node::Element(e.clone()),
            TableChild::Cell(c) => {
                let mut ca = c.attrs.clone();
                sync_str(&mut ca, "Name", &Some(c.name.clone()));
                sync_u32(&mut ca, "RowSpan", c.row_span);
                sync_u32(&mut ca, "ColumnSpan", c.column_span);
                Node::Element(el("Cell", ca, story_nodes_out(&c.children)))
            }
            TableChild::Other(n) => n.clone(),
        })
        .collect();
    el("Table", a, children)
}

// ------------------------------------------------------------------ styles

fn styles_part(s: &Styles) -> Part {
    part(&s.meta, s.children.iter().map(style_node_out).collect())
}

fn style_node_out(n: &StyleNode) -> Node {
    match n {
        StyleNode::Group(g) => Node::Element(el(
            &g.element,
            g.attrs.clone(),
            g.children.iter().map(style_node_out).collect(),
        )),
        StyleNode::Style(s) => Node::Element(style_el(s)),
        StyleNode::Other(n) => n.clone(),
    }
}

fn style_el(s: &Style) -> Element {
    let mut a = s.attrs.clone();
    set_self(&mut a, &s.self_id);
    sync_str(&mut a, "Name", &Some(s.name.clone()));
    sync_str(&mut a, "NextStyle", &s.next_style);
    sync_text_attrs(&mut a, &s.text);
    let mut e = el(s.kind.element_name(), a, s.children.clone());
    if based_on(&e.children) != s.based_on {
        match &s.based_on {
            Some(b) => {
                let props = e.child_or_insert("Properties");
                let bo = props.child_or_insert("BasedOn");
                let ty = if b.contains("Style/") { "object" } else { "string" };
                bo.attrs.set("type", ty);
                bo.children = vec![Node::Text(b.clone())];
            }
            None => {
                if let Some(p) = e.child_mut("Properties") {
                    p.remove_child("BasedOn");
                }
            }
        }
    }
    e
}

// ----------------------------------------------------------- graphic/fonts

fn graphic_part(g: &Graphic) -> Part {
    let children = g
        .children
        .iter()
        .map(|c| match c {
            GraphicNode::Color(c) => {
                let mut a = c.attrs.clone();
                set_self(&mut a, &c.self_id);
                sync_str(&mut a, "Name", &Some(c.name.clone()));
                sync_str(&mut a, "Model", &c.model);
                sync_str(&mut a, "Space", &c.space);
                let v = (!c.value.is_empty() || a.get("ColorValue").is_some()).then(|| c.value.clone());
                sync_f64s(&mut a, "ColorValue", v);
                Node::Element(el("Color", a, c.children.clone()))
            }
            GraphicNode::Tint(t) => {
                let mut a = t.attrs.clone();
                set_self(&mut a, &t.self_id);
                sync_str(&mut a, "Name", &t.name);
                sync_str(&mut a, "BaseColor", &t.base_color);
                sync_f64(&mut a, "TintValue", t.tint_value);
                Node::Element(el("Tint", a, t.children.clone()))
            }
            GraphicNode::Other(n) => n.clone(),
        })
        .collect();
    part(&g.meta, children)
}

fn fonts_part(f: &Fonts) -> Part {
    let children = f
        .children
        .iter()
        .map(|c| match c {
            FontsNode::Family(fam) => {
                let mut a = fam.attrs.clone();
                set_self(&mut a, &fam.self_id);
                sync_str(&mut a, "Name", &Some(fam.name.clone()));
                let kids = fam
                    .children
                    .iter()
                    .map(|k| match k {
                        FontNode::Font(font) => {
                            let mut fa = font.attrs.clone();
                            set_self(&mut fa, &font.self_id);
                            sync_str(&mut fa, "FontFamily", &font.font_family);
                            sync_str(&mut fa, "Name", &font.name);
                            sync_str(&mut fa, "PostScriptName", &font.postscript_name);
                            sync_str(&mut fa, "FontStyleName", &font.font_style_name);
                            sync_str(&mut fa, "FontType", &font.font_type);
                            sync_str(&mut fa, "Status", &font.status);
                            Node::Element(el("Font", fa, font.children.clone()))
                        }
                        FontNode::Other(n) => n.clone(),
                    })
                    .collect();
                Node::Element(el("FontFamily", a, kids))
            }
            FontsNode::Other(n) => n.clone(),
        })
        .collect();
    part(&f.meta, children)
}
