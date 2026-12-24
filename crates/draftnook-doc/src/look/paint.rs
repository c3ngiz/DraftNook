//! Fills and strokes.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::node::is_length;
use crate::{AssetId, BlendMode, Color, Gradient, ImageMode, NodeId};

/// A layer of paint. A layer can have several, one on top of the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fill {
    pub paint: Paint,
    /// From 0 to 1, in addition to the transparency of the paint itself.
    pub opacity: f64,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "BlendMode::is_normal")]
    pub blend: BlendMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Paint {
    Solid(Color),
    /// A picture. The document knows its content by this name.
    Image {
        asset: AssetId,
        mode: ImageMode,
    },
    Gradient(Gradient),
    /// Another layer, repeated without an end. If it does not exist anymore, nothing is
    /// painted, and undoing its removal brings the pattern back.
    Pattern {
        source: NodeId,
        /// The gap between the repetitions, in units of the source.
        spacing: f64,
        /// 1 is the size of the source.
        scale: f64,
    },
}

impl Fill {
    pub const PATTERN_SCALE: RangeInclusive<f64> = 0.01..=100.0;

    /// The layer that is repeated.
    pub fn pattern(&self) -> Option<NodeId> {
        match self.paint {
            Paint::Pattern { source, .. } => Some(source),
            _ => None,
        }
    }

    pub const fn solid(color: Color) -> Self {
        Self::new(Paint::Solid(color))
    }

    pub const fn new(paint: Paint) -> Self {
        Self {
            paint,
            opacity: 1.0,
            visible: true,
            blend: BlendMode::Normal,
        }
    }

    pub fn gradient(&self) -> Option<&Gradient> {
        match &self.paint {
            Paint::Gradient(gradient) => Some(gradient),
            _ => None,
        }
    }

    /// With the opacity of both the color and the fill. Nothing
    /// else has a single color.
    pub fn color(&self) -> Option<Color> {
        match self.paint {
            Paint::Solid(color) => Some(color.with_alpha(color.alpha * self.opacity as f32)),
            Paint::Image { .. } | Paint::Gradient(_) | Paint::Pattern { .. } => None,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let paint = match &self.paint {
            Paint::Solid(color) => color.is_finite(),
            Paint::Image { mode, .. } => mode.is_valid(),
            Paint::Gradient(gradient) => gradient.is_valid(),
            Paint::Pattern { spacing, scale, .. } => {
                is_length(*spacing) && Self::PATTERN_SCALE.contains(scale)
            }
        };
        paint && (0.0..=1.0).contains(&self.opacity)
    }
}

/// A line along the outline of a layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub fill: Fill,
    pub width: f64,
    #[serde(default)]
    pub cap: LineCap,
    #[serde(default)]
    pub join: LineJoin,
    #[serde(default)]
    pub position: StrokePosition,
    #[serde(default)]
    pub dashes: Option<Dashes>,
    /// The widths of the top, right, bottom and left side, if they differ from `width`.
    /// Only rectangles and frames have sides.
    #[serde(default)]
    pub sides: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dashes {
    pub length: f64,
    pub gap: f64,
}

/// Where a stroke lies on a closed shape. Lines and other open shapes have no inside,
/// so their strokes are always in the center.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StrokePosition {
    Inside,
    #[default]
    Center,
    Outside,
}

/// How an open line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineCap {
    /// Exactly at its last point.
    #[default]
    Butt,
    Round,
    /// Half of the width beyond its last point.
    Square,
}

/// The corners of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineJoin {
    /// Pointed. Very sharp corners are cut off, because their tips would be endless.
    #[default]
    Miter,
    Round,
    Bevel,
}

impl Stroke {
    /// `None` if the sides differ.
    pub fn even_width(&self) -> Option<f64> {
        let sides = self.sides.unwrap_or([self.width; 4]);
        sides
            .iter()
            .all(|side| *side == sides[0])
            .then_some(sides[0])
    }

    /// Lies inside of the shape, so adding it does not make a layer larger.
    pub const fn border(color: Color, width: f64) -> Self {
        let mut stroke = Self::solid(color, width);
        stroke.position = StrokePosition::Inside;
        stroke
    }

    pub const fn solid(color: Color, width: f64) -> Self {
        Self {
            fill: Fill::solid(color),
            width,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            position: StrokePosition::Center,
            dashes: None,
            sides: None,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let is_dash = |dashes: Dashes| {
            is_length(dashes.length) && is_length(dashes.gap) && dashes.length + dashes.gap > 0.0
        };
        self.fill.is_valid()
            && is_length(self.width)
            && self.dashes.is_none_or(is_dash)
            && self.sides.into_iter().flatten().all(is_length)
    }
}
