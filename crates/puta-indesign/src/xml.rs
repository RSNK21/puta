//! Order-preserving generic XML tree used as the lossless substrate for the
//! typed IDML model, plus a parser (quick-xml) and a serializer.
//!
//! Whitespace rule (applied identically by parser and writer so round trips
//! are stable): whitespace-only text is dropped from an element that has
//! element children and no other text; an element containing text, CDATA or
//! processing instructions is written inline, without added indentation.

use crate::error::{IndesignError, Result};
use quick_xml::events::Event;
use quick_xml::Reader;

/// Ordered attribute list.
pub type Attrs = Vec<(String, String)>;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
    CData(String),
    /// Processing instruction: target and content (content may be empty).
    PI(String, String),
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Attrs,
    pub children: Vec<Node>,
}

impl Element {
    pub fn new(name: impl Into<String>) -> Self {
        Element {
            name: name.into(),
            ..Default::default()
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((name.to_string(), value)),
        }
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    /// Concatenated text and CDATA content of this element (not descendants).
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

    /// Depth-first search for descendants named `name`.
    pub fn descendants<'a>(&'a self, name: &'a str, out: &mut Vec<&'a Element>) {
        for e in self.elements() {
            if e.name == name {
                out.push(e);
            }
            e.descendants(name, out);
        }
    }
}

/// A parsed XML file: declaration content, prolog nodes and root element.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlDocument {
    /// Content of the `<?xml ...?>` declaration, without the delimiters.
    pub decl: Option<String>,
    /// Processing instructions/comments before the root (e.g. `<?aid ...?>`).
    pub prolog: Vec<Node>,
    pub root: Element,
}

pub const DEFAULT_DECL: &str = r#"xml version="1.0" encoding="UTF-8" standalone="yes""#;

fn resolve_ref(name: &str) -> Option<String> {
    if let Some(num) = name.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        return char::from_u32(code).map(|c| c.to_string());
    }
    quick_xml::escape::resolve_predefined_entity(name).map(str::to_string)
}

fn push_text(children: &mut Vec<Node>, s: &str) {
    if let Some(Node::Text(t)) = children.last_mut() {
        t.push_str(s);
    } else {
        children.push(Node::Text(s.to_string()));
    }
}

fn finish_element(mut e: Element) -> Element {
    let has_elem = e.children.iter().any(|n| matches!(n, Node::Element(_)));
    let has_real_text = e.children.iter().any(|n| match n {
        Node::Text(t) => !t.trim().is_empty(),
        Node::CData(_) => true,
        _ => false,
    });
    if has_elem && !has_real_text {
        e.children.retain(|n| !matches!(n, Node::Text(_)));
    }
    e
}

fn start_to_element(part: &str, s: &quick_xml::events::BytesStart<'_>) -> Result<Element> {
    let name = s.name().as_ref().to_string();
    let mut attrs = Vec::new();
    for a in s.attributes() {
        let a = a.map_err(|e| IndesignError::xml(part, e))?;
        let key = a.key.as_ref().to_string();
        #[allow(deprecated)] // normalized_value() would fold whitespace
        let val = a
            .unescape_value()
            .map_err(|e| IndesignError::xml(part, e))?
            .into_owned();
        attrs.push((key, val));
    }
    Ok(Element {
        name,
        attrs,
        children: Vec::new(),
    })
}

