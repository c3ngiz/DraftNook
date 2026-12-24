//! Shadows, blurs, glass, noise and texture.

use kurbo::{Point, Vec2};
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
    /// Makes the layer and everything inside it blurry.
    LayerBlur(Blur),
    /// Makes what is behind the layer blurry, like frosted glass.
    BackgroundBlur(Blur),
    /// A background blur that also bends the light at the edge.
    Glass(Glass),
    /// Small dots on the layer.
    Noise(Noise),
    /// Makes the edges rough, like torn paper.
    Texture(Texture),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Blur {
    /// Measured like the blur of a shadow.
    pub blur: f64,
    /// From sharp to blurry, instead of the same everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
}

/// The line along which a blur becomes stronger. From (0, 0) to (1, 1) is the box of the
/// layer, so both points follow its size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Up to here, everything stays sharp.
    pub start: Point,
    /// From here on, the blur is complete.
    pub end: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Glass {
    pub blur: Blur,
    /// How far from the edge the glass is bent.
    pub depth: f64,
    /// From 0 to 1. Without any, only the blur is left.
    pub strength: f64,
    /// Where the light comes from. 0 is above, and then clockwise in degrees.
    pub angle: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Noise {
    /// Of one dot.
    pub size: f64,
    /// The share of the layer that dots cover, from 0 to 1.
    pub density: f64,
    pub color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    /// Of one bump along the edge.
    pub size: f64,
    /// How far the edge moves at most, in each direction.
    pub depth: f64,
}

impl Progress {
    /// Down, and a little inside, where the handles are easy to reach.
    pub const DOWN: Self = Self {
        start: Point::new(0.5, 0.1),
        end: Point::new(0.5, 0.9),
    };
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
        match self.kind {
            EffectKind::DropShadow(shadow) | EffectKind::InnerShadow(shadow) => {
                let numbers = [shadow.offset.x, shadow.offset.y, shadow.spread];
                shadow.color.is_finite()
                    && is_length(shadow.blur)
                    && numbers.iter().all(|number| is_length(number.abs()))
            }
            EffectKind::LayerBlur(blur) | EffectKind::BackgroundBlur(blur) => blur.is_valid(),
            EffectKind::Glass(glass) => {
                glass.blur.is_valid()
                    && is_length(glass.depth)
                    && (0.0..=1.0).contains(&glass.strength)
                    && glass.angle.is_finite()
            }
            EffectKind::Noise(noise) => {
                is_length(noise.size)
                    && (0.0..=1.0).contains(&noise.density)
                    && noise.color.is_finite()
            }
            EffectKind::Texture(texture) => is_length(texture.size) && is_length(texture.depth),
        }
    }
}

impl EffectKind {
    pub fn shadow_mut(&mut self) -> Option<&mut Shadow> {
        match self {
            Self::DropShadow(shadow) | Self::InnerShadow(shadow) => Some(shadow),
            _ => None,
        }
    }

    pub fn color_mut(&mut self) -> Option<&mut Color> {
        match self {
            Self::Noise(noise) => Some(&mut noise.color),
            _ => Some(&mut self.shadow_mut()?.color),
        }
    }

    pub fn glass_mut(&mut self) -> Option<&mut Glass> {
        match self {
            Self::Glass(glass) => Some(glass),
            _ => None,
        }
    }

    pub fn noise_mut(&mut self) -> Option<&mut Noise> {
        match self {
            Self::Noise(noise) => Some(noise),
            _ => None,
        }
    }

    pub fn texture_mut(&mut self) -> Option<&mut Texture> {
        match self {
            Self::Texture(texture) => Some(texture),
            _ => None,
        }
    }

    pub fn blur_mut(&mut self) -> Option<&mut Blur> {
        match self {
            Self::LayerBlur(blur) | Self::BackgroundBlur(blur) => Some(blur),
            Self::Glass(glass) => Some(&mut glass.blur),
            _ => None,
        }
    }

    /// Whether it needs the shape of the layer. A group has none.
    pub fn needs_shape(&self) -> bool {
        !matches!(self, Self::DropShadow(_) | Self::LayerBlur(_))
    }
}

/// The form in which everybody calculates a blur, also CSS and SVG.
fn deviation(blur: f64) -> f64 {
    blur / 2.0
}

/// Farther away than this, nothing is visible anymore.
fn reach(blur: f64) -> f64 {
    3.0 * deviation(blur)
}

impl Blur {
    fn is_valid(&self) -> bool {
        let points = self.progress.into_iter();
        let mut points = points.flat_map(|progress| [progress.start, progress.end]);
        is_length(self.blur)
            && points.all(|point| is_length(point.x.abs()) && is_length(point.y.abs()))
    }

    pub const fn new(blur: f64) -> Self {
        Self {
            blur,
            progress: None,
        }
    }

    pub fn deviation(&self) -> f64 {
        deviation(self.blur)
    }

    pub fn reach(&self) -> f64 {
        reach(self.blur)
    }
}

impl Shadow {
    pub fn deviation(&self) -> f64 {
        deviation(self.blur)
    }

    /// How far the shadow reaches beyond the layer, without its offset.
    pub fn reach(&self) -> f64 {
        self.spread + reach(self.blur)
    }
}
