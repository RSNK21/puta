//! Native `.puta` file format: a zip archive containing
//!
//! * `publication.json` — the [`Publication`] as pretty-printed JSON,
//! * `images/<id>` — bytes of each [`crate::document::ImageAsset`],
//! * `fonts/<file_name>` — bytes of each [`crate::document::FontAsset`] (optional).

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::document::{Publication, FORMAT_VERSION};

/// Name of the JSON entry inside the archive.
pub const PUBLICATION_ENTRY: &str = "publication.json";
/// Upper bound on any single decompressed entry (guards against zip bombs).
pub const MAX_ENTRY_BYTES: u64 = 1 << 30;

/// Errors reading or writing `.puta` files.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// Filesystem error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Corrupt or unsupported zip container.
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// Invalid `publication.json`.
    #[error("invalid publication.json: {0}")]
    Json(#[from] serde_json::Error),
    /// The archive has no `publication.json`.
    #[error("not a .puta file: missing publication.json")]
    MissingPublication,
    /// Written by a newer version of Puta.
    #[error("unsupported format version {0} (this build reads up to {FORMAT_VERSION})")]
    UnsupportedVersion(u32),
    /// An entry exceeds [`MAX_ENTRY_BYTES`].
    #[error("archive entry {0} is too large")]
    EntryTooLarge(String),
    /// A referenced image or font file is missing from the archive.
    #[error("archive entry {0} is missing")]
    MissingEntry(String),
    /// An embedded font file name is not a plain file name.
    #[error("invalid embedded font file name {0:?}")]
    InvalidFontName(String),
}

fn valid_font_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// Writes the publication as a `.puta` archive to any seekable writer.
pub fn write_to<W: Write + Seek>(publication: &Publication, writer: W) -> Result<W, FileError> {
    let mut zip = ZipWriter::new(writer);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(PUBLICATION_ENTRY, opts)?;
    serde_json::to_writer_pretty(&mut zip, publication)?;
    // Image data is typically already compressed.
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for img in &publication.images {
        zip.start_file(format!("images/{}", img.id), stored)?;
        zip.write_all(&img.data)?;
    }
    for font in &publication.embedded_fonts {
        if !valid_font_name(&font.file_name) {
            return Err(FileError::InvalidFontName(font.file_name.clone()));
        }
        zip.start_file(format!("fonts/{}", font.file_name), opts)?;
        zip.write_all(&font.data)?;
    }
    Ok(zip.finish()?)
}

fn read_entry<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Result<Vec<u8>, FileError> {
    let entry = match zip.by_name(name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => {
            return Err(FileError::MissingEntry(name.to_string()))
        }
        Err(e) => return Err(e.into()),
    };
    if entry.size() > MAX_ENTRY_BYTES {
        return Err(FileError::EntryTooLarge(name.to_string()));
    }
    let mut buf = Vec::new();
    // `take` also bounds entries whose header under-reports their size.
    entry.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_ENTRY_BYTES {
        return Err(FileError::EntryTooLarge(name.to_string()));
    }
    Ok(buf)
}

/// Reads a `.puta` archive from any seekable reader.
pub fn read_from<R: Read + Seek>(reader: R) -> Result<Publication, FileError> {
    let mut zip = ZipArchive::new(reader)?;
    let json = match read_entry(&mut zip, PUBLICATION_ENTRY) {
        Err(FileError::MissingEntry(_)) => return Err(FileError::MissingPublication),
        other => other?,
    };
    let version = serde_json::from_slice::<serde_json::Value>(&json)?
        .get("format_version")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if version > u64::from(FORMAT_VERSION) {
        return Err(FileError::UnsupportedVersion(
            u32::try_from(version).unwrap_or(u32::MAX),
        ));
    }
    let mut publication: Publication = serde_json::from_slice(&json)?;
    for img in &mut publication.images {
        img.data = read_entry(&mut zip, &format!("images/{}", img.id))?;
    }
    for font in &mut publication.embedded_fonts {
        if !valid_font_name(&font.file_name) {
            return Err(FileError::InvalidFontName(font.file_name.clone()));
        }
        font.data = read_entry(&mut zip, &format!("fonts/{}", font.file_name))?;
    }
    Ok(publication)
}

