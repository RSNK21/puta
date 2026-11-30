//! IDML read/write.

pub mod model;
pub mod package;
pub mod reader;
pub mod writer;

pub use model::*;
pub use reader::{from_package, read_idml, read_idml_bytes};
pub use writer::{
    apply_indic_composer, to_package, write_idml, write_idml_bytes, write_idml_bytes_with,
    write_idml_with, WriteOptions,
};
