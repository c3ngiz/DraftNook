//! Auto layout: a frame that arranges what is inside of it.

use serde::{Deserialize, Serialize};

use crate::node::is_length;
use crate::{Grid, Node, NodeKind, TextSizing};

/// A frame with this arranges its content by itself, like the flexbox of CSS. The positions
/// of its children in the document are ignored then.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoLayout {
    pub direction: Direction,
    /// Between two children.
    pub gap: Gap,
    /// Between the border and the children: top, right, bottom, left.
    pub padding: [f64; 4],
    pub align: Alignment,
    /// Children without enough space continue in another row, this far below. Only for
    /// rows.
    #[serde(default)]
    pub wrap: Option<f64>,
    /// Columns and rows. Then `direction`, `wrap` and the baseline have no effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// From left to right.
    Row,
    /// From top to bottom.
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Gap {
    Fixed(f64),
    /// The first and the last child touch the padding, and the rest is spread evenly.
    Auto,
}

/// Where the children are if the frame is larger than they need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Alignment {
    pub horizontal: Align,
    pub vertical: Align,
    /// In a row, the first lines of all texts stand on the same height. This replaces
    /// the vertical alignment.
    pub baseline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Align {
    /// Left or top.
    #[default]
    Start,
    Center,
    End,
}

/// How a layer gets its size in one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sizing {
    /// The size in the document.
    #[default]
    Fixed,
    /// As large as the content. Only for frames with an auto layout. Texts have their own
    /// setting, see `TextSizing`.
    Hug,
    /// Shares the free space of the frame around it with others that do the same. Only
    /// for layers inside of an auto layout.
    Fill,
}

/// Borders for a size that is not fixed.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Limits {
    pub min: Option<f64>,
    /// The minimum wins if it is larger.
    pub max: Option<f64>,
}

impl Limits {
    pub(crate) fn is_valid(self) -> bool {
        [self.min, self.max].into_iter().flatten().all(is_length)
    }
}

impl Gap {
    /// An automatic gap can become as small as this.
    pub fn length(self) -> f64 {
        match self {
            Self::Fixed(gap) => gap,
            Self::Auto => 0.0,
        }
    }
}

impl AutoLayout {
    /// The same arrangement with the distances of another one.
    #[must_use]
    pub fn with_distances(&self, other: &Self) -> Self {
        let grid = self.grid.clone().map(|grid| Grid {
            row_gap: other
                .grid
                .as_ref()
                .map_or(grid.row_gap, |other| other.row_gap),
            ..grid
        });
        Self {
            gap: other.gap,
            padding: other.padding,
            wrap: self.wrap.map(|gap| other.wrap.unwrap_or(gap)),
            grid,
            ..self.clone()
        }
    }

    pub const fn new(direction: Direction) -> Self {
        Self {
            direction,
            gap: Gap::Fixed(0.0),
            padding: [0.0; 4],
            align: Alignment {
                horizontal: Align::Start,
                vertical: Align::Start,
                baseline: false,
            },
            wrap: None,
            grid: None,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.grid.as_ref().is_none_or(Grid::is_valid)
            && is_length(self.gap.length())
            && self.wrap.is_none_or(is_length)
            && self.padding.into_iter().all(is_length)
    }
}

/// How a layer gets its size in both directions, in the words of auto layout.
pub fn sizing_of(node: &Node) -> [Sizing; 2] {
    let NodeKind::Text(content) = &node.kind else {
        return node.sizing;
    };
    let own = match content.sizing {
        TextSizing::AutoWidth => [Sizing::Hug, Sizing::Hug],
        TextSizing::AutoHeight => [Sizing::Fixed, Sizing::Hug],
        TextSizing::Fixed => [Sizing::Fixed, Sizing::Fixed],
    };
    [0, 1].map(|axis| match node.sizing[axis] {
        Sizing::Fill => Sizing::Fill,
        _ => own[axis],
    })
}
