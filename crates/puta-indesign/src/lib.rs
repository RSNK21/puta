//! puta-indesign: pure-Rust Adobe InDesign file support.
//!
//! - IDML: lossless read and write through a typed model ([`idml`]).
//! - INDD/INDT: header, XMP metadata, fonts, swatches and thumbnail, plus
//!   best-effort full conversion to IDML via `indd-utils` ([`indd`]).
//! - INX: detection and best-effort parsing ([`inx`]).
//!
//! The model is crate-local; mapping to `puta_core::Publication` is a
//! follow-up.

pub mod attrs;
pub mod error;
pub mod idml;
pub mod indd;
pub mod inx;
pub mod xml;

use std::path::Path;

pub use error::{IndesignError, Result};
pub use idml::model;
pub use idml::IdmlDocument;
pub use indd::{InddOptions, IndesignDocument};
pub use inx::InxDocument;

/// Kind of an InDesign-family file, from its content (extension only to
/// tell INDT from INDD, whose containers are identical).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Idml,
    Indd,
    Indt,
    Inx,
    /// InDesign 1.x/1.5 document (unsupported layout).
    LegacyIndd,
    Unknown,
}

/// Detect the kind of file at `path`.
pub fn probe(path: impl AsRef<Path>) -> Result<FileKind> {
    let path = path.as_ref();
    let mut head = vec![0u8; 4096];
    let n = {
        use std::io::Read;
        let mut f = std::fs::File::open(path)?;
        let mut total = 0;
        loop {
            let k = f.read(&mut head[total..])?;
            if k == 0 {
                break;
            }
            total += k;
            if total == head.len() {
                break;
            }
        }
        total
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    Ok(probe_bytes(&head[..n], ext.as_deref()))
}

/// Detect from the first bytes (at least 128 recommended) and an optional
/// lowercase extension.
pub fn probe_bytes(head: &[u8], ext: Option<&str>) -> FileKind {
    if indd::header::is_indd(head) {
        return if ext == Some("indt") {
            FileKind::Indt
        } else {
            FileKind::Indd
        };
    }
    if head.len() >= 0x64 && &head[0x5C..0x64] == b"DOCUMENT" {
        return FileKind::LegacyIndd;
    }
    if head.starts_with(b"PK\x03\x04") {
        // The first entry is `mimetype`, stored: name at 30, data after it.
        let name_len = u16::from_le_bytes([
            head.get(26).copied().unwrap_or(0),
            head.get(27).copied().unwrap_or(0),
        ]) as usize;
        let extra_len = u16::from_le_bytes([
            head.get(28).copied().unwrap_or(0),
            head.get(29).copied().unwrap_or(0),
        ]) as usize;
        let name = head.get(30..30 + name_len);
        let data_start = 30 + name_len + extra_len;
        let mime = head.get(data_start..data_start + idml::package::MIMETYPE.len());
        if name == Some(b"mimetype") && mime == Some(idml::package::MIMETYPE.as_bytes()) {
            return FileKind::Idml;
        }
        return if ext == Some("idml") {
            FileKind::Idml
        } else {
            FileKind::Unknown
        };
    }
    if inx::is_inx(head) {
        return FileKind::Inx;
    }
    FileKind::Unknown
}

/// Read an IDML package.
pub fn read_idml(path: impl AsRef<Path>) -> Result<IdmlDocument> {
    idml::read_idml_bytes(&std::fs::read(path)?)
}

/// Write an IDML package.
pub fn write_idml(doc: &IdmlDocument, path: impl AsRef<Path>) -> Result<()> {
    std::fs::write(path, idml::write_idml_bytes(doc)?)?;
    Ok(())
}

/// Read an INDD/INDT file with default options (conversion on when the
/// `indd-convert` feature is enabled).
pub fn read_indd(path: impl AsRef<Path>) -> Result<IndesignDocument> {
    read_indd_with(path, InddOptions::default())
}

pub fn read_indd_with(path: impl AsRef<Path>, opts: InddOptions) -> Result<IndesignDocument> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    indd::read_indd_bytes(&bytes, &name, opts)
}

/// Read an INX file.
pub fn read_inx(path: impl AsRef<Path>) -> Result<InxDocument> {
    inx::read_inx_bytes(&std::fs::read(path)?)
}
