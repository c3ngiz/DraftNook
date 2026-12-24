//! Where a layer lies in its parent, and how it is turned.

use kurbo::{Affine, Point, Size, Vec2};
use serde::{Deserialize, Serialize};

use crate::node::is_length;

/// Position, rotation and flip of a layer inside its parent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// The top left corner before rotating.
    pub position: Point,
    /// Clockwise, in degrees, around the center of the layer.
    pub rotation: f64,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Transform {
    pub fn at(position: Point) -> Self {
        Self {
            position,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let numbers = [self.position.x, self.position.y, self.rotation];
        numbers.iter().all(|number| is_length(number.abs()))
    }

    /// The reverse of `to_affine`. Different flips and rotations can look the same, so
    /// the vertical flip is taken from `self`. `affine` must not stretch or skew.
    #[must_use]
    pub fn with_affine(self, affine: Affine, size: Size) -> Self {
        let flip_x = (affine.determinant() < 0.0) != self.flip_y;
        let [a, b, ..] = affine.as_coeffs();
        let sign = if flip_x { -1.0 } else { 1.0 };
        let rotation = (sign * b).atan2(sign * a).to_degrees();
        let half = size.to_vec2() / 2.0;
        let position = affine * half.to_point() - half;
        Self {
            position: Point::new(round(position.x), round(position.y)),
            rotation: round(rotation),
            flip_x,
            flip_y: self.flip_y,
        }
    }

    /// Turned to this angle, which can be written in several ways: 270 becomes -90.
    #[must_use]
    pub fn with_rotation(self, degrees: f64) -> Self {
        let rotation = 180.0 - (180.0 - round(degrees)).rem_euclid(360.0);
        Self { rotation, ..self }
    }

    /// Whether the width still runs from left to right or back.
    pub fn is_upright(self) -> bool {
        self.rotation % 180.0 == 0.0
    }

    /// Where the top left corner of the box lies in the parent. A flip only changes what
    /// is inside of the box.
    pub fn corner(self, size: Size) -> Point {
        let half = size.to_vec2() / 2.0;
        let turned = Affine::rotate(self.rotation.to_radians()) * half.to_point();
        let corner = self.position + half - turned.to_vec2();
        Point::new(round(corner.x), round(corner.y))
    }

    #[must_use]
    pub fn with_corner(self, corner: Point, size: Size) -> Self {
        let position = self.position + (corner - self.corner(size));
        Self { position, ..self }
    }

    /// Converts a point inside the layer, where (0, 0) is its top left corner, into a
    /// point of the parent.
    pub fn to_affine(self, size: Size) -> Affine {
        let center = size.to_vec2() / 2.0;
        let sign = |flip| if flip { -1.0 } else { 1.0 };
        // Read from right to left: move the center to (0, 0), flip, rotate, move back.
        Affine::translate(self.position.to_vec2() + center)
            * Affine::rotate(self.rotation.to_radians())
            * Affine::scale_non_uniform(sign(self.flip_x), sign(self.flip_y))
            * Affine::translate(Vec2::ZERO - center)
    }
}

/// Many small rounding errors would add up to numbers like 89.99999999999999.
fn round(value: f64) -> f64 {
    (value * 1e9).round() / 1e9
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(actual: Point, expected: (f64, f64)) {
        let distance = actual.distance(expected.into());
        assert!(distance < 1e-9, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn a_plain_layer_starts_at_its_position() {
        let affine = Transform::at(Point::new(10.0, 20.0)).to_affine(Size::new(100.0, 40.0));
        assert_near(affine * Point::ZERO, (10.0, 20.0));
        assert_near(affine * Point::new(100.0, 40.0), (110.0, 60.0));
    }

    #[test]
    fn rotation_turns_around_the_center() {
        let transform = Transform {
            rotation: 90.0,
            ..Transform::at(Point::new(10.0, 20.0))
        };
        let affine = transform.to_affine(Size::new(100.0, 40.0));
        assert_near(affine * Point::new(50.0, 20.0), (60.0, 40.0));
        // Turned clockwise, the top left corner is now at the top right.
        assert_near(affine * Point::ZERO, (80.0, -10.0));
        assert_near(affine * Point::new(100.0, 0.0), (80.0, 90.0));
    }

    #[test]
    fn with_affine_reverses_to_affine() {
        let size = Size::new(100.0, 40.0);
        for rotation in [0.0, 30.0, 90.0, -170.0] {
            for (flip_x, flip_y) in [(false, false), (true, false), (false, true), (true, true)] {
                let transform = Transform {
                    position: Point::new(10.0, 20.0),
                    rotation,
                    flip_x,
                    flip_y,
                };
                let affine = transform.to_affine(size);
                assert_eq!(transform.with_affine(affine, size), transform);
            }
        }
    }

    #[test]
    fn four_quarter_turns_lead_back() {
        let size = Size::new(100.0, 40.0);
        let start = Transform::at(Point::new(10.5, 20.0));
        for step in [90.0, 45.0, -30.0] {
            let mut transform = start;
            for _ in 0..(360.0_f64 / step).abs() as usize {
                transform = transform.with_rotation(transform.rotation + step);
                assert!((-180.0..=180.0).contains(&transform.rotation));
                let corner = transform.corner(size);
                assert_near(transform.to_affine(size) * Point::ZERO, corner.into());
                let back = transform.with_corner((5.0, 6.0).into(), size).corner(size);
                assert_near(back, (5.0, 6.0));
            }
            assert_eq!(transform, start);
        }
        assert_eq!(start.with_rotation(270.0).rotation, -90.0);
        assert_eq!(start.with_rotation(-180.0).rotation, 180.0);
        assert_eq!(start.corner(size), start.position);
    }

    #[test]
    fn a_flip_happens_before_the_rotation() {
        let transform = Transform {
            rotation: 90.0,
            flip_x: true,
            ..Transform::at(Point::ZERO)
        };
        let affine = transform.to_affine(Size::new(100.0, 100.0));
        assert_near(affine * Point::ZERO, (100.0, 100.0));
    }
}
