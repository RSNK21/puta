use thiserror::Error;

/// Errors produced while reading a PageMaker publication.
#[derive(Debug, Error)]
pub enum PmError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a PageMaker publication: {0}")]
    NotPageMaker(String),
    #[error("malformed compound file: {0}")]
    Cfb(String),
    #[error("truncated data: {what} at offset {offset:#x}")]
    Truncated { what: &'static str, offset: usize },
    #[error("malformed record table: {0}")]
    Table(String),
}

pub type Result<T> = std::result::Result<T, PmError>;
