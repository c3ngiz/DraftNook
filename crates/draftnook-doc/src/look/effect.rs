//! Shadows, blurs, glass, noise, texture and mask fades.

use kurbo::{Point, Vec2};
use serde::{Deserialize, Serialize};

use crate::Color;
use crate::node::is_length;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: EffectKind,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Fades layer opacity along X and/or Y using intersected linear alpha ramps.
    MaskFade(MaskFade),
}

/// One stop along an axis of a mask fade.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FadeStop {
    /// Position along the axis, from 0 (left/top) to 1 (right/bottom).
    pub offset: f64,
    /// Opacity kept at this point, from 0 (transparent) to 1 (opaque).
    pub alpha: f64,
}

impl FadeStop {
    pub const fn new(offset: f64, alpha: f64) -> Self {
        Self { offset, alpha }
    }

    pub fn is_valid(self) -> bool {
        (0.0..=1.0).contains(&self.offset) && (0.0..=1.0).contains(&self.alpha)
    }
}

/// Multiplies layer alpha by independent linear alpha ramps on X and Y
/// (`mask-composite: intersect`). An empty axis leaves opacity unchanged (1.0).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MaskFade {
    /// Horizontal stops (left = 0, right = 1). Sorted by `offset`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub x: Vec<FadeStop>,
    /// Vertical stops (top = 0, bottom = 1). Sorted by `offset`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub y: Vec<FadeStop>,
}

impl MaskFade {
    /// Soft bottom fade used as the default when adding a new Mask fade effect.
    pub fn bottom_fade() -> Self {
        Self {
            x: Vec::new(),
            y: vec![FadeStop::new(0.4, 1.0), FadeStop::new(1.0, 0.0)],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.x.is_empty() && self.y.is_empty()
    }

    pub fn is_valid(&self) -> bool {
        Self::axis_valid(&self.x) && Self::axis_valid(&self.y)
    }

    fn axis_valid(stops: &[FadeStop]) -> bool {
        stops.iter().all(|stop| stop.is_valid())
            && stops
                .windows(2)
                .all(|pair| pair[0].offset <= pair[1].offset)
    }

    /// Evaluates one axis' linear alpha ramp at `t` in `[0, 1]`.
    /// Empty stops return `1.0` (no fade along this axis).
    pub fn alpha_on(stops: &[FadeStop], t: f64) -> f64 {
        let Some(first) = stops.first() else {
            return 1.0;
        };
        let u = t.clamp(0.0, 1.0);
        if u <= first.offset {
            return first.alpha.clamp(0.0, 1.0);
        }
        if let Some(last) = stops.last()
            && u >= last.offset
        {
            return last.alpha.clamp(0.0, 1.0);
        }
        for pair in stops.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            if u >= a.offset && u <= b.offset {
                let span = b.offset - a.offset;
                if span <= 1e-9 {
                    return b.alpha.clamp(0.0, 1.0);
                }
                let share = (u - a.offset) / span;
                return (a.alpha + (b.alpha - a.alpha) * share).clamp(0.0, 1.0);
            }
        }
        stops.last().map_or(1.0, |stop| stop.alpha.clamp(0.0, 1.0))
    }

    /// Evaluates the combined intersected alpha `alpha_x(u) * alpha_y(v)`.
    pub fn alpha_at(&self, u: f64, v: f64) -> f64 {
        Self::alpha_on(&self.x, u) * Self::alpha_on(&self.y, v)
    }

