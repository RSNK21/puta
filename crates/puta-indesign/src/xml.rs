//! A small, lossless XML tree used for every IDML/INX part.
//!
//! Attribute order, processing instructions, comments and CDATA are kept.
//! Whitespace-only text between child elements (indentation) is dropped on
//! parse and regenerated on write; text in leaf and mixed-content elements is
//! kept verbatim.

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};

/// Ordered attribute list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Attrs(pub Vec<(String, String)>);

impl Attrs {
    pub fn new() -> Self {
        Attrs(Vec::new())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Set in place when present, otherwise append.
    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((key.to_string(), value)),
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        let idx = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(idx).1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
    CData(String),
    Comment(String),
    /// Processing instruction; `content` excludes the leading space.
    PI {
        target: String,
        content: String,
    },
}

impl Node {
    pub fn as_element(&self) -> Option<&Element> {
        match self {
            Node::Element(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    /// Qualified name as written, e.g. `idPkg:Story`.
    pub name: String,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Element {
            name: name.into(),
            attrs: Attrs::new(),
            children: Vec::new(),
        }
    }

    pub fn with_attr(mut self, key: &str, value: impl Into<String>) -> Self {
        self.attrs.set(key, value);
        self
    }

    pub fn with_child(mut self, child: Element) -> Self {
        self.children.push(Node::Element(child));
        self
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key)
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(Node::as_element)
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.children.iter_mut().find_map(|n| match n {
            Node::Element(e) if e.name == name => Some(e),
            _ => None,
        })
    }

    /// Child element `name`, created (appended) when missing.
    pub fn child_or_insert(&mut self, name: &str) -> &mut Element {
        let idx = match self
            .children
            .iter()
            .position(|n| matches!(n, Node::Element(e) if e.name == name))
        {
            Some(i) => i,
            None => {
                self.children.push(Node::Element(Element::new(name)));
                self.children.len() - 1
            }
        };
        match &mut self.children[idx] {
            Node::Element(e) => e,
            // The index was chosen to point at an element.
            _ => unreachable!("index points at element"),
        }
    }

    pub fn remove_child(&mut self, name: &str) {
        self.children
            .retain(|n| !matches!(n, Node::Element(e) if e.name == name));
    }

    /// Concatenated direct text and CDATA content.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for n in &self.children {
            match n {
                Node::Text(t) | Node::CData(t) => s.push_str(t),
                _ => {}
            }
        }
        s
    }

    /// Local name (after any `prefix:`).
    pub fn local_name(&self) -> &str {
        local(&self.name)
    }

    /// Depth-first iterator over this element and all descendants.
    pub fn descendants(&self) -> Vec<&Element> {
        let mut out = Vec::new();
        let mut stack = vec![self];
        while let Some(e) = stack.pop() {
            out.push(e);
            let kids: Vec<&Element> = e.elements().collect();
            for k in kids.into_iter().rev() {
                stack.push(k);
            }
        }
        out
    }
}

pub fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Decl {
    pub version: String,
    pub encoding: Option<String>,
    pub standalone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlDocument {
    pub decl: Option<Decl>,
    /// Comments and processing instructions before the root element.
    pub prolog: Vec<Node>,
    pub root: Element,
}

impl XmlDocument {
    pub fn new(root: Element) -> Self {
        XmlDocument {
            decl: Some(Decl {
                version: "1.0".into(),
                encoding: Some("UTF-8".into()),
                standalone: Some("yes".into()),
            }),
            prolog: Vec::new(),
            root,
        }
    }
}

/// Parse UTF-8 bytes (a BOM is skipped).
pub fn parse_bytes(bytes: &[u8], part: &str) -> Result<XmlDocument, crate::Error> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let s = std::str::from_utf8(bytes).map_err(|_| crate::Error::Utf8(part.to_string()))?;
    parse(s, part)
}

