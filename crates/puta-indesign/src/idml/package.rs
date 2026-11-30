//! IDML ZIP container: `mimetype` first and stored, then the XML parts.

use std::io::{Cursor, Read, Seek, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Error, Result};

pub const MIMETYPE: &str = "application/vnd.adobe.indesign-idml-package";
pub const CONTAINER_XML: &str = "META-INF/container.xml";

/// Upper bound for one decompressed part, against ZIP bombs.
const MAX_PART: u64 = 1 << 30;

/// One file of the package, in archive order.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub path: String,
    pub data: Vec<u8>,
}

/// The raw files of an IDML package (excluding `mimetype`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Package {
    pub parts: Vec<Part>,
}

impl Package {
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.parts
            .iter()
            .find(|p| p.path == path)
            .map(|p| p.data.as_slice())
    }

    /// Read a package. The `mimetype` entry must exist and name IDML.
    pub fn read<R: Read + Seek>(reader: R) -> Result<Package> {
        let mut zip = ZipArchive::new(reader)?;
        let mut parts = Vec::with_capacity(zip.len());
        let mut mimetype = None;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i)?;
            let name = f.name()?.into_owned();
            if name.ends_with('/') {
                continue;
            }
            if f.size() > MAX_PART {
                return Err(Error::InvalidIdml(format!("part {name} is too large")));
            }
            let mut data = Vec::with_capacity(f.size() as usize);
            (&mut f).take(MAX_PART).read_to_end(&mut data)?;
            if name == "mimetype" {
                mimetype = Some(data);
            } else {
                parts.push(Part { path: name, data });
            }
        }
        match mimetype {
            Some(m) if String::from_utf8_lossy(&m).trim() == MIMETYPE => {}
            Some(m) => {
                return Err(Error::NotIdml(format!(
                    "mimetype is {:?}",
                    String::from_utf8_lossy(&m)
                )))
            }
            None => return Err(Error::NotIdml("no mimetype entry".into())),
        }
        Ok(Package { parts })
    }

    pub fn read_bytes(bytes: &[u8]) -> Result<Package> {
        Package::read(Cursor::new(bytes))
    }

    /// Write the package: `mimetype` stored first, the rest deflated.
    pub fn write<W: Write + Seek>(&self, writer: W) -> Result<W> {
        let mut zip = ZipWriter::new(writer);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("mimetype", stored)?;
        zip.write_all(MIMETYPE.as_bytes())?;
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for p in &self.parts {
            zip.start_file(p.path.as_str(), deflated)?;
            zip.write_all(&p.data)?;
        }
        Ok(zip.finish()?)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(self.write(Cursor::new(Vec::new()))?.into_inner())
    }
}

/// The standard `META-INF/container.xml` pointing at `designmap.xml`.
pub fn default_container_xml() -> String {
    concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
        "<container xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\" version=\"1.0\">\n",
        "\t<rootfiles>\n",
        "\t\t<rootfile full-path=\"designmap.xml\" media-type=\"text/xml\"/>\n",
        "\t</rootfiles>\n",
        "</container>"
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mimetype_is_first_and_stored() {
        let pkg = Package {
            parts: vec![Part {
                path: "designmap.xml".into(),
                data: b"<Document/>".to_vec(),
            }],
        };
        let bytes = pkg.to_bytes().expect("write");
        // Local file header: name at 30, data right after the name.
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(&bytes[38..38 + MIMETYPE.len()], MIMETYPE.as_bytes());
        let mut zip = ZipArchive::new(Cursor::new(&bytes)).expect("zip");
        assert_eq!(
            zip.by_index(0).expect("entry").compression(),
            CompressionMethod::Stored
        );
        assert_eq!(Package::read_bytes(&bytes).expect("read"), pkg);
    }
}
