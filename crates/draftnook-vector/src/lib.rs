//! Vector geometry: path editing, boolean operations and corner smoothing.

mod contour;
mod edit;
mod freehand;

pub use contour::{Anchor, AnchorKind, Contour, contours, path};
pub use edit::{Side, join};
pub use freehand::smooth;
