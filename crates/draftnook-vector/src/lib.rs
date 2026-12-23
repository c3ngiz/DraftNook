//! Vector geometry: path editing, boolean operations and corner smoothing.

mod boolean;
mod contour;
mod edit;
mod freehand;
mod simplify;

pub use boolean::{closed, combine};
pub use contour::{Anchor, AnchorKind, Contour, contours, path};
pub use edit::{Side, join};
pub use freehand::smooth;
pub use simplify::simplified;
