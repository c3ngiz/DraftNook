//! Turns a document into a scene: a flat list of layers with their final places.
//!
//! `build` puts it together. It asks `layout` and `grid` for the places, and gets the
//! outlines from `shapes`, `stroke`, `text`, `connector`, `code` and `table`. `scene` is the
//! result, and `hit` finds a layer in it.

mod between;
mod board;
mod build;
mod code;
mod connector;
mod grid;
mod hit;
mod layout;
mod scene;
mod shapes;
mod stroke;
mod table;
mod text;

pub use between::between;
pub use board::board_size;
pub use build::{build, build_layers, outlines};
pub use grid::{GridPlaces, grid_places};
pub use layout::laid_out;
pub use scene::{Scene, SceneItem, Siblings};
pub use stroke::{Corners, ShapeKind, StrokePart, StrokeShape};
pub use text::fitted;

/// How far curves may differ from the exact shape. At the largest zoom of 6400% this is
/// a sixteenth of a pixel.
const TOLERANCE: f64 = 0.001;