/// Parse an XML file. `part` names the file in error messages.
pub fn parse(part: &str, data: &[u8]) -> Result<XmlDocument> {
    let text = std::str::from_utf8(data).map_err(|e| IndesignError::xml(part, e))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut doc = XmlDocument::default();
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    loop {
        let ev = reader.read_event().map_err(|e| {
            IndesignError::xml(part, format!("at byte {}: {e}", reader.buffer_position()))
        })?;
        match ev {
            Event::Decl(d) => {
                doc.decl = Some(d.as_ref().trim().to_string());
            }
            Event::Start(s) => stack.push(start_to_element(part, &s)?),
            Event::Empty(s) => {
                let e = start_to_element(part, &s)?;
                match stack.last_mut() {
                    Some(p) => p.children.push(Node::Element(e)),
                    None => root = Some(e),
                }
            }
            Event::End(_) => {
                let e = stack
                    .pop()
                    .ok_or_else(|| IndesignError::xml(part, "unbalanced end tag"))?;
                let e = finish_element(e);
                match stack.last_mut() {
                    Some(p) => p.children.push(Node::Element(e)),
                    None => root = Some(e),
                }
            }
            Event::Text(t) => {
                if let Some(p) = stack.last_mut() {
                    push_text(&mut p.children, &t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                let name = r.xml10_content();
                let s = resolve_ref(&name)
                    .ok_or_else(|| IndesignError::xml(part, format!("unknown entity &{name};")))?;
                if let Some(p) = stack.last_mut() {
                    push_text(&mut p.children, &s);
                }
            }
            Event::CData(c) => {
                let s = c.as_ref().to_string();
                if let Some(p) = stack.last_mut() {
                    p.children.push(Node::CData(s));
                }
            }
            Event::Comment(c) => {
                let n = Node::Comment(c.as_ref().to_string());
                match stack.last_mut() {
                    Some(p) => p.children.push(n),
                    None if root.is_none() => doc.prolog.push(n),
                    None => {}
                }
            }
            Event::PI(p) => {
                let n = Node::PI(p.target().to_string(), p.content().trim().to_string());
                match stack.last_mut() {
                    Some(e) => e.children.push(n),
                    None if root.is_none() => doc.prolog.push(n),
                    None => {}
                }
            }
            Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(IndesignError::xml(part, "unexpected end of file"));
    }
    doc.root = root.ok_or_else(|| IndesignError::xml(part, "no root element"))?;
    Ok(doc)
}

pub fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
}

pub fn escape_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
}

fn write_pi(target: &str, content: &str, out: &mut String) {
    out.push_str("<?");
    out.push_str(target);
    if !content.is_empty() {
        out.push(' ');
        out.push_str(content);
    }
    out.push_str("?>");
}

fn write_node(n: &Node, depth: usize, inline: bool, out: &mut String) {
    let indent = |out: &mut String| {
        if !inline {
            out.push('\n');
            for _ in 0..depth {
                out.push('\t');
            }
        }
    };
    match n {
        Node::Element(e) => {
            indent(out);
            write_element(e, depth, out);
        }
        Node::Text(t) => escape_text(t, out),
        Node::CData(t) => {
            // Split any "]]>" across sections so the content survives.
            out.push_str("<![CDATA[");
            out.push_str(&t.replace("]]>", "]]]]><![CDATA[>"));
            out.push_str("]]>");
        }
        Node::PI(t, c) => {
            indent(out);
            write_pi(t, c, out);
        }
        Node::Comment(c) => {
            indent(out);
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
        }
    }
}

pub fn write_element(e: &Element, depth: usize, out: &mut String) {
    out.push('<');
    out.push_str(&e.name);
    for (k, v) in &e.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        escape_attr(v, out);
        out.push('"');
    }
    if e.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    let inline = e
        .children
        .iter()
        .any(|n| matches!(n, Node::Text(_) | Node::CData(_) | Node::PI(..)));
    for c in &e.children {
        write_node(c, depth + 1, inline, out);
    }
    if !inline {
        out.push('\n');
        for _ in 0..depth {
            out.push('\t');
        }
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// Serialize a document with tab indentation, as InDesign does.
pub fn write_document(doc: &XmlDocument) -> String {
    let mut out = String::new();
    out.push_str("<?");
    out.push_str(doc.decl.as_deref().unwrap_or(DEFAULT_DECL));
    out.push_str("?>");
    for n in &doc.prolog {
        out.push('\n');
        match n {
            Node::PI(t, c) => write_pi(t, c, &mut out),
            Node::Comment(c) => {
                out.push_str("<!--");
                out.push_str(c);
                out.push_str("-->");
            }
            _ => {}
        }
    }
    out.push('\n');
    write_element(&doc.root, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_mixed_content() {
        let src = "<?xml version=\"1.0\"?>\n<?aid style=\"50\" ?>\n<a x=\"1 &amp; 2\">\n\t<Content>a<?ACE 18?>b &lt; c</Content>\n\t<Content> </Content>\n\t<Content><?ACE 4?></Content>\n</a>";
        let d = parse("t", src.as_bytes()).unwrap();
        assert_eq!(d.root.attr("x"), Some("1 & 2"));
        let c = d.root.elements().next().unwrap();
        assert_eq!(c.children.len(), 3);
        let out = write_document(&d);
        let d2 = parse("t", out.as_bytes()).unwrap();
        assert_eq!(d, d2);
        assert_eq!(d2.root.elements().nth(1).unwrap().text(), " ");
    }
}
