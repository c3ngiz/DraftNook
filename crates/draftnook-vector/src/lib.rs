//! Vector geometry: path editing, boolean operations and corner smoothing.
//!
//! `contour` and `edit` turn curves into points and back, for editing a path. The others
//! each calculate one kind of new curves.

mod areas;
mod boolean;
mod contour;
mod corners;
mod edit;
mod freehand;
mod simplify;

pub use areas::areas;
pub use boolean::{closed, combine};
pub use contour::{Anchor, AnchorKind, Contour, contours, path};
pub use corners::smooth_corners;
pub use edit::{Side, join};
pub use freehand::smooth;
pub use simplify::simplified;