    /// Moves one stop while keeping the axis sorted by `offset`, returning its new index.
    pub fn move_stop(stops: &mut [FadeStop], mut index: usize, offset: f64) -> usize {
        if index >= stops.len() {
            return index;
        }
        stops[index].offset = offset.clamp(0.0, 1.0);
        while index > 0 && stops[index].offset < stops[index - 1].offset {
            stops.swap(index, index - 1);
            index -= 1;
        }
        while index + 1 < stops.len() && stops[index].offset > stops[index + 1].offset {
            stops.swap(index, index + 1);
            index += 1;
        }
        index
    }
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
        match &self.kind {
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
            EffectKind::MaskFade(fade) => fade.is_valid(),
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

    pub fn mask_fade(&self) -> Option<&MaskFade> {
        match self {
            Self::MaskFade(fade) => Some(fade),
            _ => None,
        }
    }

    pub fn mask_fade_mut(&mut self) -> Option<&mut MaskFade> {
        match self {
            Self::MaskFade(fade) => Some(fade),
            _ => None,
        }
    }

    /// Whether it needs the shape of the layer. A group has none.
    pub fn needs_shape(&self) -> bool {
        !matches!(
            self,
            Self::DropShadow(_) | Self::LayerBlur(_) | Self::MaskFade(_)
        )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_fade_evaluates_intersected_axes() {
        let fade = MaskFade {
            x: vec![
                FadeStop::new(0.05, 0.0),
                FadeStop::new(0.45, 1.0),
                FadeStop::new(0.55, 1.0),
                FadeStop::new(0.95, 0.0),
            ],
            y: vec![FadeStop::new(0.45, 1.0), FadeStop::new(0.95, 0.0)],
        };
        assert!(fade.is_valid());
        assert!((fade.alpha_at(0.5, 0.2) - 1.0).abs() < 1e-9);
        assert!((fade.alpha_at(0.0, 0.2) - 0.0).abs() < 1e-9);
        assert!((fade.alpha_at(0.25, 0.2) - 0.5).abs() < 1e-9);
        assert!((fade.alpha_at(0.5, 0.7) - 0.5).abs() < 1e-9);
        assert!((fade.alpha_at(0.25, 0.7) - 0.25).abs() < 1e-9);
        assert!((fade.alpha_at(0.5, 1.0) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn mask_fade_empty_axis_keeps_full_opacity() {
        let fade = MaskFade::bottom_fade();
        assert!((fade.alpha_at(0.0, 0.0) - 1.0).abs() < 1e-9);
        assert!((fade.alpha_at(1.0, 0.4) - 1.0).abs() < 1e-9);
        assert!((fade.alpha_at(0.5, 0.7) - 0.5).abs() < 1e-9);
        assert!((fade.alpha_at(0.5, 1.0) - 0.0).abs() < 1e-9);
        assert!((MaskFade::default().alpha_at(0.3, 0.8) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn mask_fade_validates_bounds_and_order() {
        let unsorted = MaskFade {
            x: vec![FadeStop::new(0.6, 1.0), FadeStop::new(0.4, 0.0)],
            y: vec![],
        };
        assert!(!unsorted.is_valid());

        let out_of_range = MaskFade {
            x: vec![FadeStop::new(1.1, 1.0)],
            y: vec![],
        };
        assert!(!out_of_range.is_valid());

        let nan_stop = MaskFade {
            x: vec![],
            y: vec![FadeStop::new(0.5, f64::NAN)],
        };
        assert!(!nan_stop.is_valid());
    }

    #[test]
    fn mask_fade_move_stop_preserves_order() {
        let mut stops = vec![
            FadeStop::new(0.1, 0.0),
            FadeStop::new(0.5, 1.0),
            FadeStop::new(0.9, 0.0),
        ];
        let moved = MaskFade::move_stop(&mut stops, 0, 0.7);
        assert_eq!(moved, 1);
        assert_eq!(stops[0].offset, 0.5);
        assert_eq!(stops[1].offset, 0.7);
        assert_eq!(stops[2].offset, 0.9);
    }

    #[test]
    fn mask_fade_roundtrips_json() {
        let effect = Effect::new(EffectKind::MaskFade(MaskFade::bottom_fade()));
        assert!(!effect.kind.needs_shape());
        let json = serde_json::to_string(&effect).unwrap();
        let back: Effect = serde_json::from_str(&json).unwrap();
        assert_eq!(back, effect);
    }
}
