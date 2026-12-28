//! The calculations for changing the size of a layer, also of a rotated one.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{Node, NodeKind, Transform};

use crate::Modifiers;

/// One of the eight places where a layer can be resized. -1 is left or top, 1 is right
/// or bottom, and 0 means that this direction does not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Handle {
    pub x: i8,
    pub y: i8,
}

impl Handle {
    /// `reach` is how far away the pointer may be. All coordinates are those of the layer.
    pub fn at(point: Point, size: Size, reach: f64) -> Option<Self> {
        if !size.to_rect().inflate(reach, reach).contains(point) {
            return None;
        }
        let side = |value: f64, length: f64| {
            // A small layer keeps some space in the middle, so it can still be moved.
            let inside = reach.min(length / 4.0);
            if value >= length - inside {
                1
            } else if value <= inside {
                -1
            } else {
                0
            }
        };
        let x = side(point.x, size.width);
        let y = side(point.y, size.height);
        ((x, y) != (0, 0)).then_some(Self { x, y })
    }
}

/// A line between two points. Shift allows only steps of 45 degrees.
pub(crate) fn line_between(start: Point, end: Point, modifiers: Modifiers) -> (Transform, Size) {
    let mut vector = end - start;
    if modifiers.shift {
        let step = std::f64::consts::FRAC_PI_4;
        let angle = (vector.atan2() / step).round() * step;
        vector = Vec2::from_angle(angle) * vector.hypot();
    }
    let size = Size::new(vector.hypot(), 0.0);
    // Rotation turns around the center.
    let center = start + vector / 2.0;
    let transform = Transform {
        rotation: vector.atan2().to_degrees(),
        ..Transform::at(center - size.to_vec2() / 2.0)
    };
    (transform, size)
}

/// Moves a handle by a distance in the coordinates of the layer. The opposite side stays
/// in place, or with Alt the center. Shift keeps the proportions. Dragging past the
/// opposite side flips the layer, so its size never becomes negative.
pub(crate) fn resize(
    start: (Transform, Size),
    handle: Handle,
    distance: Vec2,
    modifiers: Modifiers,
) -> (Transform, Size) {
    let (start, old_size) = start;
    let Size { width, height } = old_size;
    // From the center, both sides move, so the size changes twice as fast.
    let speed = if modifiers.alt { 2.0 } else { 1.0 };
    let mut new_width = width + f64::from(handle.x) * distance.x * speed;
    let mut new_height = height + f64::from(handle.y) * distance.y * speed;
    if modifiers.shift && width > 0.0 && height > 0.0 {
        let (x, y) = (new_width / width, new_height / height);
        let factor = match (handle.x, handle.y) {
            (0, _) => y.abs(),
            (_, 0) => x.abs(),
            _ => x.abs().max(y.abs()),
        };
        new_width = width * factor.copysign(x);
        new_height = height * factor.copysign(y);
    }
    let (x0, x1) = side(width, new_width, handle.x, modifiers.alt);
    let (y0, y1) = side(height, new_height, handle.y, modifiers.alt);
    let rect = Rect::new(x0, y0, x1, y1).abs();
    let size = rect.size();
    // Rotation turns around the center, so the new center decides about the position.
    let center = start.to_affine(old_size) * rect.center();
    let transform = Transform {
        position: center - size.to_vec2() / 2.0,
        flip_x: start.flip_x ^ (x1 < x0),
        flip_y: start.flip_y ^ (y1 < y0),
        ..start
    };
    (transform, size)
}

/// Whether the sides of a layer are neither horizontal nor vertical on the page.
pub(crate) fn is_turned(transform: Affine) -> bool {
    let [a, b, ..] = transform.as_coeffs();
    a.abs() > 1e-6 && b.abs() > 1e-6
}

