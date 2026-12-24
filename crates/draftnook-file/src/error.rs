//! What can go wrong with a file.

use std::{fmt, io};

use draftnook_doc::OpError;
use zip::result::ZipError;

#[derive(Debug)]
pub enum FileError {
    /// The computer could not read or write, for example because the disk is full.
    Io(io::Error),
    /// The content makes no sense. The text helps to find out why.
    Damaged(String),
    TooNew,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Damaged(reason) => {
                write!(f, "The file is damaged or not a DraftNook file: {reason}.")
            }
            Self::TooNew => f.write_str(
                "The file was saved with a newer version of DraftNook. Update DraftNook to open it.",
            ),
        }
    }
}

impl std::error::Error for FileError {}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        // These also happen when a compressed entry is damaged or cut off.
        match error.kind() {
            io::ErrorKind::InvalidData
            | io::ErrorKind::InvalidInput
            | io::ErrorKind::Unsupported
            | io::ErrorKind::UnexpectedEof => Self::Damaged(error.to_string()),
            _ => Self::Io(error),
        }
    }
}

impl From<ZipError> for FileError {
    fn from(error: ZipError) -> Self {
        match error {
            ZipError::Io(error) => error.into(),
            error => Self::Damaged(error.to_string()),
        }
    }
}

impl From<serde_json::Error> for FileError {
    fn from(error: serde_json::Error) -> Self {
        Self::Damaged(error.to_string())
    }
}

impl From<OpError> for FileError {
    fn from(error: OpError) -> Self {
        Self::Damaged(error.to_string())
    }
}
