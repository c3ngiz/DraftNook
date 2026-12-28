//! Turns files of other programs into layers.
//!
//! The result is a small document of its own. So the rest of DraftNook knows nothing about
//! foreign formats, and the usual checks of a document apply. `picture` reads PNG, JPG and
//! WebP, and `svg` reads vectors.

mod picture;
mod svg;

use std::collections::BTreeSet;
use std::fmt;
use std::io;

use draftnook_doc::Document;

pub use picture::pixels;

/// Files above this are refused before they are read.
pub const MAX_FILE_BYTES: u64 = 100_000_000;

/// The endings that a file dialog should offer.
pub const FILE_ENDINGS: &[&str] = &["png", "jpg", "jpeg", "webp", "avif", "svg"];

/// What was read from a file.
#[derive(Debug)]
pub struct Import {
    /// The layers are on its only page.
    pub document: Document,
    /// Parts of the file that DraftNook does not know, for a message. It is better to say
    /// this than to show a wrong picture without a word.
    pub unsupported: BTreeSet<&'static str>,
}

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
                f.write_str("This kind of file is not supported. Use PNG, JPG, WebP, AVIF or SVG.")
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

/// The content decides about the format, because the ending of a file name can be wrong.
/// `name` is for the layer.
pub fn read(name: &str, bytes: Vec<u8>) -> Result<Import, ImportError> {
    if svg::is_svg(&bytes) {
        return svg::read(name, &bytes);
    }
    Ok(Import {
        document: picture::read(name, bytes)?,
        unsupported: BTreeSet::new(),
    })
}
