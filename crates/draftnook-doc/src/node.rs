use kurbo::{Affine, Point, Rect, Size, Vec2};

use crate::{Color, NodeId, PageId};

/// One layer. Its ID is not stored here, because the document already files it there.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    pub parent: Parent,
    /// From back to front.
    pub children: Vec<NodeId>,
    pub transform: Transform,
    pub size: Size,
    /// From back to front.
    pub fills: Vec<Fill>,
    /// Top left, top right, bottom right, bottom left. They may be larger than the layer
    /// has room for. Drawing limits them, so they return when the layer grows.
    pub corner_radii: [f64; 4],
    pub kind: NodeKind,
}

impl Node {
    pub fn new(parent: Parent, name: impl Into<String>, rect: Rect, kind: NodeKind) -> Self {
        Self {
            name: name.into(),
            parent,
            children: vec![],
            transform: Transform::at(rect.origin()),
            size: rect.size(),
            fills: vec![],
            corner_radii: [0.0; 4],
            kind,
        }
    }

    pub fn rectangle(parent: Parent, name: impl Into<String>, rect: Rect, color: Color) -> Self {
        Self::shape(parent, name, rect, color, NodeKind::Rectangle)
    }

    pub fn shape(
        parent: Parent,
        name: impl Into<String>,
        rect: Rect,
        color: Color,
        kind: NodeKind,
    ) -> Self {
        Self {
            fills: vec![Fill::Solid(color)],
            ..Self::new(parent, name, rect, kind)
        }
    }

    /// A white frame that hides what sticks out of it.
    pub fn frame(parent: Parent, name: impl Into<String>, rect: Rect) -> Self {
        Self {
            fills: vec![Fill::Solid(Color::hex(0xFFFFFF))],
            ..Self::new(parent, name, rect, NodeKind::Frame { clip: true })
        }
    }
}

/// Where a layer lies: directly on a page, or inside another layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parent {
    Page(PageId),
    Node(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NodeKind {
    /// Holds other layers. With `clip`, everything outside its shape is hidden.
    Frame {
        clip: bool,
    },
    Rectangle,
    Ellipse {
        /// In degrees, clockwise from the right.
        start: f64,
        /// 360 is the full ellipse. Less leaves out a piece, like a pie.
        sweep: f64,
        /// The size of the hole, from 0 (none) to 1.
        inner_radius: f64,
    },
}

impl NodeKind {
    pub const FULL_ELLIPSE: Self = Self::Ellipse {
        start: 0.0,
        sweep: 360.0,
        inner_radius: 0.0,
    };

    pub(crate) fn is_valid(self) -> bool {
        match self {
            Self::Frame { .. } | Self::Rectangle => true,
            Self::Ellipse {
                start,
                sweep,
                inner_radius,
            } => start.is_finite() && sweep.abs() <= 360.0 && (0.0..=1.0).contains(&inner_radius),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fill {
    Solid(Color),
}

impl Fill {
    pub(crate) fn is_finite(&self) -> bool {
        let Self::Solid(color) = self;
        [color.red, color.green, color.blue, color.alpha]
            .iter()
            .all(|part| part.is_finite())
    }
}

/// Position, rotation and flip of a layer inside its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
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

    pub(crate) fn is_finite(&self) -> bool {
        self.position.is_finite() && self.rotation.is_finite()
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
        // Many small rounding errors would add up to numbers like 89.99999999999999.
        let round = |value: f64| (value * 1e9).round() / 1e9;
        Self {
            position: Point::new(round(position.x), round(position.y)),
            rotation: round(rotation),
            flip_x,
            flip_y: self.flip_y,
        }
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
