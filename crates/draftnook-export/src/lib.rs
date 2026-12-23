//! Exports a scene as PNG, JPG, SVG, PDF or code.

mod picture;

use std::fmt;

pub use picture::png;

/// The largest width and height in pixels. More would take several GB of memory, and many
/// programs could not open the file.
pub const MAX_SIDE: u32 = 16_384;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// The layer is hidden, or has no size.
    Empty,
    /// The size in pixels that the picture would have.
    TooLarge { width: u64, height: u64 },
    /// The picture could not be written in this format.
    Encoding(String),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("There is nothing to see. The layer is hidden or empty."),
            Self::TooLarge { width, height } => write!(
                f,
                "{width} x {height} pixels are too many. The limit is {MAX_SIDE} on each side."
            ),
            Self::Encoding(reason) => write!(f, "The picture could not be created: {reason}."),
        }
    }
}

impl std::error::Error for ExportError {}
