use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parse error: {0}")]
    XmlParse(String),

    #[error("Unsupported or invalid FCP7 XML: {0}")]
    InvalidInput(String),

    #[error("Generated .prproj graph validation failed: {0}")]
    GraphValidation(String),

    #[error("Output file already exists: {0} (use --force to overwrite)")]
    OutputExists(std::path::PathBuf),
}

pub type Result<T> = std::result::Result<T, Error>;