pub fn parse(s: &str, part: &str) -> Result<XmlDocument, crate::Error> {
    let err = |m: &dyn std::fmt::Display| crate::Error::xml(part, m);
    let mut reader = Reader::from_str(s);
    reader.config_mut().trim_text(false);
    let mut doc = XmlDocument::default();
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;

    fn push_node(stack: &mut [Element], prolog: &mut Vec<Node>, node: Node) {
        match stack.last_mut() {
            Some(top) => {
                // Merge adjacent text produced by entity references.
                if let (Node::Text(t), Some(Node::Text(prev))) = (&node, top.children.last_mut()) {
                    prev.push_str(t);
                    return;
                }
                top.children.push(node)
            }
            None => {
                if !matches!(node, Node::Text(_)) {
                    prolog.push(node)
                }
            }
        }
    }

    loop {
        let ev = reader.read_event().map_err(|e| err(&e))?;
        match ev {
            Event::Decl(d) => {
                let version = d.version().map_err(|e| err(&e))?.into_owned();
                let encoding = match d.encoding() {
                    Some(r) => Some(r.map_err(|e| err(&e))?.into_owned()),
                    None => None,
                };
                let standalone = match d.standalone() {
                    Some(r) => Some(r.map_err(|e| err(&e))?.into_owned()),
                    None => None,
                };
                doc.decl = Some(Decl {
                    version,
                    encoding,
                    standalone,
                });
            }
            Event::Start(e) | Event::Empty(_) if root.is_some() => {
                let _ = e;
                return Err(err(&"content after root element"));
            }
            Event::Start(e) => {
                let el = start_element(&e, part)?;
                stack.push(el);
            }
            Event::Empty(e) => {
                let el = start_element(&e, part)?;
                if stack.is_empty() {
                    root = Some(el);
                } else {
                    push_node(&mut stack, &mut doc.prolog, Node::Element(el));
                }
            }
            Event::End(_) => {
                let mut el = stack.pop().ok_or_else(|| err(&"unbalanced end tag"))?;
                finish_element(&mut el);
                if stack.is_empty() {
                    root = Some(el);
                } else {
                    push_node(&mut stack, &mut doc.prolog, Node::Element(el));
                }
            }
            Event::Text(t) => {
                let s = t.xml10_content().into_owned();
                push_node(&mut stack, &mut doc.prolog, Node::Text(s));
            }
            Event::GeneralRef(r) => {
                let s = if r.is_char_ref() {
                    match r.resolve_char_ref().map_err(|e| err(&e))? {
                        Some(c) => c.to_string(),
                        None => return Err(err(&"bad character reference")),
                    }
                } else {
                    match &*r {
                        "amp" => "&".to_string(),
                        "lt" => "<".to_string(),
                        "gt" => ">".to_string(),
                        "quot" => "\"".to_string(),
                        "apos" => "'".to_string(),
                        other => return Err(err(&format!("unknown entity &{other};"))),
                    }
                };
                push_node(&mut stack, &mut doc.prolog, Node::Text(s));
            }
            Event::CData(c) => {
                let s = c.xml10_content().into_owned();
                push_node(&mut stack, &mut doc.prolog, Node::CData(s));
            }
            Event::Comment(c) => {
                let s = c.xml10_content().into_owned();
                if root.is_none() {
                    push_node(&mut stack, &mut doc.prolog, Node::Comment(s));
                }
            }
            Event::PI(p) => {
                let target = p.target().to_string();
                let content = p.content().trim_start().to_string();
                if root.is_none() {
                    push_node(&mut stack, &mut doc.prolog, Node::PI { target, content });
                }
            }
            Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(err(&"unexpected end of document"));
    }
    doc.root = root.ok_or_else(|| err(&"no root element"))?;
    Ok(doc)
}

fn start_element(e: &quick_xml::events::BytesStart<'_>, part: &str) -> Result<Element, crate::Error> {
    let name = String::from_utf8_lossy(e.name().as_ref().as_bytes()).into_owned();
    let mut el = Element::new(name);
    for a in e.attributes() {
        let a = a.map_err(|x| crate::Error::xml(part, x))?;
        let key = a.key.as_ref().to_string();
        let value = a
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|x| crate::Error::xml(part, x))?
            .into_owned();
        el.attrs.0.push((key, value));
    }
    Ok(el)
}

