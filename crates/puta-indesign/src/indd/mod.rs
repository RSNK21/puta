//! INDD/INDT reading.
//!
//! [`read_info`] is a small native reader for the container: the header
//! (GUID, `DOCUMENT`, byte order at 0x18, version at 0x1D/0x21), the two
//! 4096-byte master pages (the one with the higher sequence number is
//! active), and the contiguous object stream after the database pages, which
//! holds the XMP packet (metadata, fonts, swatches, thumbnail).
//!
//! Full INDD→IDML conversion is delegated to the `indd` crate
//! (storytold/indd-utils); see `THIRD_PARTY.md`.

use std::path::Path;

use crate::idml::model::Document;
use crate::xml::{self, Element};
use crate::{Error, Result};

pub const SIGNATURE: [u8; 16] = [
    0x06, 0x06, 0xED, 0xF5, 0xD8, 0x1D, 0x46, 0xE5, 0xBD, 0x31, 0xEF, 0xE7, 0xFE, 0x74, 0xB7, 0x1D,
];
pub const PAGE_SIZE: usize = 4096;
const CONTIG_HEADER: [u8; 16] = [
    0xDE, 0x39, 0x39, 0x79, 0x51, 0x88, 0x4B, 0x6C, 0x8E, 0x63, 0xEE, 0xF8, 0xAE, 0xE0, 0xDD, 0x38,
];
const CONTIG_TRAILER: [u8; 16] = [
    0xFD, 0xCE, 0xDB, 0x70, 0xF7, 0x86, 0x4B, 0x4F, 0xA4, 0xD3, 0xC7, 0x28, 0xB3, 0x41, 0x71, 0x06,
];
const XMP_START: &[u8] = b"<?xpacket begin=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endianness {
    Little,
    Big,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

