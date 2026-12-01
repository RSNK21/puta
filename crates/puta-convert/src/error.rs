//! Error type for conversions.

/// Conversion error.
#[derive(Debug, thiserror::Error)]
pub enum ConvertError {
    /// File system error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Document model error.
    #[error(transparent)]
    Core(#[from] puta_core::CoreError),
    /// `.puta` file error.
    #[error(transparent)]
    File(#[from] puta_core::FileError),
    /// PageMaker reader error.
    #[error("PageMaker: {0}")]
    PageMaker(#[from] puta_pagemaker::PmError),
    /// InDesign reader/writer error.
    #[error("InDesign: {0}")]
    Indesign(#[from] puta_indesign::IndesignError),
    /// Office import error.
    #[error("Office: {0}")]
    Office(#[from] puta_office::OfficeError),
    /// Text engine error.
    #[error("text: {0}")]
    Text(#[from] puta_text::TextError),
    /// Rendering error.
    #[error("render: {0}")]
    Render(#[from] puta_render::RenderError),
    /// Unknown or unsupported input/output.
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// Input the readers accepted but that cannot be mapped.
    #[error("invalid document: {0}")]
    Invalid(String),
}

/// Result alias.
pub type Result<T, E = ConvertError> = std::result::Result<T, E>;
