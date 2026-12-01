//! INDD / INDT (InDesign native documents): header and XMP reader, plus
//! best-effort full conversion to IDML through the `indd-utils` crate
//! (feature `indd-convert`, on by default).

pub mod header;
pub mod xmp;

use crate::error::{IndesignError, Result};
use crate::idml::IdmlDocument;
pub use header::{ContigObject, Endianness, InddHeader};
pub use xmp::{Thumbnail, XmpFont, XmpMetadata, XmpSwatch};

/// Everything readable from an INDD/INDT file.
#[derive(Debug, Clone, PartialEq)]
pub struct IndesignDocument {
    pub header: InddHeader,
    /// True for templates (`.indt`; the container is identical, so this
    /// comes from the file name or the converted designmap).
    pub is_template: bool,
    /// Raw XMP packet.
    pub xmp_packet: Option<Vec<u8>>,
    pub metadata: XmpMetadata,
    /// Document pages: from the converted IDML, else `xmpTPg:NPages`.
    pub page_count: Option<usize>,
    /// Page size in points from the converted IDML.
    pub page_size: Option<(f64, f64)>,
    /// Full document converted to IDML, when conversion succeeded.
    pub idml: Option<IdmlDocument>,
    /// The converter's IDML package bytes.
    pub idml_bytes: Option<Vec<u8>>,
    pub conversion_warnings: Vec<String>,
    /// Why conversion was not available or failed.
    pub conversion_error: Option<String>,
}

impl IndesignDocument {
    /// The first thumbnail in the XMP packet.
    pub fn thumbnail(&self) -> Option<&Thumbnail> {
        self.metadata.thumbnails.iter().find(|t| !t.data.is_empty())
    }
    pub fn fonts(&self) -> &[XmpFont] {
        &self.metadata.fonts
    }
    pub fn swatches(&self) -> &[XmpSwatch] {
        &self.metadata.swatches
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InddOptions {
    /// Run the full INDD→IDML conversion.
    pub convert: bool,
}

// Not derivable in general: the default depends on the enabled feature.
#[allow(clippy::derivable_impls)]
impl Default for InddOptions {
    fn default() -> Self {
        InddOptions {
            convert: cfg!(feature = "indd-convert"),
        }
    }
}

/// Read header, XMP and (if enabled) the converted IDML.
pub fn read_indd_bytes(bytes: &[u8], name: &str, opts: InddOptions) -> Result<IndesignDocument> {
    let header = header::read_header(bytes)?;
    let xmp_packet = header::xmp_packet(bytes, &header);
    let metadata = match &xmp_packet {
        Some(p) => xmp::parse_xmp(p).unwrap_or_else(|e| {
            log::warn!("{name}: unreadable XMP packet: {e}");
            XmpMetadata::default()
        }),
        None => XmpMetadata::default(),
    };
    let mut doc = IndesignDocument {
        is_template: name.to_ascii_lowercase().ends_with(".indt"),
        page_count: metadata.page_count.map(|n| n as usize),
        header,
        xmp_packet,
        metadata,
        page_size: None,
        idml: None,
        idml_bytes: None,
        conversion_warnings: Vec::new(),
        conversion_error: None,
    };
    if opts.convert {
        match convert(bytes, name) {
            Ok((idml_bytes, warnings)) => {
                doc.conversion_warnings = warnings;
                match crate::idml::read_idml_bytes(&idml_bytes) {
                    Ok(idml) => {
                        doc.page_count = Some(idml.page_count());
                        doc.page_size = idml.pages().first().and_then(|p| p.size()).or_else(|| {
                            let d = idml.document_preference()?;
                            Some((d.page_width?, d.page_height?))
                        });
                        if idml.designmap.aid_type().as_deref() == Some("template") {
                            doc.is_template = true;
                        }
                        doc.idml = Some(idml);
                    }
                    Err(e) => {
                        doc.conversion_error = Some(format!("converted IDML unreadable: {e}"))
                    }
                }
                doc.idml_bytes = Some(idml_bytes);
            }
            Err(e) => doc.conversion_error = Some(e.to_string()),
        }
    } else {
        doc.conversion_error = Some("conversion not requested".into());
    }
    Ok(doc)
}

/// Convert INDD/INDT bytes to IDML package bytes plus warnings.
#[cfg(feature = "indd-convert")]
pub fn convert(bytes: &[u8], name: &str) -> Result<(Vec<u8>, Vec<String>)> {
    // indd-utils promises errors rather than panics on malformed input;
    // contain a panic anyway so one bad file cannot abort the caller.
    let r = std::panic::catch_unwind(|| indd::convert(bytes, name))
        .map_err(|_| IndesignError::Conversion("converter panicked".into()))?;
    let c = r.map_err(|e| IndesignError::Conversion(e.to_string()))?;
    Ok((c.idml, c.warnings.iter().map(|w| w.to_string()).collect()))
}

#[cfg(not(feature = "indd-convert"))]
pub fn convert(_bytes: &[u8], _name: &str) -> Result<(Vec<u8>, Vec<String>)> {
    Err(IndesignError::Conversion(
        "built without the indd-convert feature".into(),
    ))
}
