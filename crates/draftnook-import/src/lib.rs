//! Turns files of other programs into layers.
//!
//! The result is a small document of its own. So the rest of DraftNook knows nothing about
//! foreign formats, and the usual checks of a document apply.

mod picture;

use std::fmt;
use std::io;

use draftnook_doc::Document;

pub use picture::pixels;

/// Files above this are refused before they are read.
pub const MAX_FILE_BYTES: u64 = 100_000_000;

/// The endings that a file dialog should offer.
pub const FILE_ENDINGS: &[&str] = &["png", "jpg", "jpeg", "webp"];

#[derive(Debug)]
pub enum ImportError {
    Io(io::Error),
    TooLarge,
    /// The file is of a kind that DraftNook cannot read.
    Unsupported,
    Damaged(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::TooLarge => {
                f.write_str("The file is too large. The limits are 100 MB and 100 million pixels.")
            }
            Self::Unsupported => {
                f.write_str("This kind of file is not supported. Use PNG, JPG or WebP.")
            }
            Self::Damaged(reason) => write!(f, "The file is damaged: {reason}."),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<io::Error> for ImportError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A document with the content of the file on its only page. The content decides about the
/// format, because the ending of a file name can be wrong. `name` is for the layer.
pub fn read(name: &str, bytes: Vec<u8>) -> Result<Document, ImportError> {
    picture::read(name, bytes)
}
