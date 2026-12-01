//! INDD/INDT container header.
//!
//! Layout (verified on the fixtures): two 4096-byte master pages at the
//! start, each beginning with a 16-byte GUID and `DOCUMENT`; byte 0x18 is
//! the object-data byte order (1 = little, 2 = big); the version is two
//! u32 in that byte order at 0x1D (major) and 0x21 (minor). The active
//! master page is the one with the higher u64 sequence number at 0x108; the
//! u32 at 0x118 is the number of database pages (including the master
//! pages). Master-page counters are little-endian in every observed file,
//! big-endian documents included. After the database pages comes the
//! contiguous object stream holding the XMP packet.

use crate::error::{IndesignError, Result};
use byteorder::{BigEndian, ByteOrder, LittleEndian};

pub const GUID: [u8; 16] = [
    0x06, 0x06, 0xED, 0xF5, 0xD8, 0x1D, 0x46, 0xE5, 0xBD, 0x31, 0xEF, 0xE7, 0xFE, 0x74, 0xB7, 0x1D,
];
pub const PAGE_SIZE: usize = 4096;
const CONTIG_HEADER: [u8; 16] = [
    0xDE, 0x39, 0x39, 0x79, 0x51, 0x88, 0x4B, 0x6C, 0x8E, 0x63, 0xEE, 0xF8, 0xAE, 0xE0, 0xDD, 0x38,
];
const CONTIG_TRAILER: [u8; 16] = [
    0xFD, 0xCE, 0xDB, 0x70, 0xF7, 0x86, 0x4B, 0x4F, 0xA4, 0xD3, 0xC7, 0x28, 0xB3, 0x41, 0x71, 0x31,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endianness {
    Little,
    Big,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InddHeader {
    pub version_major: u32,
    pub version_minor: u32,
    pub endianness: Endianness,
    /// Index (0 or 1) of the active master page.
    pub master_page: usize,
    pub sequence: u64,
    /// Database pages, including the two master pages.
    pub database_pages: u32,
    pub file_size: usize,
}

impl InddHeader {
    pub fn version_string(&self) -> String {
        format!("{}.{}", self.version_major, self.version_minor)
    }
}

/// An object from the contiguous object stream.
#[derive(Debug, Clone, PartialEq)]
pub struct ContigObject {
    pub uid: u32,
    pub class_id: u32,
    pub data: Vec<u8>,
}

fn u32_at(b: &[u8], off: usize, e: Endianness) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(match e {
        Endianness::Little => LittleEndian::read_u32(s),
        Endianness::Big => BigEndian::read_u32(s),
    })
}

fn u64_le_at(b: &[u8], off: usize) -> Option<u64> {
    Some(LittleEndian::read_u64(b.get(off..off + 8)?))
}

fn master_ok(p: &[u8]) -> bool {
    p.len() >= 0x120 && p[..16] == GUID && &p[16..24] == b"DOCUMENT"
}

/// Quick signature check.
pub fn is_indd(bytes: &[u8]) -> bool {
    bytes.len() >= 24 && bytes[..16] == GUID && &bytes[16..24] == b"DOCUMENT"
}

pub fn read_header(bytes: &[u8]) -> Result<InddHeader> {
    if bytes.len() >= 0x64 && &bytes[0x5C..0x64] == b"DOCUMENT" && !is_indd(bytes) {
        return Err(IndesignError::UnsupportedIndd(
            "InDesign 1.x/1.5 container layout".into(),
        ));
    }
    if !is_indd(bytes) {
        return Err(IndesignError::NotIndd("missing INDD signature".into()));
    }
    let m0 = &bytes[..bytes.len().min(PAGE_SIZE)];
    if !master_ok(m0) {
        return Err(IndesignError::Truncated("first master page".into()));
    }
    let m1 = bytes.get(PAGE_SIZE..2 * PAGE_SIZE).filter(|p| master_ok(p));
    let seq0 = u64_le_at(m0, 0x108).unwrap_or(0);
    let (idx, page, sequence) = match m1 {
        Some(p) if u64_le_at(p, 0x108).unwrap_or(0) > seq0 => {
            (1, p, u64_le_at(p, 0x108).unwrap_or(0))
        }
        _ => (0, m0, seq0),
    };
    let endianness = match page[0x18] {
        1 => Endianness::Little,
        2 => Endianness::Big,
        b => {
            return Err(IndesignError::UnsupportedIndd(format!(
                "unknown byte-order flag {b:#x}"
            )))
        }
    };
    let trunc = || IndesignError::Truncated("master page".into());
    Ok(InddHeader {
        version_major: u32_at(page, 0x1D, endianness).ok_or_else(trunc)?,
        version_minor: u32_at(page, 0x21, endianness).ok_or_else(trunc)?,
        endianness,
        master_page: idx,
        sequence,
        database_pages: u32_at(page, 0x118, Endianness::Little).ok_or_else(trunc)?,
        file_size: bytes.len(),
    })
}

/// Objects of the contiguous object stream following the database pages.
pub fn contiguous_objects(bytes: &[u8], h: &InddHeader) -> Vec<ContigObject> {
    let mut out = Vec::new();
    let mut off = (h.database_pages as usize).saturating_mul(PAGE_SIZE);
    while let Some(hdr) = bytes.get(off..off + 32) {
        if hdr[..16] != CONTIG_HEADER {
            break;
        }
        let (Some(uid), Some(class_id), Some(len)) = (
            u32_at(hdr, 16, Endianness::Little),
            u32_at(hdr, 20, Endianness::Little),
            u32_at(hdr, 24, Endianness::Little),
        ) else {
            break;
        };
        let start = off + 32;
        let Some(data) = bytes.get(start..start.saturating_add(len as usize)) else {
            log::warn!("contiguous object at {off:#x} runs past end of file");
            break;
        };
        out.push(ContigObject {
            uid,
            class_id,
            data: data.to_vec(),
        });
        off = start + len as usize;
        match bytes.get(off..off + 16) {
            Some(t) if t == CONTIG_TRAILER => off += 32,
            _ => break,
        }
    }
    out
}

/// The XMP packet: a contiguous object whose data is a u32 length (object
/// byte order) followed by `<?xpacket`.
pub fn xmp_packet(bytes: &[u8], h: &InddHeader) -> Option<Vec<u8>> {
    contiguous_objects(bytes, h).into_iter().find_map(|o| {
        let len = u32_at(&o.data, 0, h.endianness)? as usize;
        let body = o.data.get(4..)?;
        if !body.starts_with(b"<?xpacket") {
            return None;
        }
        Some(body[..len.min(body.len())].to_vec())
    })
}
