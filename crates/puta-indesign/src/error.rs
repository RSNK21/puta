use thiserror::Error;

/// Errors from reading or writing InDesign files.
#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("XML error in {part}: {message}")]
    Xml { part: String, message: String },
    #[error("not an IDML package: {0}")]
    NotIdml(String),
    #[error("invalid IDML: {0}")]
    InvalidIdml(String),
    #[error("not an INDD/INDT file: {0}")]
    NotIndd(String),
    #[error("unsupported INDD file: {0}")]
    UnsupportedIndd(String),
    #[error("truncated INDD file: needed {needed} bytes, got {got}")]
    TruncatedIndd { needed: usize, got: usize },
    #[error("INDD to IDML conversion failed: {0}")]
    InddConversion(String),
    #[error("not an INX file: {0}")]
    NotInx(String),
    #[error("text is not valid UTF-8 in {0}")]
    Utf8(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub(crate) fn xml(part: impl Into<String>, message: impl std::fmt::Display) -> Self {
        Error::Xml {
            part: part.into(),
            message: message.to_string(),
        }
    }
}
