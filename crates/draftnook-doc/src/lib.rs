//! The saved document: nodes, pages, styles, variables, operations and undo.

mod color;
mod document;
mod node;
pub mod sample;

pub use color::Color;
pub use document::{Document, NodeId, Page, PageId};
pub use node::{Fill, Node, NodeKind, Parent, Transform};

/// Positions, sizes and transforms, so that other crates use the same version.
pub use kurbo;