/// The place of a layer after `scale`, which stretches and moves the page. `parent` leads
/// from the parent to the page. A rotated layer stays a rectangle, so it only follows
/// roughly.
pub(crate) fn scaled(node: &Node, parent: Affine, scale: Affine) -> (Transform, Size) {
    let old = node.transform.to_affine(node.size);
    let place = parent.inverse() * scale * parent * old;
    if matches!(node.kind, NodeKind::Line { .. }) {
        let end = Point::new(node.size.width, 0.0);
        return line_between(place * Point::ZERO, place * end, Modifiers::NONE);
    }
    // The first two pairs of numbers tell where the sides of a layer point to.
    let [a, b, c, d, ..] = place.as_coeffs();
    let (right, down) = (Vec2::new(a, b), Vec2::new(c, d));
    let size = Size::new(
        node.size.width * right.hypot(),
        node.size.height * down.hypot(),
    );
    let direction = match right.hypot() {
        0.0 => Vec2::from_angle(node.transform.rotation.to_radians()),
        length => right / length,
    };
    let turn = if place.determinant() < 0.0 { -1.0 } else { 1.0 };
    let center = place * node.size.to_rect().center();
    let [x, y] = [direction.x, direction.y];
    let straight = Affine::new([x, y, -y * turn, x * turn, 0.0, 0.0]);
    let corner = center - (straight * size.to_rect().center()).to_vec2();
    let affine = Affine::translate(corner.to_vec2()) * straight;
    (node.transform.with_affine(affine, size), size)
}

/// Where a side from 0 to `old` starts and ends when it gets a new length.
fn side(old: f64, new: f64, handle: i8, from_center: bool) -> (f64, f64) {
    match handle {
        1 if !from_center => (0.0, new),
        -1 if !from_center => (old - new, old),
        _ => ((old - new) / 2.0, f64::midpoint(old, new)),
    }
}

