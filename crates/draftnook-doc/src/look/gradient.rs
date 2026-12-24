//! Colors that change along a line, around a point or in a circle.

use kurbo::{Affine, Size};
use serde::{Deserialize, Serialize};

use crate::Color;

/// A paint whose color changes from place to place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    pub kind: GradientKind,
    /// At least one, sorted by their offset.
    pub stops: Vec<GradientStop>,
    /// Leads from the gradient, see `GradientKind`, to the layer, whose width and height
    /// count as 1 here. So the gradient grows together with its layer.
    pub transform: Affine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GradientKind {
    /// Runs from (0, 0) to (1, 0).
    Linear,
    /// Runs from (0, 0) in all directions to the circle with the radius 1.
    Radial,
    /// Runs around (0, 0) once, clockwise, and starts in the direction of (1, 0).
    Angular,
    /// Runs from (0, 0) to the square with the corners (1, 0), (0, 1), (-1, 0) and
    /// (0, -1).
    Diamond,
}

/// A place in a gradient that has exactly this color.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// From 0 to 1.
    pub offset: f64,
    pub color: Color,
}

impl Gradient {
    /// In its usual place: from the top to the bottom, or from the center to the edges.
    pub fn new(kind: GradientKind, stops: Vec<GradientStop>) -> Self {
        let transform = match kind {
            GradientKind::Linear => Affine::new([0.0, 1.0, -1.0, 0.0, 0.5, 0.0]),
            GradientKind::Radial | GradientKind::Angular | GradientKind::Diamond => {
                Affine::new([0.5, 0.0, 0.0, 0.5, 0.5, 0.5])
            }
        };
        Self {
            kind,
            stops,
            transform,
        }
    }

    /// The stops stay sorted. Returns the new index of the moved one.
    pub fn move_stop(&mut self, index: usize, offset: f64) -> usize {
        let stop = GradientStop {
            offset,
            ..self.stops.remove(index)
        };
        let before = self.stops.partition_point(|other| other.offset < offset);
        let after = self.stops.partition_point(|other| other.offset <= offset);
        // Between stops at the same place, it keeps its side.
        let index = index.clamp(before, after);
        self.stops.insert(index, stop);
        index
    }

    /// The color between two stops.
    pub fn color_at(&self, offset: f64) -> Color {
        let stops = &self.stops;
        let next = stops.partition_point(|stop| stop.offset <= offset);
        match (next.checked_sub(1).map(|last| stops[last]), stops.get(next)) {
            (Some(last), Some(next)) => {
                let share = ((offset - last.offset) / (next.offset - last.offset)) as f32;
                let mix = |from: f32, to: f32| from + (to - from) * share;
                Color::new([
                    mix(last.color.red, next.color.red),
                    mix(last.color.green, next.color.green),
                    mix(last.color.blue, next.color.blue),
                    mix(last.color.alpha, next.color.alpha),
                ])
            }
            (Some(only), None) => only.color,
            (None, Some(only)) => only.color,
            (None, None) => Color::hex(0),
        }
    }

    /// Leads from the gradient to a layer of this size.
    pub fn to_layer(&self, size: Size) -> Affine {
        Self::unit(size) * self.transform
    }

    /// The transform that `to_layer` turns into this one.
    pub fn from_layer(to_layer: Affine, size: Size) -> Affine {
        Self::unit(size).inverse() * to_layer
    }

    fn unit(size: Size) -> Affine {
        // A line has no height, but it can still have a gradient.
        let side = |length: f64| if length > 0.0 { length } else { 1.0 };
        Affine::scale_non_uniform(side(size.width), side(size.height))
    }

    pub(crate) fn is_valid(&self) -> bool {
        let is_stop =
            |stop: &GradientStop| (0.0..=1.0).contains(&stop.offset) && stop.color.is_finite();
        !self.stops.is_empty()
            && self.stops.iter().all(is_stop)
            && self.stops.is_sorted_by_key(|stop| stop.offset)
            && self.transform.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Point;

    #[test]
    fn a_gradient_grows_with_its_layer() {
        let gradient = Gradient {
            kind: GradientKind::Linear,
            stops: vec![],
            transform: Affine::IDENTITY,
        };
        let end =
            |width, height| gradient.to_layer(Size::new(width, height)) * Point::new(1.0, 0.5);
        assert_eq!(end(80.0, 40.0), Point::new(80.0, 20.0));
        assert_eq!(end(80.0, 0.0), Point::new(80.0, 0.5));
    }

    #[test]
    fn stops_are_sorted_and_inside() {
        let is_valid = |offsets: &[f64]| {
            let stop = |offset: &f64| GradientStop {
                offset: *offset,
                color: Color::hex(0),
            };
            let gradient = Gradient {
                kind: GradientKind::Radial,
                stops: offsets.iter().map(stop).collect(),
                transform: Affine::IDENTITY,
            };
            gradient.is_valid()
        };
        assert!(is_valid(&[0.0, 0.5, 0.5, 1.0]));
        assert!(!is_valid(&[]));
        assert!(!is_valid(&[0.5, 0.2]));
        assert!(!is_valid(&[0.5, 1.2]));
        assert!(!is_valid(&[f64::NAN]));
    }
}
