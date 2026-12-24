//! Exports a scene as PNG, JPG, SVG, PDF or code.
//!
//! `picture` and `thumbnail` make pixels. `svg` and `pdf` write down what `drawing` has
//! prepared, with a `fallback` picture for what a format cannot do. `code` writes source
//! code, and `names` finds names for the files.

mod code;
mod drawing;
mod fallback;
mod names;
mod pdf;
mod picture;
mod svg;
mod thumbnail;

use std::collections::BTreeSet;
use std::fmt;

use draftnook_doc::{ExportFormat, ExportScale, ExportSetting};
use draftnook_scene::Scene;
use draftnook_text::Fonts;

pub use code::{Code, Language, code};
pub use names::FileNames;
pub use pdf::pdf;
pub use picture::{jpg, picture, pixels, png, png_of};
pub use svg::svg;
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

/// A finished file.
#[derive(Debug)]
pub struct Exported {
    pub bytes: Vec<u8>,
    /// What looks different in this format, because it does not know it.
    pub notes: BTreeSet<&'static str>,
}

/// The file for one setting. The scenes come from `draftnook_scene::build_layers`,
/// with the same fonts. Only a PDF can have more than one.
pub fn file(
    scenes: &[Scene],
    setting: &ExportSetting,
    fonts: &Fonts,
) -> Result<Exported, ExportError> {
    let scene = scenes.first().ok_or(ExportError::Empty)?;
    let scale = factor(scene, setting.scale)?;
    let bytes = match setting.format {
        ExportFormat::Png => png(scene, scale)?,
        ExportFormat::Jpg { quality } => jpg(scene, scale, quality)?,
        ExportFormat::Svg { text } => return svg(scene, scale, text),
        ExportFormat::Pdf => return pdf(scenes, setting.scale, fonts),
    };
    let notes = BTreeSet::new();
    Ok(Exported { bytes, notes })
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
