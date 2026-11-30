//! Publication document model shared by every Puta crate.
//!
//! * [`units`] — measurement units and `8p6`-style parsing/formatting.
//! * [`page_sizes`] — built-in page size catalogue.
//! * [`document`] — the publication model (pages, items, stories, styles).
//! * [`file`](mod@file) — the native `.puta` file format.

#![warn(missing_docs)]

pub mod document;
pub mod error;
pub mod file;
pub mod page_sizes;
pub mod units;

pub use document::Publication;
pub use error::CoreError;
pub use file::FileError;
