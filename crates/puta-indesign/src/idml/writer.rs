//! Typed model → IDML package.

use super::model::*;
use super::package::{write_zip, RawPackage, MIMETYPE};
use crate::attrs::{children_to, Child, XmlType};
use crate::error::Result;
use crate::xml::{self, Element, XmlDocument};

fn part_bytes<C: Child>(p: &Part<C>) -> Vec<u8> {
    let doc = XmlDocument {
        decl: p.header.decl.clone(),
        prolog: p.header.prolog.clone(),
        root: Element {
            name: p.header.root_name.clone(),
            attrs: p.header.root_attrs.clone(),
            children: children_to(&p.children),
        },
    };
    xml::write_document(&doc).into_bytes()
}

pub fn to_package(doc: &IdmlDocument) -> RawPackage {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mime = if doc.mimetype.is_empty() {
        MIMETYPE
    } else {
        doc.mimetype.as_str()
    };
    entries.push(("mimetype".into(), mime.as_bytes().to_vec()));
    let dm = XmlDocument {
        decl: doc.designmap.decl.clone(),
        prolog: doc.designmap.prolog.clone(),
        root: doc.designmap.document.to_element(),
    };
    entries.push((
        "designmap.xml".into(),
        xml::write_document(&dm).into_bytes(),
    ));
    let (meta, rest): (Vec<_>, Vec<_>) = doc
        .other_files
        .iter()
        .cloned()
        .partition(|(n, _)| n.starts_with("META-INF/"));
    entries.extend(meta);
    let mut push = |h: &PartHeader, b: Vec<u8>| entries.push((h.path.clone(), b));
    if let Some(p) = &doc.graphic {
        push(&p.header, part_bytes(p));
    }
    if let Some(p) = &doc.fonts {
        push(&p.header, part_bytes(p));
    }
    if let Some(p) = &doc.styles {
        push(&p.header, part_bytes(p));
    }
    if let Some(p) = &doc.preferences {
        push(&p.header, part_bytes(p));
    }
    for p in &doc.master_spreads {
        push(&p.header, part_bytes(p));
    }
    for p in &doc.spreads {
        push(&p.header, part_bytes(p));
    }
    if let Some(p) = &doc.backing_story {
        push(&p.header, part_bytes(p));
    }
    for p in &doc.stories {
        push(&p.header, part_bytes(p));
    }
    for p in &doc.xml_parts {
        push(&p.header, part_bytes(p));
    }
    entries.extend(rest);
    RawPackage { entries }
}

/// Serialize to IDML package bytes.
pub fn write_idml_bytes(doc: &IdmlDocument) -> Result<Vec<u8>> {
    write_zip(&to_package(doc))
}
