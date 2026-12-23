use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// A frame with this arranges its content by itself, like the flexbox of CSS. The positions
/// of its children in the document are ignored then.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoLayout {
    pub direction: Direction,
    /// Between two children.
    pub gap: f64,
    /// Between the border and the children: top, right, bottom, left.
    pub padding: [f64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// From left to right.
    Row,
    /// From top to bottom.
    Column,
}

impl AutoLayout {
    pub const fn new(direction: Direction) -> Self {
        Self {
            direction,
            gap: 0.0,
            padding: [0.0; 4],
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        is_length(self.gap) && self.padding.into_iter().all(is_length)
    }
}
