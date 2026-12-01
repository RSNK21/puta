//! IDML package → typed model.

use super::model::*;
use super::package::{read_zip, RawPackage, MIMETYPE};
use crate::attrs::{children_from, Child, XmlType};
use crate::error::{IndesignError, Result};
use crate::xml;
use std::collections::HashSet;

/// Parse one package part file into typed children.
pub fn parse_part<C: Child>(path: &str, data: &[u8]) -> Result<Part<C>> {
    let doc = xml::parse(path, data)?;
    Ok(Part {
        header: PartHeader {
            path: path.to_string(),
            decl: doc.decl,
            prolog: doc.prolog,
            root_name: doc.root.name,
            root_attrs: doc.root.attrs,
        },
        children: children_from(doc.root.children),
    })
}

/// Parse IDML package bytes.
pub fn read_idml_bytes(bytes: &[u8]) -> Result<IdmlDocument> {
    let pkg = read_zip(bytes)?;
    from_package(&pkg)
}

pub fn from_package(pkg: &RawPackage) -> Result<IdmlDocument> {
    let mimetype = match pkg.get("mimetype") {
        Some(m) => String::from_utf8_lossy(m).trim().to_string(),
        None => String::new(),
    };
    if !mimetype.is_empty() && mimetype != MIMETYPE {
        return Err(IndesignError::NotIdml(format!("mimetype is {mimetype:?}")));
    }
    let dm_bytes = pkg
        .get("designmap.xml")
        .ok_or_else(|| IndesignError::MissingPart("designmap.xml".into()))?;
    let dm = xml::parse("designmap.xml", dm_bytes)?;
    if dm.root.name != "Document" {
        return Err(IndesignError::NotIdml(format!(
            "designmap root is <{}>",
            dm.root.name
        )));
    }
    let mut doc = IdmlDocument {
        mimetype,
        designmap: DesignMap {
            decl: dm.decl,
            prolog: dm.prolog,
            document: DesignDocument::from_element(dm.root),
        },
        ..Default::default()
    };

    let mut consumed: HashSet<&str> = ["mimetype", "designmap.xml"].into_iter().collect();
    let refs: Vec<PackageRef> = doc.designmap.document.package_refs().cloned().collect();
    for r in &refs {
        let Some(data) = pkg.get(&r.src) else {
            log::warn!("designmap references missing part {}", r.src);
            continue;
        };
        if !consumed.insert(r.src.as_str()) {
            continue;
        }
        let path = r.src.as_str();
        match r.kind.as_str() {
            "idPkg:Graphic" => doc.graphic = Some(parse_part(path, data)?),
            "idPkg:Fonts" => doc.fonts = Some(parse_part(path, data)?),
            "idPkg:Styles" => doc.styles = Some(parse_part(path, data)?),
            "idPkg:Preferences" => doc.preferences = Some(parse_part(path, data)?),
            "idPkg:MasterSpread" => doc.master_spreads.push(parse_part(path, data)?),
            "idPkg:Spread" => doc.spreads.push(parse_part(path, data)?),
            "idPkg:Story" => doc.stories.push(parse_part(path, data)?),
            "idPkg:BackingStory" => doc.backing_story = Some(parse_part(path, data)?),
            _ => doc.xml_parts.push(parse_part(path, data)?),
        }
    }
    // Keep the borrow of `pkg` names separate from `refs`.
    let consumed: HashSet<String> = consumed.into_iter().map(str::to_string).collect();
    doc.other_files = pkg
        .entries
        .iter()
        .filter(|(n, _)| !consumed.contains(n))
        .cloned()
        .collect();
    Ok(doc)
}