fn finish_element(el: &mut Element) {
    if el.children.iter().any(|n| matches!(n, Node::Element(_))) {
        el.children.retain(|n| match n {
            Node::Text(t) => !t.chars().all(char::is_whitespace),
            _ => true,
        });
    }
}

trait AsBytes {
    fn as_bytes(&self) -> &[u8];
}
impl AsBytes for &str {
    fn as_bytes(&self) -> &[u8] {
        str::as_bytes(self)
    }
}

// ---------------------------------------------------------------- writing

pub fn write(doc: &XmlDocument) -> String {
    let mut out = String::new();
    if let Some(d) = &doc.decl {
        out.push_str("<?xml version=\"");
        out.push_str(&d.version);
        out.push('"');
        if let Some(e) = &d.encoding {
            out.push_str(" encoding=\"");
            out.push_str(e);
            out.push('"');
        }
        if let Some(s) = &d.standalone {
            out.push_str(" standalone=\"");
            out.push_str(s);
            out.push('"');
        }
        out.push_str("?>\n");
    }
    for n in &doc.prolog {
        write_node(&mut out, n, 0, false);
        out.push('\n');
    }
    write_element(&mut out, &doc.root, 0);
    out
}

/// Serialize one element (no declaration).
pub fn element_to_string(el: &Element) -> String {
    let mut s = String::new();
    write_element(&mut s, el, 0);
    s
}

fn indent(out: &mut String, depth: usize) {
    out.push('\n');
    for _ in 0..depth {
        out.push('\t');
    }
}

fn write_element(out: &mut String, el: &Element, depth: usize) {
    out.push('<');
    out.push_str(&el.name);
    for (k, v) in el.attrs.iter() {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        escape_attr(out, v);
        out.push('"');
    }
    if el.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    let mixed = el
        .children
        .iter()
        .any(|n| matches!(n, Node::Text(_) | Node::CData(_)));
    let has_elements = el.children.iter().any(|n| matches!(n, Node::Element(_)));
    let pretty = !mixed && has_elements;
    for n in &el.children {
        if pretty {
            indent(out, depth + 1);
        }
        write_node(out, n, depth + 1, pretty);
    }
    if pretty {
        indent(out, depth);
    }
    out.push_str("</");
    out.push_str(&el.name);
    out.push('>');
}

fn write_node(out: &mut String, n: &Node, depth: usize, pretty: bool) {
    match n {
        Node::Element(e) => write_element(out, e, if pretty { depth } else { 0 }),
        Node::Text(t) => escape_text(out, t),
        Node::CData(t) => {
            out.push_str("<![CDATA[");
            out.push_str(&t.replace("]]>", "]]]]><![CDATA[>"));
            out.push_str("]]>");
        }
        Node::Comment(c) => {
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
        }
        Node::PI { target, content } => {
            out.push_str("<?");
            out.push_str(target);
            if !content.is_empty() {
                out.push(' ');
                out.push_str(content);
            }
            out.push_str("?>");
        }
    }
}

fn escape_text(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(c),
        }
    }
}

fn escape_attr(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_mixed() {
        let src = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<?aid style=\"50\"?>\n<A b=\"1&amp;&#xA;\" c=\"&quot;\">\n\t<B>x &lt; <?ACE 7?>y</B>\n\t<C/>\n</A>";
        let doc = parse(src, "t").expect("parse");
        assert_eq!(doc.root.attr("b"), Some("1&\n"));
        assert_eq!(doc.root.children.len(), 2);
        let b = doc.root.child("B").expect("B");
        assert_eq!(b.children.len(), 3);
        let out = write(&doc);
        assert_eq!(out, src);
        assert_eq!(parse(&out, "t").expect("reparse"), doc);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("<a><b></a>", "t").is_err());
        assert!(parse("", "t").is_err());
    }
}
