//! puta-office: pure-Rust importers for word-processor text.
//!
//! Supported inputs: DOCX (Office Open XML), RTF, PageMaker Tagged Text
//! (`<PMTags1.0 win>` files) and plain text with encoding detection. Every importer
//! produces an [`ImportedText`]. Runs set in legacy 8-bit Indic fonts keep their original
//! byte codes in [`Run::raw_bytes`] for a later Unicode conversion pass.

mod builder;
mod docx;
mod legacy;
pub mod model;
mod rtf;
mod tagged;
mod txt;
mod xml;

pub use legacy::{is_legacy_font, legacy_byte_for_char};
pub use model::*;

use std::io::Read;
use std::path::Path;

/// Upper bound for a single decompressed DOCX part (zip-bomb guard).
pub(crate) const MAX_PART_SIZE: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum OfficeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP container error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("XML error in {part}: {message}")]
    Xml { part: String, message: String },
    #[error("malformed {format} data: {message}")]
    Malformed {
        format: &'static str,
        message: String,
    },
    #[error("unsupported file: {0}")]
    Unsupported(String),
}

/// Identify the format of the file at `path` from its content.
pub fn probe(path: impl AsRef<Path>) -> Result<SourceFormat, OfficeError> {
    let mut head = Vec::with_capacity(8192);
    std::fs::File::open(path.as_ref())?
        .take(8192)
        .read_to_end(&mut head)?;
    if head.starts_with(b"PK\x03\x04") {
        // Need the central directory to confirm a word-processing package.
        let data = std::fs::read(path.as_ref())?;
        return probe_bytes(&data);
    }
    probe_bytes(&head)
}

/// Identify the format of in-memory data (a prefix suffices except for ZIP packages).
pub fn probe_bytes(data: &[u8]) -> Result<SourceFormat, OfficeError> {
    if data.starts_with(b"PK\x03\x04") {
        let zip = zip::ZipArchive::new(std::io::Cursor::new(data))?;
        let is_docx = zip
            .file_names()
            .any(|n| n.is_ok_and(|n| n == "word/document.xml" || n == "[Content_Types].xml"));
        return if is_docx {
            Ok(SourceFormat::Docx)
        } else {
            Err(OfficeError::Unsupported(
                "ZIP archive is not a Word document".into(),
            ))
        };
    }
    if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Err(OfficeError::Unsupported(
            "OLE compound file (legacy Word .doc or PageMaker publication)".into(),
        ));
    }
    let trimmed = strip_leading_ws(data);
    if trimmed.starts_with(b"{\\rtf") {
        return Ok(SourceFormat::Rtf);
    }
    let (text, _, _) = txt::decode(&data[..data.len().min(4096)]);
    let t = text.trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']);
    if t.len() >= 7 && t[..7].eq_ignore_ascii_case("<pmtags") {
        return Ok(SourceFormat::TaggedText);
    }
    if txt::looks_binary(data) {
        return Err(OfficeError::Unsupported(
            "binary data that is not a known word-processor format".into(),
        ));
    }
    Ok(SourceFormat::PlainText)
}

fn strip_leading_ws(data: &[u8]) -> &[u8] {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let start = data
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(data.len());
    &data[start..]
}

/// Import the file at `path`, detecting its format from the content.
pub fn import(path: impl AsRef<Path>) -> Result<ImportedText, OfficeError> {
    let data = std::fs::read(path.as_ref())?;
    import_bytes(&data)
}

/// Import in-memory data, detecting its format from the content.
pub fn import_bytes(data: &[u8]) -> Result<ImportedText, OfficeError> {
    import_as(data, probe_bytes(data)?)
}

/// Import in-memory data as a specific format (e.g. tagged text without a `<PMTags>` header).
pub fn import_as(data: &[u8], format: SourceFormat) -> Result<ImportedText, OfficeError> {
    match format {
        SourceFormat::Docx => docx::import(data),
        SourceFormat::Rtf => rtf::import(data),
        SourceFormat::TaggedText => Ok(tagged::import(data)),
        SourceFormat::PlainText => Ok(txt::import(data)),
    }
}