impl Version {
    /// Marketing name, e.g. 7.5 → "CS5.5", 20.x → "2025".
    pub fn product_name(&self) -> String {
        match (self.major, self.minor) {
            (3, _) => "CS".into(),
            (4, _) => "CS2".into(),
            (5, _) => "CS3".into(),
            (6, _) => "CS4".into(),
            (7, 0) => "CS5".into(),
            (7, _) => "CS5.5".into(),
            (8, _) => "CS6".into(),
            (9, _) => "CC".into(),
            (10, _) => "CC 2014".into(),
            (11, _) => "CC 2015".into(),
            (12, _) => "CC 2017".into(),
            (13, _) => "CC 2018".into(),
            (m, _) if m >= 14 => format!("{}", 2019 + (m - 14)),
            (m, n) => format!("{m}.{n}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub version: Version,
    pub endianness: Endianness,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thumbnail {
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Decoded image bytes (normally JPEG).
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmpFont {
    pub name: String,
    pub family: Option<String>,
    pub face: Option<String>,
    pub font_type: Option<String>,
}

/// Facts from the XMP packet. Older files carry fewer of them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmpInfo {
    pub creator_tool: Option<String>,
    pub create_date: Option<String>,
    pub modify_date: Option<String>,
    pub title: Option<String>,
    /// `xmpTPg:NPages`; InDesign does not always write it.
    pub page_count: Option<u32>,
    pub fonts: Vec<XmpFont>,
    pub swatches: Vec<String>,
    pub thumbnails: Vec<Thumbnail>,
}

/// What can be read from an INDD/INDT file without converting it.
#[derive(Debug, Clone, PartialEq)]
pub struct InddInfo {
    pub header: Header,
    /// Index (0/1) of the active master page.
    pub active_master: usize,
    pub master_sequence: u64,
    /// Database pages, including both master pages.
    pub db_pages: u32,
    /// Number of objects in the contiguous stream.
    pub contig_objects: usize,
    pub xmp_packet: Option<String>,
    pub xmp: XmpInfo,
}

fn u32_at(b: &[u8], off: usize, e: Endianness) -> Option<u32> {
    let s: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(match e {
        Endianness::Little => u32::from_le_bytes(s),
        Endianness::Big => u32::from_be_bytes(s),
    })
}

fn le_u64(b: &[u8], off: usize) -> Option<u64> {
    let s: [u8; 8] = b.get(off..off + 8)?.try_into().ok()?;
    Some(u64::from_le_bytes(s))
}

/// True when the bytes start with the INDD/INDT signature.
pub fn is_indd(bytes: &[u8]) -> bool {
    bytes.starts_with(&SIGNATURE)
}

pub fn parse_header(page: &[u8]) -> Result<Header> {
    if page.len() < 0x25 {
        return Err(Error::TruncatedIndd {
            needed: 0x25,
            got: page.len(),
        });
    }
    if !is_indd(page) {
        return Err(Error::NotIndd("missing InDesign database signature".into()));
    }
    if &page[0x10..0x18] != b"DOCUMENT" {
        // InDesign 1.x/1.5 put the kind at 0x5C.
        if page.get(0x5C..0x64) == Some(b"DOCUMENT".as_slice()) {
            return Err(Error::UnsupportedIndd("InDesign 1.x layout".into()));
        }
        return Err(Error::NotIndd("no DOCUMENT marker at 0x10".into()));
    }
    let endianness = match page[0x18] {
        1 => Endianness::Little,
        2 => Endianness::Big,
        b => return Err(Error::UnsupportedIndd(format!("byte order flag {b}"))),
    };
    let major = u32_at(page, 0x1D, endianness).unwrap_or(0);
    let minor = u32_at(page, 0x21, endianness).unwrap_or(0);
    Ok(Header {
        version: Version { major, minor },
        endianness,
    })
}

const SEQUENCE_OFFSET: usize = 0x108;
const DB_PAGES_OFFSET: usize = 0x118;

pub fn read_info(path: impl AsRef<Path>) -> Result<InddInfo> {
    let bytes = std::fs::read(path)?;
    read_info_bytes(&bytes)
}

pub fn read_info_bytes(bytes: &[u8]) -> Result<InddInfo> {
    let first = parse_header(&bytes[..bytes.len().min(PAGE_SIZE)])?;
    if bytes.len() < 2 * PAGE_SIZE {
        return Err(Error::TruncatedIndd {
            needed: 2 * PAGE_SIZE,
            got: bytes.len(),
        });
    }
    let second = parse_header(&bytes[PAGE_SIZE..2 * PAGE_SIZE]);
    let seq = |i: usize| le_u64(bytes, i * PAGE_SIZE + SEQUENCE_OFFSET).unwrap_or(0);
    let active = usize::from(second.is_ok() && seq(1) > seq(0));
    let header = match (active, second) {
        (1, Ok(h)) => h,
        _ => first,
    };
    let db_pages = u32_at(bytes, active * PAGE_SIZE + DB_PAGES_OFFSET, Endianness::Little).unwrap_or(0);
    let start = db_pages as usize * PAGE_SIZE;
    if bytes.len() < start {
        return Err(Error::TruncatedIndd {
            needed: start,
            got: bytes.len(),
        });
    }

    let mut contig = 0;
    let mut xmp_packet = None;
    let mut pos = start;
    while let Some(marker) = bytes.get(pos..pos + 32) {
        if marker[..16] != CONTIG_HEADER {
            break;
        }
        let uid = u32_at(marker, 16, Endianness::Little).unwrap_or(0);
        let len = u32_at(marker, 24, Endianness::Little).unwrap_or(0) as usize;
        let data_start = pos + 32;
        let Some(trailer_pos) = data_start.checked_add(len) else { break };
        let Some(trailer) = bytes.get(trailer_pos..trailer_pos + 32) else { break };
        if trailer[..16] != CONTIG_TRAILER || u32_at(trailer, 16, Endianness::Little) != Some(uid) {
            break;
        }
        let data = &bytes[data_start..trailer_pos];
        if xmp_packet.is_none() {
            xmp_packet = xmp_in_object(data, header.endianness);
        }
        contig += 1;
        pos = trailer_pos + 32;
    }
    let xmp = xmp_packet
        .as_deref()
        .map(parse_xmp)
        .unwrap_or_default();
    Ok(InddInfo {
        header,
        active_master: active,
        master_sequence: seq(active),
        db_pages,
        contig_objects: contig,
        xmp_packet,
        xmp,
    })
}

/// An XMP object is a u32 length (either byte order in practice) and the packet.
fn xmp_in_object(data: &[u8], e: Endianness) -> Option<String> {
    if data.len() < 4 + XMP_START.len() {
        return None;
    }
    let room = data.len() - 4;
    let a = u32_at(data, 0, e)? as usize;
    let b = (a as u32).swap_bytes() as usize;
    let len = [a, b]
        .into_iter()
        .find(|&n| n == room)
        .or_else(|| [a, b].into_iter().find(|&n| n <= room))?;
    let packet = &data[4..4 + len];
    if !packet.starts_with(XMP_START) {
        return None;
    }
    // Trim anything after the closing packet PI.
    let end = find(packet, b"<?xpacket end=")
        .and_then(|i| find(&packet[i..], b"?>").map(|j| i + j + 2))
        .unwrap_or(packet.len());
    Some(String::from_utf8_lossy(&packet[..end]).into_owned())
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// Value of a property written either as an attribute or as a child element
/// (any namespace prefix), on `e`.
fn prop(e: &Element, local: &str) -> Option<String> {
    for (k, v) in e.attrs.iter() {
        if xml::local(k) == local {
            return Some(v.to_string());
        }
    }
    e.elements().find(|c| c.local_name() == local).map(|c| {
        // dc:title style: rdf:Alt/rdf:li
        let t = c.text();
        if t.trim().is_empty() {
            c.descendants()
                .into_iter()
                .find(|d| d.local_name() == "li")
                .map(|d| d.text())
                .unwrap_or_default()
        } else {
            t
        }
    })
}

pub fn parse_xmp(packet: &str) -> XmpInfo {
    let mut info = XmpInfo::default();
    let Ok(doc) = xml::parse(packet, "XMP") else {
        return info;
    };
    for e in doc.root.descendants() {
        match e.local_name() {
            "Description" => {
                let set = |slot: &mut Option<String>, v: Option<String>| {
                    if slot.is_none() {
                        *slot = v.filter(|s| !s.trim().is_empty());
                    }
                };
                set(&mut info.creator_tool, prop(e, "CreatorTool"));
                set(&mut info.create_date, prop(e, "CreateDate"));
                set(&mut info.modify_date, prop(e, "ModifyDate"));
                set(&mut info.title, prop(e, "title"));
                if info.page_count.is_none() {
                    info.page_count = prop(e, "NPages").and_then(|v| v.trim().parse().ok());
                }
            }
            "li" => {
                if let Some(name) = prop(e, "fontName") {
                    info.fonts.push(XmpFont {
                        name,
                        family: prop(e, "fontFamily"),
                        face: prop(e, "fontFace"),
                        font_type: prop(e, "fontType"),
                    });
                } else if let Some(name) = prop(e, "swatchName") {
                    info.swatches.push(name);
                } else if let Some(img) = prop(e, "image") {
                    if let Some(data) = base64_decode(&img) {
                        info.thumbnails.push(Thumbnail {
                            format: prop(e, "format").unwrap_or_default(),
                            width: prop(e, "width").and_then(|v| v.parse().ok()),
                            height: prop(e, "height").and_then(|v| v.parse().ok()),
                            data,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    info
}

/// Standard base64, whitespace ignored.
pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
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
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

// -------------------------------------------------------------- conversion

/// Result of INDD→IDML conversion through indd-utils.
#[derive(Debug, Clone)]
pub struct Conversion {
    pub idml: Vec<u8>,
    pub warnings: Vec<String>,
}

/// Convert INDD/INDT bytes to an IDML package with indd-utils.
pub fn convert_to_idml(bytes: &[u8], name: &str) -> Result<Conversion> {
    // indd-utils is young; contain a panic on unexpected input.
    let res = std::panic::catch_unwind(|| indd::convert(bytes, name));
    match res {
        Ok(Ok(c)) => Ok(Conversion {
            idml: c.idml,
            warnings: c.warnings.iter().map(|w| w.message().to_string()).collect(),
        }),
        Ok(Err(e)) => Err(Error::InddConversion(e.to_string())),
        Err(_) => Err(Error::InddConversion("converter panicked".into())),
    }
}

/// Header facts plus the converted IDML model.
pub fn read_indd_bytes(bytes: &[u8], name: &str) -> Result<(InddInfo, Document, Vec<String>)> {
    let info = read_info_bytes(bytes)?;
    let conv = convert_to_idml(bytes, name)?;
    let doc = crate::idml::reader::read_idml_bytes(&conv.idml)?;
    Ok((info, doc, conv.warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        assert_eq!(base64_decode("aGVs\nbG8=").as_deref(), Some(&b"hello"[..]));
    }

    #[test]
    fn header_rejects_short_and_foreign() {
        assert!(matches!(parse_header(b"abc"), Err(Error::TruncatedIndd { .. })));
        assert!(matches!(parse_header(&[0u8; 64]), Err(Error::NotIndd(_))));
        let mut h = SIGNATURE.to_vec();
        h.extend_from_slice(b"DOCUMENT");
        h.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0]);
        let parsed = parse_header(&h).expect("header");
        assert_eq!(parsed.endianness, Endianness::Big);
        assert_eq!(parsed.version, Version { major: 3, minor: 0 });
    }
}
