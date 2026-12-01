//! IDML (InDesign Markup Language) packages: read, model and write.

pub mod builder;
pub mod model;
pub mod package;
pub mod reader;
pub mod writer;

pub use model::IdmlDocument;
pub use reader::read_idml_bytes;
pub use writer::write_idml_bytes;
