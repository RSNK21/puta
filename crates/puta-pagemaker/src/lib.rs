//! Aldus/Adobe PageMaker publication reader (PM 4 → 7.0, Windows and Mac).
//!
//! ```no_run
//! let doc = puta_pagemaker::read("brochure.pmd")?;
//! for story in &doc.stories {
//!     for run in &story.char_runs {
//!         println!("{} {}pt: {:?}", run.font_name, run.size, run.text);
//!     }
//! }
//! # Ok::<(), puta_pagemaker::PmError>(())
//! ```
//!
//! See `README.md` in this crate for what each version supports.

mod assemble;
pub mod bytes;
pub mod cfb;
mod dump;
pub mod error;
pub mod header;
pub mod model;
pub mod records;
mod recover;
pub mod table;
pub mod text;

pub use bytes::{ByteOrder, TwipRect};
pub use dump::dump;
pub use error::{PmError, Result};
pub use header::{Header, PmVersion};
pub use model::*;
pub use recover::recover as recover_text;

use std::path::Path;

/// The raw payload of a publication plus how it was stored.
pub struct Payload {
    pub data: Vec<u8>,
    pub container: Container,
}

/// Extracts the PageMaker payload: the `PageMaker` stream of a compound file
/// (PM6+), or the whole file (PM3–PM5).
pub fn payload(data: &[u8]) -> Result<Payload> {
    if cfb::is_cfb(data) {
        let cf = cfb::CompoundFile::open(data)?;
        let e = cf
            .find_stream("PageMaker")
            .ok_or_else(|| PmError::NotPageMaker("compound file has no PageMaker stream".into()))?;
        return Ok(Payload {
            data: cf.read_entry(e)?,
            container: Container::CompoundFile,
        });
    }
    Ok(Payload {
        data: data.to_vec(),
        container: Container::Flat,
    })
}

/// Reads a publication from disk.
pub fn read(path: impl AsRef<Path>) -> Result<PmDocument> {
    read_bytes(&std::fs::read(path)?)
}

/// Reads a publication from memory.
pub fn read_bytes(data: &[u8]) -> Result<PmDocument> {
    let pl = payload(data)?;
    let p = &pl.data;
    if header::looks_like_pm3(p) {
        return Ok(text_only(
            p,
            PmVersion::Pm3,
            ByteOrder::Little,
            pl.container,
            "PageMaker 3 layout is undocumented; recovered text only".into(),
        ));
    }
    let h = header::parse(p)?;
    let Some(version) = h.version else {
        return Ok(text_only(
            p,
            PmVersion::Pm3,
            h.byte_order,
            pl.container,
            format!(
                "unrecognised version byte {:#04x} / word {:#06x}; recovered text only",
                h.version_byte, h.version_word
            ),
        ));
    };
    let t = table::RecordTable::walk(p, h.byte_order, h.toc_offset as usize, h.toc_count as usize);
    if t.arrays.is_empty() {
        return Err(PmError::Table(format!(
            "no records found ({} entries at {:#x})",
            h.toc_count, h.toc_offset
        )));
    }
    Ok(assemble::assemble(p, &h, version, pl.container, &t))
}

fn text_only(
    p: &[u8],
    version: PmVersion,
    bo: ByteOrder,
    container: Container,
    warning: String,
) -> PmDocument {
    let enc = assemble::encoding_for(bo);
    let stories = recover::recover(p, enc)
        .into_iter()
        .map(|(raw, text)| Story {
            id: 0,
            text,
            raw,
            encoding: enc,
            char_runs: Vec::new(),
            para_runs: Vec::new(),
            frames: Vec::new(),
            lines: Vec::new(),
            shape_ids: Vec::new(),
            tab_records: Vec::new(),
        })
        .collect();
    PmDocument {
        version,
        byte_order: bo,
        container,
        page_setup: None,
        pages: Vec::new(),
        masters: Vec::new(),
        layers: Vec::new(),
        stories,
        images: Vec::new(),
        fonts: Vec::new(),
        colours: Vec::new(),
        styles: Vec::new(),
        links: Vec::new(),
        text_only: true,
        warnings: vec![warning],
    }
}
