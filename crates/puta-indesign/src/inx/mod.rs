//! INX (InDesign Interchange, CS2/CS3): detection and best-effort parsing.
//!
//! INX is a single XML file with an `<?aid …?>` processing instruction and
//! a `<Document>` root (no IDML package). No permissively licensed INX
//! samples exist, so this reader is built from the published description
//! and tested on synthetic files: it parses the full element tree, decodes
//! INX's type-prefixed attribute values (`c_` string, `e_` enum, `b_` bool,
//! `D_`/`U_` number, `l_` integer, `o_`/`rc_` object reference) and extracts
//! story text from both IDML-style (`Story`/`Content`) and INX short-name
//! (`cflo`/`pcnt`) elements.

use crate::error::{IndesignError, Result};
use crate::xml::{self, Element, Node};

#[derive(Debug, Clone, PartialEq)]
pub enum InxValue {
    String(String),
    Enum(String),
    Bool(bool),
    Number(f64),
    Integer(i64),
    Object(String),
    /// Values with other or no prefix, verbatim.
    Raw(String),
}

/// Decode an INX type-prefixed value.
pub fn decode_value(s: &str) -> InxValue {
    let Some((prefix, rest)) = s.split_once('_') else {
        return InxValue::Raw(s.to_string());
    };
    match prefix {
        "c" => InxValue::String(rest.to_string()),
        "e" => InxValue::Enum(rest.to_string()),
        "b" => match rest {
            "t" | "true" => InxValue::Bool(true),
            "f" | "false" => InxValue::Bool(false),
            _ => InxValue::Raw(s.to_string()),
        },
        "D" | "U" => rest
            .parse()
            .map(InxValue::Number)
            .unwrap_or_else(|_| InxValue::Raw(s.to_string())),
        "l" => rest
            .parse()
            .map(InxValue::Integer)
            .unwrap_or_else(|_| InxValue::Raw(s.to_string())),
        "o" | "rc" | "ro" => InxValue::Object(rest.to_string()),
        _ => InxValue::Raw(s.to_string()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InxStory {
    pub self_id: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InxDocument {
    /// Content of the `<?aid …?>` PI.
    pub aid: String,
    /// `type` from the aid PI (`document`, `snippet`, …).
    pub aid_type: Option<String>,
    pub dom_version: Option<String>,
    pub root: Element,
}

fn aid_field(aid: &str, key: &str) -> Option<String> {
    let pat = format!("{key}=\"");
    let i = aid.find(&pat)? + pat.len();
    let rest = &aid[i..];
    Some(rest[..rest.find('"')?].to_string())
}

/// True if the bytes look like INX: an `<?aid` PI and a non-package root.
pub fn is_inx(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(2048)];
    let s = String::from_utf8_lossy(head);
    s.contains("<?aid ") && !s.contains("idPkg:") && s.contains("<Document")
}

pub fn read_inx_bytes(bytes: &[u8]) -> Result<InxDocument> {
    let doc = xml::parse("INX", bytes)?;
    let aid = doc
        .prolog
        .iter()
        .find_map(|n| match n {
            Node::PI(t, c) if t == "aid" => Some(c.clone()),
            _ => None,
        })
        .ok_or_else(|| IndesignError::NotInx("no <?aid?> processing instruction".into()))?;
    if doc.root.name != "Document" {
        return Err(IndesignError::NotInx(format!(
            "root element is <{}>, expected <Document>",
            doc.root.name
        )));
    }
    if doc.root.attrs.iter().any(|(k, _)| k == "xmlns:idPkg")
        || doc.root.elements().any(|e| e.name.starts_with("idPkg:"))
    {
        return Err(IndesignError::NotInx(
            "this is an IDML designmap or flat IDML, not INX".into(),
        ));
    }
    Ok(InxDocument {
        aid_type: aid_field(&aid, "type"),
        dom_version: doc.root.attr("DOMVersion").map(str::to_string),
        aid,
        root: doc.root,
    })
}

impl InxDocument {
    /// Attribute of the root decoded from INX value syntax.
    pub fn root_value(&self, name: &str) -> Option<InxValue> {
        self.root.attr(name).map(decode_value)
    }

    /// Story texts (IDML-style `Story`/`Content` or INX `cflo`/`pcnt`).
    pub fn stories(&self) -> Vec<InxStory> {
        let mut out = Vec::new();
        for tag in ["Story", "cflo"] {
            let mut v = Vec::new();
            self.root.descendants(tag, &mut v);
            for s in v {
                let mut text = String::new();
                collect_text(s, &mut text);
                let id = s.attr("Self").map(|v| match decode_value(v) {
                    InxValue::Object(o) | InxValue::Raw(o) => o,
                    _ => v.to_string(),
                });
                out.push(InxStory { self_id: id, text });
            }
        }
        out
    }

    pub fn count(&self, names: &[&str]) -> usize {
        names
            .iter()
            .map(|n| {
                let mut v = Vec::new();
                self.root.descendants(n, &mut v);
                v.len()
            })
            .sum()
    }
}

fn collect_text(e: &Element, out: &mut String) {
    for c in e.elements() {
        match c.name.as_str() {
            "Content" | "pcnt" => {
                let t = c.text();
                match decode_value(&t) {
                    InxValue::String(s) => out.push_str(&s),
                    _ => out.push_str(&t),
                }
                if let Some(v) = c.attr("Content") {
                    out.push_str(v);
                }
            }
            "Br" => out.push('\n'),
            _ => collect_text(c, out),
        }
    }
}
