use thiserror::Error;

/// Errors produced by the InDesign readers and writers.
#[derive(Debug, Error)]
pub enum IndesignError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("XML error in {part}: {message}")]
    Xml { part: String, message: String },
    #[error("not an IDML package: {0}")]
    NotIdml(String),
    #[error("missing package part: {0}")]
    MissingPart(String),
    #[error("not an INDD/INDT file: {0}")]
    NotIndd(String),
    #[error("unsupported INDD layout: {0}")]
    UnsupportedIndd(String),
    #[error("truncated data: {0}")]
    Truncated(String),
    #[error("not an INX file: {0}")]
    NotInx(String),
    #[error("INDD to IDML conversion failed: {0}")]
    Conversion(String),
}

pub type Result<T, E = IndesignError> = std::result::Result<T, E>;

impl IndesignError {
    pub(crate) fn xml(part: impl Into<String>, message: impl ToString) -> Self {
        IndesignError::Xml {
            part: part.into(),
            message: message.to_string(),
        }
    }
}
