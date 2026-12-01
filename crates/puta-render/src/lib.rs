//! Page rasterising (tiny-skia) and print-ready PDF export (pdf-writer).
//!
//! Input is a [`DisplayList`]: a flat list of paths, glyph runs, images and
//! groups in PostScript points (origin top-left, y down).

pub mod display;
pub mod error;
pub mod pdf;
pub mod raster;
pub mod stroke;
pub mod text;

pub use display::{
    DisplayItem, DisplayList, FontData, GlyphCluster, GlyphItem, GroupItem, ImageData, ImageItem,
    ImageSource, Paint, PathCmd, PathStroke, PlacedGlyph,
};
pub use error::RenderError;
pub use pdf::{write_pdf, PageBoxes, PdfOptions};
pub use raster::render_to_pixmap;