impl Publication {
    /// Saves as a `.puta` file.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), FileError> {
        let file = File::create(path)?;
        write_to(self, BufWriter::new(file))?
            .into_inner()
            .map_err(|e| FileError::Io(e.into_error()))?
            .sync_all()?;
        Ok(())
    }

    /// Loads a `.puta` file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, FileError> {
        read_from(BufReader::new(File::open(path)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::*;
    use std::io::Cursor;

    fn sample() -> Publication {
        let mut p = Publication::new(PageSetup::from_page_size(
            crate::page_sizes::by_id("demy-8").unwrap(),
            Orientation::Tall,
        ));
        p.title = "नमस्ते Round trip".into();
        p.metadata.source_format = Some("PageMaker".into());
        p.metadata.source_version = Some("6.5".into());
        let page = p.add_page();
        let font = p.intern_font("Shree-Dev-0714", "Regular");
        p.fonts[0].legacy_encoding = Some("shree-dev-0714".into());
        p.fonts[0].embedded_file = Some("shree.ttf".into());
        p.embedded_fonts.push(FontAsset {
            file_name: "shree.ttf".into(),
            data: vec![0, 1, 0, 0, 42],
        });
        let story = p.add_story("पहला अनुच्छेद\nSecond paragraph");
        p.story_mut(story)
            .unwrap()
            .set_char_overrides(
                0..9,
                &CharAttrs {
                    font: Some(Some(font)),
                    legacy_font: Some(Some("Shree-Dev-0714".into())),
                    tracking: Some(Tracking::Custom(-25.0)),
                    ..Default::default()
                },
            )
            .unwrap();
        let tb = Item::new(
            ItemId(0),
            Publication::DEFAULT_LAYER,
            ItemKind::TextBlock(TextBlock::new(story)),
            Rect::new(54.0, 54.0, 297.0, 500.0),
        );
        p.add_item(page, tb).unwrap();
        let img_id: ImageId = p.alloc_id();
        p.images.push(ImageAsset {
            id: img_id,
            name: "logo.tif".into(),
            media_type: "image/tiff".into(),
            data: (0..=255).collect(),
        });
        let mut frame = Item::new(
            ItemId(0),
            Publication::DEFAULT_LAYER,
            ItemKind::Frame(FrameItem {
                shape: FrameShape::Ellipse,
                content: Some(FrameContent::Image(ImageRef {
                    image: Some(img_id),
                    link: Some("C:\\art\\logo.tif".into()),
                    format: "tiff".into(),
                    pixel_width: 16,
                    pixel_height: 16,
                    content_bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
                })),
                stroke: Stroke {
                    style: StrokeStyle::Custom(vec![3.0, 2.0]),
                    ..Default::default()
                },
                fill: Fill::default(),
            }),
            Rect::new(10.0, 10.0, 80.0, 80.0),
        );
        frame.transform.rotation_deg = 15.0;
        frame.wrap = Wrap {
            mode: WrapMode::Custom(vec![Point::new(0.0, 0.0), Point::new(5.0, 9.0)]),
            standoff: Insets::uniform(6.0),
            flow: WrapFlow::JumpOver,
        };
        p.add_item(page, frame).unwrap();
        p
    }

    #[test]
    fn round_trip_in_memory() {
        let p = sample();
        let buf = write_to(&p, Cursor::new(Vec::new())).unwrap().into_inner();
        let q = read_from(Cursor::new(buf)).unwrap();
        assert_eq!(p, q);
        assert_eq!(q.images[0].data.len(), 256);
    }

    #[test]
    fn round_trip_on_disk() {
        let p = sample();
        let path = std::env::temp_dir().join(format!("puta-core-test-{}.puta", std::process::id()));
        p.save(&path).unwrap();
        let q = Publication::load(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(p, q);
        assert_eq!(q.setup.page_size_id.as_deref(), Some("demy-8"));
    }

    #[test]
    fn rejects_bad_archives() {
        assert!(matches!(
            read_from(Cursor::new(b"not a zip".to_vec())),
            Err(FileError::Zip(_))
        ));
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("other.txt", SimpleFileOptions::default())
            .unwrap();
        let buf = zip.finish().unwrap().into_inner();
        assert!(matches!(
            read_from(Cursor::new(buf)),
            Err(FileError::MissingPublication)
        ));
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(PUBLICATION_ENTRY, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"format_version": 99}"#).unwrap();
        let buf = zip.finish().unwrap().into_inner();
        assert!(matches!(
            read_from(Cursor::new(buf)),
            Err(FileError::UnsupportedVersion(99))
        ));
        let mut p = sample();
        p.embedded_fonts[0].file_name = "../evil".into();
        assert!(matches!(
            write_to(&p, Cursor::new(Vec::new())),
            Err(FileError::InvalidFontName(_))
        ));
    }
}
