//! Payload header: byte order, version and record-table location.

use crate::bytes::{ByteOrder, Rd};
use crate::error::{PmError, Result};

/// PageMaker file-format generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PmVersion {
    /// Aldus PageMaker 3 (no versioned header; text recovery only).
    Pm3,
    /// Aldus PageMaker 4.x (flat file).
    Pm4,
    /// Aldus PageMaker 5.0 (flat file).
    Pm5,
    /// Adobe PageMaker 6.0 (compound file).
    Pm6,
    /// Adobe PageMaker 6.5 or 7.0; the two cannot be told apart.
    Pm65,
}

impl PmVersion {
    pub fn label(&self) -> &'static str {
        match self {
            PmVersion::Pm3 => "PageMaker 3",
            PmVersion::Pm4 => "PageMaker 4",
            PmVersion::Pm5 => "PageMaker 5",
            PmVersion::Pm6 => "PageMaker 6.0",
            PmVersion::Pm65 => "PageMaker 6.5/7.0",
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x2A => Some(Self::Pm4),
            0x2F => Some(Self::Pm5),
            0x32 => Some(Self::Pm6),
            0x33 => Some(Self::Pm65),
            _ => None,
        }
    }

    fn from_word(w: u16) -> Option<Self> {
        match w {
            0x0400..=0x04FF => Some(Self::Pm4),
            0x0500..=0x05FF => Some(Self::Pm5),
            0x0600..=0x0631 => Some(Self::Pm6),
            0x0632..=0x07FF => Some(Self::Pm65),
            _ => None,
        }
    }
}

/// Decoded payload header.
#[derive(Debug, Clone)]
pub struct Header {
    pub byte_order: ByteOrder,
    /// `None` when neither the version byte nor the version word is recognised.
    pub version: Option<PmVersion>,
    pub version_byte: u8,
    /// Version word at 0x6E, read in payload byte order (0x0632 = 6.5/7.0).
    pub version_word: u16,
    /// `MP` (Windows) or `PM` (Mac) at 0x6C, if present.
    pub platform_marker: Option<[u8; 2]>,
    pub toc_count: u16,
    pub toc_offset: u32,
    /// Detection notes, e.g. version byte/word disagreement.
    pub notes: Vec<String>,
}

/// True if this looks like a PM3 payload (marker two bytes in, no version).
pub fn looks_like_pm3(p: &[u8]) -> bool {
    p.len() > 4 && p[0] == 0 && p[1] == 0 && p[2..4] == [0xFF, 0x99]
}

pub fn parse(p: &[u8]) -> Result<Header> {
    let byte_order = match p.get(6..8) {
        Some([0xFF, 0x99]) => ByteOrder::Little,
        Some([0x99, 0xFF]) => ByteOrder::Big,
        Some(m) => {
            return Err(PmError::NotPageMaker(format!(
                "endianness marker {:02X} {:02X} at offset 6",
                m[0], m[1]
            )))
        }
        None => return Err(PmError::NotPageMaker("file too short".into())),
    };
    if p.len() < 0x34 {
        return Err(PmError::Truncated {
            what: "payload header",
            offset: p.len(),
        });
    }
    let r = Rd::new(p, byte_order);
    let version_byte = r.u8(0x2A);
    let version_word = r.u16(0x6E);
    let platform_marker = p
        .get(0x6C..0x6E)
        .and_then(|m| <[u8; 2]>::try_from(m).ok())
        .filter(|m| m == b"MP" || m == b"PM");
    let mut notes = Vec::new();
    let by_byte = PmVersion::from_byte(version_byte);
    let by_word = platform_marker.and_then(|_| PmVersion::from_word(version_word));
    let version = match (by_byte, by_word) {
        (Some(a), Some(b)) if a != b => {
            notes.push(format!(
                "version byte {version_byte:#04x} says {} but version word {version_word:#06x} says {}; using the byte",
                a.label(),
                b.label()
            ));
            Some(a)
        }
        (Some(a), _) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    Ok(Header {
        byte_order,
        version,
        version_byte,
        version_word,
        platform_marker,
        toc_count: r.u16(0x2E),
        toc_offset: r.u32(0x30),
        notes,
    })
}