/// A direction or a distance, without the movement that is part of the transform.
pub(crate) fn turned(transform: Affine, by: Vec2) -> Vec2 {
    transform * by.to_point() - transform * Point::ZERO
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Parent};

    const NONE: Modifiers = Modifiers::NONE;

    fn layer() -> Node {
        let page = Parent::Page(Document::new().add_page("Page 1"));
        let rect = Rect::new(10.0, 20.0, 110.0, 60.0);
        Node::rectangle(page, "Rectangle", rect, Color::hex(0))
    }

    fn place(node: &Node) -> (Transform, Size) {
        (node.transform, node.size)
    }

    fn handle(x: i8, y: i8) -> Handle {
        Handle { x, y }
    }

    #[test]
    fn the_opposite_corner_stays_at_every_angle() {
        for step in 0..500 {
            let step = f64::from(step);
            let mut start = layer();
            start.transform.rotation = step * 37.7 % 360.0;
            start.transform.flip_x = step % 3.0 == 0.0;
            // Also far enough to turn the layer inside out.
            let distance = Vec2::new(step * 13.1 % 300.0 - 150.0, step * 7.3 % 200.0 - 100.0);
            for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
                let (transform, size) = resize(place(&start), handle(x, y), distance, NONE);
                let old = start.transform.to_affine(start.size);
                let fixed = |side: i8, length: f64| if side < 0 { length } else { 0.0 };
                let corner = Point::new(fixed(x, start.size.width), fixed(y, start.size.height));
                let expected = old * corner;
                let new = transform.to_affine(size);
                let Size { width, height } = size;
                let corners = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)];
                let mut distances =
                    corners.map(|corner| expected.distance(new * Point::from(corner)));
                distances.sort_by(f64::total_cmp);
                assert!(distances[0] < 1e-3, "step {step}, handle {x}, {y}");
            }
        }
    }

    #[test]
    fn every_handle_moves_only_its_sides() {
        let distance = Vec2::new(5.0, 7.0);
        for (x, y, expected) in [
            (-1, -1, Rect::new(15.0, 27.0, 110.0, 60.0)),
            (0, -1, Rect::new(10.0, 27.0, 110.0, 60.0)),
            (1, -1, Rect::new(10.0, 27.0, 115.0, 60.0)),
            (1, 0, Rect::new(10.0, 20.0, 115.0, 60.0)),
            (1, 1, Rect::new(10.0, 20.0, 115.0, 67.0)),
            (0, 1, Rect::new(10.0, 20.0, 110.0, 67.0)),
            (-1, 1, Rect::new(15.0, 20.0, 110.0, 67.0)),
            (-1, 0, Rect::new(15.0, 20.0, 110.0, 60.0)),
        ] {
            let (transform, size) = resize(place(&layer()), handle(x, y), distance, NONE);
            let rect = Rect::from_origin_size(transform.position, size);
            assert_eq!(rect, expected, "handle {x}, {y}");
        }
    }

    #[test]
    fn dragging_past_the_opposite_side_flips() {
        let (transform, size) = resize(place(&layer()), handle(1, 0), Vec2::new(-130.0, 0.0), NONE);
        assert_eq!(size, Size::new(30.0, 40.0));
        assert_eq!(transform.position, Point::new(-20.0, 20.0));
        assert!(transform.flip_x && !transform.flip_y);
    }

    #[test]
    fn the_opposite_corner_of_a_rotated_layer_stays() {
        let mut start = layer();
        start.transform.rotation = 30.0;
        start.transform.flip_x = true;
        let before = start.transform.to_affine(start.size) * Point::ZERO;
        let (transform, size) = resize(place(&start), handle(1, 1), Vec2::new(40.0, 25.0), NONE);
        assert_eq!(size, Size::new(140.0, 65.0));
        let after = transform.to_affine(size) * Point::ZERO;
        assert!(before.distance(after) < 1e-9, "{before:?} {after:?}");
    }

    #[test]
    fn shift_and_alt_work_alone_and_together() {
        let shift = Modifiers {
            shift: true,
            ..NONE
        };
        let alt = Modifiers { alt: true, ..NONE };
        let both = Modifiers {
            shift: true,
            alt: true,
            ..NONE
        };
        // The layer goes from (10, 20) to (110, 60).
        for (modifiers, x, y, expected) in [
            (shift, 1, 1, Rect::new(10.0, 20.0, 130.0, 68.0)),
            (alt, 1, 1, Rect::new(-10.0, 18.0, 130.0, 62.0)),
            (both, 1, 1, Rect::new(-10.0, 12.0, 130.0, 68.0)),
            (shift, 1, 0, Rect::new(10.0, 16.0, 130.0, 64.0)),
            (alt, 1, 0, Rect::new(-10.0, 20.0, 130.0, 60.0)),
            (both, 1, 0, Rect::new(-10.0, 12.0, 130.0, 68.0)),
        ] {
            let distance = Vec2::new(20.0, 2.0);
            let (transform, size) = resize(place(&layer()), handle(x, y), distance, modifiers);
            let rect = Rect::from_origin_size(transform.position, size);
            let difference = (rect.x0 - expected.x0).abs()
                + (rect.y0 - expected.y0).abs()
                + (rect.x1 - expected.x1).abs()
                + (rect.y1 - expected.y1).abs();
            assert!(difference < 1e-9, "{modifiers:?} {x} {y}: {rect:?}");
        }
    }

    #[test]
    fn lines_connect_their_points() {
        let start = Point::new(10.0, 10.0);
        let end = Point::new(40.0, 50.0);
        let (transform, size) = line_between(start, end, NONE);
        assert_eq!(size, Size::new(50.0, 0.0));
        let affine = transform.to_affine(size);
        assert!((affine * Point::ZERO).distance(start) < 1e-9);
        assert!((affine * Point::new(50.0, 0.0)).distance(end) < 1e-9);

        let shift = Modifiers {
            shift: true,
            ..NONE
        };
        let rotation = line_between(start, end, shift).0.rotation;
        assert!((rotation - 45.0).abs() < 1e-9, "{rotation}");
    }

    #[test]
    fn handles_are_found_near_the_edges() {
        let size = Size::new(100.0, 40.0);
        for (x, y, expected) in [
            (-3.0, -3.0, Some(handle(-1, -1))),
            (50.0, 3.0, Some(handle(0, -1))),
            (103.0, 20.0, Some(handle(1, 0))),
            (50.0, 20.0, None),
            (50.0, 50.0, None),
        ] {
            assert_eq!(Handle::at(Point::new(x, y), size, 6.0), expected);
        }
        let tiny = Handle::at(Point::new(5.0, 5.0), Size::new(10.0, 10.0), 6.0);
        assert_eq!(tiny, None, "the middle still moves the layer");
    }
}
