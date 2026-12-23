//! Exports a scene as PNG, JPG, SVG, PDF or code.

mod names;
mod picture;
mod thumbnail;

use std::fmt;

use draftnook_doc::{ExportFormat, ExportScale, ExportSetting};
use draftnook_scene::Scene;

pub use names::FileNames;
pub use picture::{jpg, picture, pixels, png};
pub use thumbnail::thumbnail;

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

/// The file for one setting of a layer. The scene comes from `draftnook_scene::build_layers`.
pub fn file(scene: &Scene, setting: &ExportSetting) -> Result<Vec<u8>, ExportError> {
    let scale = factor(scene, setting.scale)?;
    match setting.format {
        ExportFormat::Png => png(scene, scale),
        ExportFormat::Jpg { quality } => jpg(scene, scale, quality),
    }
}

/// Pixels for each unit of the page.
pub fn factor(scene: &Scene, scale: ExportScale) -> Result<f64, ExportError> {
    let size = scene.bounds().ok_or(ExportError::Empty)?.size();
    let factor = match scale {
        ExportScale::Factor(factor) => factor,
        ExportScale::Width(width) => width / size.width,
        ExportScale::Height(height) => height / size.height,
    };
    // A layer without a width cannot be scaled to one.
    factor
        .is_finite()
        .then_some(factor)
        .ok_or(ExportError::Empty)
}
