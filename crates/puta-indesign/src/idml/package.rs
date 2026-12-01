//! ZIP container handling for IDML packages.

use crate::error::{IndesignError, Result};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

pub const MIMETYPE: &str = "application/vnd.adobe.indesign-idml-package";

/// Upper bound on the uncompressed size of one entry (guards against ZIP
/// bombs in untrusted files).
const MAX_ENTRY: u64 = 1 << 30;

/// Raw package entries in archive order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawPackage {
    pub entries: Vec<(String, Vec<u8>)>,
}

impl RawPackage {
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| d.as_slice())
    }
}

pub fn read_zip(bytes: &[u8]) -> Result<RawPackage> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name()?.into_owned();
        let mut data = Vec::new();
        f.take(MAX_ENTRY + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_ENTRY {
            return Err(IndesignError::NotIdml(format!("entry {name} is too large")));
        }
        entries.push((name, data));
    }
    Ok(RawPackage { entries })
}

/// Write a package. `mimetype` is always written first and stored
/// uncompressed, as the IDML specification requires; everything else is
/// deflated.
pub fn write_zip(pkg: &RawPackage) -> Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mime = pkg.get("mimetype").unwrap_or(MIMETYPE.as_bytes());
    zip.start_file("mimetype", stored)?;
    zip.write_all(mime)?;
    for (name, data) in &pkg.entries {
        if name == "mimetype" {
            continue;
        }
        zip.start_file(name.as_str(), deflated)?;
        zip.write_all(data)?;
    }
    Ok(zip.finish()?.into_inner())
}
