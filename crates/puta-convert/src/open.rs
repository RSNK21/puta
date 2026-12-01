//! Format probing and "open anything".

use std::io::Read;
use std::path::Path;

use puta_core::Publication;
use puta_text::FontSystem;

use crate::error::{ConvertError, Result};
use crate::smart_open::{smart_open, survey, SmartOpenOptions, SmartOpenReport};

/// Recognised input formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFormat {
    /// Native `.puta`.
    Puta,
    /// PageMaker publication or template (PM4–7).
    PageMaker,
    /// InDesign Markup Language package.
    Idml,
    /// InDesign document or template.
    Indd,
    /// InDesign Interchange (CS2/CS3).
    Inx,
    /// Word document.
    Docx,
    /// Rich Text Format.
    Rtf,
    /// PageMaker Tagged Text.
    TaggedText,
    /// Plain text.
    Text,
}

impl InputFormat {
    /// Short display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Puta => "Puta",
            Self::PageMaker => "PageMaker",
            Self::Idml => "IDML",
            Self::Indd => "InDesign",
            Self::Inx => "INX",
            Self::Docx => "DOCX",
            Self::Rtf => "RTF",
            Self::TaggedText => "Tagged Text",
            Self::Text => "Text",
        }
    }
}

const PM_EXTS: &[&str] = &[
    "pmd", "pm7", "p65", "t65", "pmt", "pm6", "pt6", "pm5", "pt5", "pm4", "pt4",
];

fn zip_has(data: &[u8], name: &str) -> bool {
    // Local file headers carry the entry name; the `mimetype` entry of IDML
    // and `publication.json` of .puta files sit near the start.
    data.windows(name.len())
        .take(1 << 16)
        .any(|w| w == name.as_bytes())
}

/// Detects the format of a file from its content, using the extension only to
/// break ties.
pub fn probe(path: impl AsRef<Path>) -> Result<InputFormat> {
    let path = path.as_ref();
    let mut head = Vec::with_capacity(1 << 16);
    std::fs::File::open(path)?
        .take(1 << 16)
        .read_to_end(&mut head)?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    if head.starts_with(b"PK\x03\x04") {
        if zip_has(&head, "application/vnd.adobe.indesign-idml-package") || ext == "idml" {
            return Ok(InputFormat::Idml);
        }
        if zip_has(&head, puta_core::file::PUBLICATION_ENTRY) || ext == "puta" {
            return Ok(InputFormat::Puta);
        }
        return match puta_office::probe(path)? {
            puta_office::SourceFormat::Docx => Ok(InputFormat::Docx),
            other => Err(ConvertError::Unsupported(format!(
                "ZIP archive ({other:?})"
            ))),
        };
    }
    match puta_indesign::probe_bytes(&head, Some(&ext)) {
        puta_indesign::FileKind::Indd | puta_indesign::FileKind::Indt => {
            return Ok(InputFormat::Indd)
        }
        puta_indesign::FileKind::Inx => return Ok(InputFormat::Inx),
        puta_indesign::FileKind::LegacyIndd => {
            return Err(ConvertError::Unsupported(
                "InDesign 1.x documents are not supported".into(),
            ))
        }
        puta_indesign::FileKind::Idml | puta_indesign::FileKind::Unknown => {}
    }
    if puta_pagemaker::cfb::is_cfb(&head) {
        let data = std::fs::read(path)?;
        return match puta_pagemaker::payload(&data) {
            Ok(_) => Ok(InputFormat::PageMaker),
            Err(_) => Err(ConvertError::Unsupported(
                "OLE compound file without a PageMaker stream (legacy Word .doc?)".into(),
            )),
        };
    }
    if PM_EXTS.contains(&ext.as_str()) {
        return Ok(InputFormat::PageMaker);
    }
    if ext == "inx" {
        return Ok(InputFormat::Inx);
    }
    match puta_office::probe(path)? {
        puta_office::SourceFormat::Docx => Ok(InputFormat::Docx),
        puta_office::SourceFormat::Rtf => Ok(InputFormat::Rtf),
        puta_office::SourceFormat::TaggedText => Ok(InputFormat::TaggedText),
        puta_office::SourceFormat::PlainText => Ok(InputFormat::Text),
    }
}

/// Reads any supported file into a publication without legacy conversion or
/// placing text (office text stays an unplaced story).
pub fn read_raw(path: impl AsRef<Path>) -> Result<(Publication, InputFormat)> {
    let path = path.as_ref();
    let fmt = probe(path)?;
    let p = match fmt {
        InputFormat::Puta => Publication::load(path)?,
        InputFormat::PageMaker => crate::pagemaker::read_pagemaker(path)?,
        InputFormat::Idml => crate::indesign::read_idml(path)?,
        InputFormat::Indd => crate::indesign::read_indd(path)?,
        InputFormat::Inx => crate::indesign::read_inx(path)?,
        InputFormat::Docx | InputFormat::Rtf | InputFormat::TaggedText | InputFormat::Text => {
            crate::office::read_office(path)?
        }
    };
    Ok((p, fmt))
}

/// A font system with the installed fonts plus any in `PUTA_FONTS_DIR`.
pub fn default_fonts() -> FontSystem {
    let mut f = FontSystem::with_system_fonts();
    if let Some(dir) = std::env::var_os("PUTA_FONTS_DIR") {
        f.load_fonts_dir(dir);
    }
    f
}

/// Opens any supported file: reads it, converts legacy-font text to Unicode
/// ([`smart_open`]) and autoflows unplaced text onto pages. `.puta` files are
/// only surveyed, not converted.
pub fn open_with(
    path: impl AsRef<Path>,
    opts: &SmartOpenOptions,
    fonts: &FontSystem,
) -> Result<(Publication, SmartOpenReport)> {
    let (mut p, fmt) = read_raw(path)?;
    if fmt == InputFormat::Puta {
        let r = survey(&p, Some(fonts));
        return Ok((p, r));
    }
    let report = smart_open(&mut p, opts, Some(fonts));
    crate::layout::place_unplaced_stories(&mut p, fonts)?;
    p.validate()?;
    Ok((p, report))
}

/// [`open_with`] using default smart-open options and the system fonts.
pub fn open_any(path: impl AsRef<Path>) -> Result<(Publication, SmartOpenReport)> {
    open_with(path, &SmartOpenOptions::default(), &default_fonts())
}
