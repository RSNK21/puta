//! puta-indesign: Adobe InDesign files without InDesign.
//!
//! - IDML: lossless read and write ([`read_idml`], [`write_idml`]) through a
//!   typed model ([`idml::Document`]) that keeps unmodelled XML.
//! - INDD/INDT: native header/XMP reader ([`indd::read_info`]) and full
//!   conversion through indd-utils ([`read_indd`]).
//! - INX: detection and best-effort text extraction ([`read_inx`]).

pub mod error;
pub mod idml;
pub mod indd;
pub mod inx;
pub mod xml;

use std::io::Read;
use std::path::Path;

pub use error::{Error, Result};
pub use idml::{read_idml, read_idml_bytes, write_idml, write_idml_bytes, Document, WriteOptions};
pub use indd::{Endianness, InddInfo, Version};
pub use inx::{read_inx, InxDocument};

/// Where an [`IndesignDocument`] came from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Idml,
    Indd {
        version: Version,
        endianness: Endianness,
        /// Header and XMP facts read natively.
        info: Box<InddInfo>,
        /// Converter warnings (features left out).
        warnings: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndesignDocument {
    pub document: Document,
    pub source: Source,
}

/// Read an INDD or INDT file: header facts natively, content through
/// indd-utils' INDD→IDML conversion.
pub fn read_indd(path: impl AsRef<Path>) -> Result<IndesignDocument> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    read_indd_bytes(&bytes, &name)
}

pub fn read_indd_bytes(bytes: &[u8], name: &str) -> Result<IndesignDocument> {
    let (info, document, warnings) = indd::read_indd_bytes(bytes, name)?;
    Ok(IndesignDocument {
        document,
        source: Source::Indd {
            version: info.header.version,
            endianness: info.header.endianness,
            info: Box::new(info),
            warnings,
        },
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Idml,
    /// INDD document (header kind DOCUMENT, not a template by extension).
    Indd,
    /// INDT template: same container as INDD.
    Indt,
    Inx,
    Unknown,
}

/// Identify a file by content (extension only separates INDD from INDT).
pub fn probe(path: impl AsRef<Path>) -> Result<FileKind> {
    let path = path.as_ref();
    let mut head = Vec::with_capacity(4096);
    std::fs::File::open(path)?.take(4096).read_to_end(&mut head)?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    Ok(probe_bytes(&head, &ext))
}

/// `head` is the first bytes of the file (4 KiB is enough).
pub fn probe_bytes(head: &[u8], ext: &str) -> FileKind {
    if indd::is_indd(head) {
        return if ext == "indt" { FileKind::Indt } else { FileKind::Indd };
    }
    // ZIP whose first entry is the stored IDML mimetype.
    if head.starts_with(b"PK\x03\x04") && head.len() > 30 {
        let name_len = u16::from_le_bytes([head[26], head[27]]) as usize;
        let extra_len = u16::from_le_bytes([head[28], head[29]]) as usize;
        let name = head.get(30..30 + name_len);
        let data_start = 30 + name_len + extra_len;
        let mt = idml::package::MIMETYPE.as_bytes();
        if name == Some(b"mimetype".as_slice())
            && head.get(data_start..data_start + mt.len()) == Some(mt)
        {
            return FileKind::Idml;
        }
        return FileKind::Unknown;
    }
    if inx::is_inx(head) {
        return FileKind::Inx;
    }
    FileKind::Unknown
}
