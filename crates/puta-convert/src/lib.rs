//! Conversions between external publishing formats and the Puta
//! [`Publication`](puta_core::Publication) model.
//!
//! * [`pagemaker`] — PageMaker 4–7 documents.
//! * [`indesign`] — IDML read/write, INDD and INX import.
//! * [`office`] — DOCX/RTF/Tagged Text/TXT import, autoflowed onto pages.
//! * [`smart_open`] — legacy 8-bit Indic font runs to Unicode and back.
//! * [`layout`] — publication pages to display lists (shared page painter).
//! * [`export`] — PDF, IDML, HTML, Tagged Text and plain text output.
//! * [`open_any`] — format probing and dispatch.

#![warn(missing_docs)]

pub mod error;
pub mod export;
pub mod indesign;
pub mod layout;
pub mod office;
pub mod open;
pub mod pagemaker;
pub mod smart_open;

pub use error::{ConvertError, Result};
pub use open::{open_any, probe, InputFormat};
pub use smart_open::{SmartOpenOptions, SmartOpenReport};
