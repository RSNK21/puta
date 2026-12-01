//! Minimal namespace-agnostic XML tree built on quick-xml.

use crate::OfficeError;
use quick_xml::events::Event;
use quick_xml::Reader;

const MAX_DEPTH: usize = 1024;

#[derive(Debug, Clone, Default)]
pub(crate) struct Element {
    /// Local name (namespace prefix stripped).
    pub name: String,
    /// Attributes by local name.
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Elem(Element),
    Text(String),
}

impl Element {
    pub fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == local)
            .map(|(_, v)| v.as_str())
    }

    pub fn elems(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Elem(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn child(&self, local: &str) -> Option<&Element> {
        self.elems().find(|e| e.name == local)
    }

    pub fn children_named<'a>(&'a self, local: &'a str) -> impl Iterator<Item = &'a Element> {
        self.elems().filter(move |e| e.name == local)
    }

    /// `w:val`-style attribute of a named child.
    pub fn child_val(&self, local: &str) -> Option<&str> {
        self.child(local).and_then(|c| c.attr("val"))
    }

    /// Concatenated text of direct text children.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for n in &self.children {
            if let Node::Text(t) = n {
                s.push_str(t);
            }
        }
        s
    }

    /// Depth-first search for the first descendant with this local name.
    pub fn find(&self, local: &str) -> Option<&Element> {
        let mut stack: Vec<&Element> = vec![self];
        while let Some(e) = stack.pop() {
            if e.name == local && !std::ptr::eq(e, self) {
                return Some(e);
            }
            for c in e.elems().collect::<Vec<_>>().into_iter().rev() {
                stack.push(c);
            }
        }
        None
    }
}

fn local(qname: &str) -> String {
    qname.rsplit(':').next().unwrap_or(qname).to_string()
}

fn xml_err(part: &str, e: impl std::fmt::Display) -> OfficeError {
    OfficeError::Xml {
        part: part.to_string(),
        message: e.to_string(),
    }
}

fn element_from(
    start: &quick_xml::events::BytesStart<'_>,
    part: &str,
) -> Result<Element, OfficeError> {
    let name = local(start.name().as_ref());
    let mut attrs = Vec::new();
    for a in start.attributes() {
        let a = a.map_err(|e| xml_err(part, e))?;
        let key = local(a.key.as_ref());
        let value = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| xml_err(part, e))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Element {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn push_text(stack: &mut [Element], text: &str) {
    if let Some(top) = stack.last_mut() {
        if let Some(Node::Text(t)) = top.children.last_mut() {
            t.push_str(text);
        } else {
            top.children.push(Node::Text(text.to_string()));
        }
    }
}

/// Decode bytes (UTF-8 or BOM-marked UTF-16) to a string.
pub(crate) fn decode_xml_bytes(data: &[u8]) -> String {
    let (enc, bom) = encoding_rs::Encoding::for_bom(data).unwrap_or((encoding_rs::UTF_8, 0));
    let (s, _) = enc.decode_without_bom_handling(&data[bom..]);
    s.into_owned()
}

/// Parse a document into a tree and return its root element.
pub(crate) fn parse(xml: &str, part: &str) -> Result<Element, OfficeError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    loop {
        let ev = reader.read_event().map_err(|e| xml_err(part, e))?;
        match ev {
            Event::Start(s) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(xml_err(part, "nesting too deep"));
                }
                stack.push(element_from(&s, part)?);
            }
            Event::Empty(s) => {
                let e = element_from(&s, part)?;
                match stack.last_mut() {
                    Some(top) => top.children.push(Node::Elem(e)),
                    None => root = root.or(Some(e)),
                }
            }
            Event::End(_) => {
                let e = stack
                    .pop()
                    .ok_or_else(|| xml_err(part, "unbalanced end tag"))?;
                match stack.last_mut() {
                    Some(top) => top.children.push(Node::Elem(e)),
                    None => root = root.or(Some(e)),
                }
            }
            Event::Text(t) => push_text(&mut stack, &t.xml10_content()),
            Event::CData(t) => push_text(&mut stack, &t.xml10_content()),
            Event::GeneralRef(r) => {
                let s = if r.is_char_ref() {
                    r.resolve_char_ref()
                        .map_err(|e| xml_err(part, e))?
                        .map(String::from)
                        .unwrap_or_default()
                } else {
                    match r.xml10_content().as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => "",
                    }
                    .to_string()
                };
                push_text(&mut stack, &s);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    root.ok_or_else(|| xml_err(part, "no root element"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_entities_and_namespaces() {
        let x = r#"<?xml version="1.0"?><w:doc xmlns:w="x"><w:t a:b="1 &amp; 2">A &amp; B&#x41;</w:t><w:e/></w:doc>"#;
        let r = super::parse(x, "t").unwrap();
        assert_eq!(r.name, "doc");
        let t = r.child("t").unwrap();
        assert_eq!(t.text(), "A & BA");
        assert_eq!(t.attr("b"), Some("1 & 2"));
        assert!(r.child("e").is_some());
        assert!(r.find("e").is_some());
    }
}
