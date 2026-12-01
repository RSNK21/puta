//! XMP packet → document metadata, fonts, swatches, page facts, thumbnails.

use crate::xml::{self, Element};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmpMetadata {
    pub title: Option<String>,
    pub creator: Vec<String>,
    pub creator_tool: Option<String>,
    pub create_date: Option<String>,
    pub modify_date: Option<String>,
    pub metadata_date: Option<String>,
    pub format: Option<String>,
    pub document_id: Option<String>,
    pub instance_id: Option<String>,
    /// `xmpTPg:NPages` when present (often absent in InDesign files).
    pub page_count: Option<u32>,
    /// `xmpTPg:MaxPageSize` (w, h, unit).
    pub max_page_size: Option<(f64, f64, String)>,
    pub fonts: Vec<XmpFont>,
    pub swatches: Vec<XmpSwatch>,
    pub thumbnails: Vec<Thumbnail>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmpFont {
    pub name: Option<String>,
    pub family: Option<String>,
    pub face: Option<String>,
    pub font_type: Option<String>,
    pub version: Option<String>,
    pub file_name: Option<String>,
    pub composite: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmpSwatch {
    pub name: Option<String>,
    /// `CMYK`, `RGB`, `LAB`.
    pub mode: Option<String>,
    /// `PROCESS` or `SPOT`.
    pub swatch_type: Option<String>,
    /// Component values in mode order (CMYK 0–100, RGB 0–255, LAB).
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Thumbnail {
    pub format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Decoded image bytes (JPEG in practice).
    pub data: Vec<u8>,
}

/// Lower-case namespace prefixes and map the pre-2004 `xap*` prefixes to
/// `xmp*` (InDesign 3/4 write `xap:`, `xapG:`, `stFNT:`, …). Lookups below
/// use the canonical lower-case prefixes.
fn canon_name(name: &mut String) {
    if let Some((p, l)) = name.split_once(':') {
        let mut p = p.to_ascii_lowercase();
        if let Some(rest) = p.strip_prefix("xap") {
            p = format!("xmp{rest}");
        }
        *name = format!("{p}:{l}");
    }
}

fn canonicalize(e: &mut Element) {
    canon_name(&mut e.name);
    for (k, _) in &mut e.attrs {
        canon_name(k);
    }
    for c in &mut e.children {
        if let crate::xml::Node::Element(x) = c {
            canonicalize(x);
        }
    }
}

/// Value of a simple property: element text or attribute on any node.
fn prop(root: &Element, name: &str) -> Option<String> {
    let mut v = Vec::new();
    root.descendants(name, &mut v);
    if let Some(e) = v.first() {
        let li = e.elements().find_map(|alt| {
            let mut lis = Vec::new();
            alt.descendants("rdf:li", &mut lis);
            lis.first().map(|l| l.text())
        });
        return Some(li.unwrap_or_else(|| e.text()).trim().to_string());
    }
    attr_anywhere(root, name)
}

fn attr_anywhere(e: &Element, name: &str) -> Option<String> {
    if let Some(v) = e.attr(name) {
        return Some(v.to_string());
    }
    e.elements().find_map(|c| attr_anywhere(c, name))
}

fn field(e: &Element, name: &str) -> Option<String> {
    e.child(name)
        .map(|c| c.text().trim().to_string())
        .or_else(|| e.attr(name).map(str::to_string))
}

fn items<'a>(root: &'a Element, container: &'a str) -> Vec<&'a Element> {
    let mut c = Vec::new();
    root.descendants(container, &mut c);
    let mut lis = Vec::new();
    for e in c {
        for seq in e.elements() {
            lis.extend(seq.elements().filter(|l| l.name == "rdf:li"));
        }
    }
    lis
}

/// Minimal base64 decoder (standard alphabet, whitespace ignored).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn parse_xmp(packet: &[u8]) -> crate::error::Result<XmpMetadata> {
    let mut doc = xml::parse("XMP", packet)?;
    canonicalize(&mut doc.root);
    let r = &doc.root;
    let mut m = XmpMetadata {
        title: prop(r, "dc:title"),
        creator_tool: prop(r, "xmp:CreatorTool"),
        create_date: prop(r, "xmp:CreateDate"),
        modify_date: prop(r, "xmp:ModifyDate"),
        metadata_date: prop(r, "xmp:MetadataDate"),
        format: prop(r, "dc:format"),
        document_id: prop(r, "xmpmm:DocumentID"),
        instance_id: prop(r, "xmpmm:InstanceID"),
        page_count: prop(r, "xmptpg:NPages").and_then(|s| s.parse().ok()),
        ..Default::default()
    };
    let mut creators = Vec::new();
    r.descendants("dc:creator", &mut creators);
    for c in creators {
        let mut lis = Vec::new();
        c.descendants("rdf:li", &mut lis);
        m.creator
            .extend(lis.iter().map(|l| l.text().trim().to_string()));
    }
    let mut mps = Vec::new();
    r.descendants("xmptpg:MaxPageSize", &mut mps);
    if let Some(e) = mps.first() {
        let node = e.child("rdf:Description").unwrap_or(e);
        let w = field(node, "stdim:w").and_then(|s| s.parse().ok());
        let h = field(node, "stdim:h").and_then(|s| s.parse().ok());
        if let (Some(w), Some(h)) = (w, h) {
            m.max_page_size = Some((w, h, field(node, "stdim:unit").unwrap_or_default()));
        }
    }
    for li in items(r, "xmptpg:Fonts") {
        m.fonts.push(XmpFont {
            name: field(li, "stfnt:fontName"),
            family: field(li, "stfnt:fontFamily"),
            face: field(li, "stfnt:fontFace"),
            font_type: field(li, "stfnt:fontType"),
            version: field(li, "stfnt:versionString"),
            file_name: field(li, "stfnt:fontFileName"),
            composite: field(li, "stfnt:composite").map(|s| s == "True" || s == "true"),
        });
    }
    let mut groups = Vec::new();
    collect_parents_with(r, "xmpg:swatchName", &mut groups);
    for li in groups {
        let mode = field(li, "xmpg:mode");
        let keys: &[&str] = match mode.as_deref() {
            Some("RGB") => &["xmpg:red", "xmpg:green", "xmpg:blue"],
            Some("LAB") => &["xmpg:L", "xmpg:A", "xmpg:B"],
            _ => &["xmpg:cyan", "xmpg:magenta", "xmpg:yellow", "xmpg:black"],
        };
        m.swatches.push(XmpSwatch {
            name: field(li, "xmpg:swatchName"),
            swatch_type: field(li, "xmpg:type"),
            values: keys
                .iter()
                .filter_map(|k| field(li, k).and_then(|s| s.trim().parse().ok()))
                .collect(),
            mode,
        });
    }
    let mut thumbs = Vec::new();
    collect_parents_with(r, "xmpgimg:image", &mut thumbs);
    for t in thumbs {
        let data = field(t, "xmpgimg:image")
            .and_then(|s| base64_decode(&s))
            .unwrap_or_default();
        m.thumbnails.push(Thumbnail {
            format: field(t, "xmpgimg:format"),
            width: field(t, "xmpgimg:width").and_then(|s| s.parse().ok()),
            height: field(t, "xmpgimg:height").and_then(|s| s.parse().ok()),
            data,
        });
    }
    Ok(m)
}

/// Elements that have a direct child element or attribute named `name`.
fn collect_parents_with<'a>(e: &'a Element, name: &str, out: &mut Vec<&'a Element>) {
    if e.child(name).is_some() || e.attr(name).is_some() {
        out.push(e);
    }
    for c in e.elements() {
        collect_parents_with(c, name, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        assert_eq!(base64_decode("aGVs\nbG8=").unwrap(), b"hello");
    }
}
