//! Entry points the other crates will fill in. Until they are wired each
//! returns an error the shell shows as a "not yet wired" toast.

use std::path::Path;

use puta_core::Publication;

fn not_wired(what: &str) -> Result<(), String> {
    Err(format!("{what}: not yet wired"))
}

pub fn export_pdf(_publ: &Publication, _path: &Path) -> Result<(), String> {
    not_wired("Export PDF")
}

pub fn export_html(_publ: &Publication, _path: &Path) -> Result<(), String> {
    not_wired("Export HTML")
}

pub fn export_idml(_publ: &Publication, _path: &Path) -> Result<(), String> {
    not_wired("Export IDML")
}

pub fn place_file(_publ: &mut Publication, _path: &Path) -> Result<(), String> {
    not_wired("Place")
}

pub fn acquire(_publ: &mut Publication) -> Result<(), String> {
    not_wired("Acquire")
}

/// Opens a PageMaker (.pmd/.p65/.pm6/.pm5/.pmt) or IDML/INDD file.
pub fn open_foreign(path: &Path) -> Result<Publication, String> {
    Err(format!("Open {}: importers not yet wired", path.display()))
}
