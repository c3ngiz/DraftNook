//! Vector geometry: path editing, boolean operations and corner smoothing.

mod contour;
mod edit;

pub use contour::{Anchor, AnchorKind, Contour, contours, path};
pub use edit::{Side, join};
