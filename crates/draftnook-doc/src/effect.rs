use kurbo::Vec2;
use serde::{Deserialize, Serialize};

use crate::Color;
use crate::node::is_length;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: EffectKind,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EffectKind {
    DropShadow(Shadow),
    /// As if the layer were a hole in a surface above it.
    InnerShadow(Shadow),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    /// Turns with the layer, like in CSS.
    pub offset: Vec2,
    /// How wide the soft edge is. Half of it lies on each side of the hard edge.
    pub blur: f64,
    /// How much larger the shadow is than the layer, on each side.
    pub spread: f64,
    pub color: Color,
}

impl Effect {
    pub const fn new(kind: EffectKind) -> Self {
        Self {
            kind,
            visible: true,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let (EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow)) = self.kind;
        let numbers = [shadow.offset.x, shadow.offset.y, shadow.spread];
        shadow.color.is_finite()
            && is_length(shadow.blur)
            && numbers.iter().all(|number| is_length(number.abs()))
    }
}

impl EffectKind {
    pub fn shadow_mut(&mut self) -> &mut Shadow {
        match self {
            Self::DropShadow(shadow) | Self::InnerShadow(shadow) => shadow,
        }
    }
}

impl Shadow {
    /// The blur in the form that everybody calculates with, also CSS and SVG.
    pub fn deviation(&self) -> f64 {
        self.blur / 2.0
    }

    /// How far the shadow reaches beyond the layer, without its offset. Farther away
    /// than three deviations, nothing is visible anymore.
    pub fn reach(&self) -> f64 {
        self.spread + 3.0 * self.deviation()
    }
}
