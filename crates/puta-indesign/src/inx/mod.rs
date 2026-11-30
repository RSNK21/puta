//! INX (InDesign CS2/CS3 Interchange) detection and best-effort reading.
//!
//! INX is a single XML file mirroring the InDesign DOM with four-letter
//! element codes (`cflo` story, `txsr` text style range, `pcnt` content,
//! `sprd` spread, `page`, `txtf` text frame) and type-prefixed values
//! (`c_` string, `e_` enum, `o_`/`rc_` object reference, `b_` bool, `D_`
//! double, `l_` long, `x_` list). It is not mapped onto the IDML model:
//! this module detects INX, keeps the full XML tree and extracts story text
//! and page counts. No public INX samples were available, so the element
//! codes are checked against synthetic files only.

use std::path::Path;

use crate::xml::{self, Element, Node, XmlDocument};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum InxValue {
    String(String),
    Enum(String),
    ObjectRef(String),
    Bool(bool),
    Double(f64),
    Long(i64),
    /// Anything else, verbatim.
    Raw(String),
}

impl InxValue {
    pub fn parse(s: &str) -> InxValue {
        let Some((tag, rest)) = s.split_once('_') else {
            return InxValue::Raw(s.to_string());
        };
        match tag {
            "c" => InxValue::String(rest.to_string()),
            "e" => InxValue::Enum(rest.to_string()),
            "o" | "rc" | "ro" => InxValue::ObjectRef(rest.to_string()),
            "b" => match rest {
                "t" | "true" => InxValue::Bool(true),
                "f" | "false" => InxValue::Bool(false),
                _ => InxValue::Raw(s.to_string()),
            },
            "D" | "U" => rest
                .parse()
                .map(InxValue::Double)
                .unwrap_or_else(|_| InxValue::Raw(s.to_string())),
            "l" => rest
                .parse()
                .map(InxValue::Long)
                .unwrap_or_else(|_| InxValue::Raw(s.to_string())),
            _ => InxValue::Raw(s.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InxStory {
    pub self_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InxDocument {
    /// `type` from the `aid` processing instruction: "document" or "snippet".
    pub kind: String,
    pub dom_version: Option<String>,
    pub product: Option<String>,
    pub stories: Vec<InxStory>,
    pub spread_count: usize,
    pub page_count: usize,
    pub tree: XmlDocument,
}

fn aid_attr(content: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = content.find(&needle)? + needle.len();
    let end = content[start..].find('"')? + start;
    Some(content[start..end].to_string())
}

/// Cheap check on the first bytes: XML with an `aid` PI and no IDML packaging.
pub fn is_inx(head: &[u8]) -> bool {
    let s = String::from_utf8_lossy(&head[..head.len().min(4096)]);
    s.trim_start_matches('\u{feff}').trim_start().starts_with("<?xml")
        && s.contains("<?aid ")
        && s.contains("<Document")
        && !s.contains("xmlns:idPkg")
}

pub fn read_inx(path: impl AsRef<Path>) -> Result<InxDocument> {
    let bytes = std::fs::read(path)?;
    read_inx_bytes(&bytes)
}

pub fn read_inx_bytes(bytes: &[u8]) -> Result<InxDocument> {
    let tree = xml::parse_bytes(bytes, "INX")?;
    let aid = tree.prolog.iter().find_map(|n| match n {
        Node::PI { target, content } if target == "aid" => Some(content.clone()),
        _ => None,
    });
    let Some(aid) = aid else {
        return Err(Error::NotInx("no <?aid ...?> processing instruction".into()));
    };
    if tree.root.name != "Document" {
        return Err(Error::NotInx(format!("root is <{}>", tree.root.name)));
    }
    if tree.root.attrs.get("xmlns:idPkg").is_some() {
        return Err(Error::NotInx("this is an IDML designmap, not INX".into()));
    }
    let all = tree.root.descendants();
    let stories = all
        .iter()
        .filter(|e| e.name == "cflo")
        .map(|e| InxStory {
            self_id: e
                .attr("Self")
                .map(|v| match InxValue::parse(v) {
                    InxValue::ObjectRef(r) => r,
                    _ => v.to_string(),
                })
                .unwrap_or_default(),
            text: story_text(e),
        })
        .collect();
    let spread_count = all.iter().filter(|e| e.name == "sprd").count();
    let page_count = all.iter().filter(|e| e.name == "page").count();
    let kind = aid_attr(&aid, "type").unwrap_or_default();
    Ok(InxDocument {
        kind,
        dom_version: aid_attr(&aid, "DOMVersion").or_else(|| tree.root.attr("DOMVersion").map(str::to_string)),
        product: aid_attr(&aid, "product"),
        stories,
        spread_count,
        page_count,
        tree,
    })
}

fn story_text(e: &Element) -> String {
    let mut out = String::new();
    for d in e.descendants() {
        if d.name != "pcnt" {
            continue;
        }
        for n in &d.children {
            match n {
                Node::Text(t) | Node::CData(t) => {
                    out.push_str(t.strip_prefix("c_").unwrap_or(t));
                }
                Node::PI { .. } => {}
                _ => {}
            }
        }
    }
    out.replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?aid style="33" type="document" DOMVersion="5.0" readerVersion="4.0" featureSet="257" product="5.0(640)" ?>
<Document DOMVersion="5.0" Self="rc_d">
  <sprd Self="rc_ub1"><page Self="rc_ub6"/><page Self="rc_ub7"/></sprd>
  <cflo Self="rc_u1a6">
    <txsr prst="o_u7f" crst="o_u7e"><pcnt>c_नमस्ते दुनिया&#xD;Hello</pcnt></txsr>
  </cflo>
</Document>"#;

    #[test]
    fn reads_synthetic_inx() {
        assert!(is_inx(SAMPLE.as_bytes()));
        let d = read_inx_bytes(SAMPLE.as_bytes()).expect("inx");
        assert_eq!(d.kind, "document");
        assert_eq!(d.dom_version.as_deref(), Some("5.0"));
        assert_eq!(d.page_count, 2);
        assert_eq!(d.spread_count, 1);
        assert_eq!(d.stories[0].self_id, "u1a6");
        assert_eq!(d.stories[0].text, "नमस्ते दुनिया\nHello");
    }

    #[test]
    fn values() {
        assert_eq!(InxValue::parse("D_12.5"), InxValue::Double(12.5));
        assert_eq!(InxValue::parse("o_u7f"), InxValue::ObjectRef("u7f".into()));
        assert_eq!(InxValue::parse("b_t"), InxValue::Bool(true));
    }

    #[test]
    fn rejects_plain_xml() {
        assert!(read_inx_bytes(b"<?xml version=\"1.0\"?><Document/>").is_err());
    }
}
