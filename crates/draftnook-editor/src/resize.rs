use draftnook_doc::kurbo::{Point, Rect, Size, Vec2};
use draftnook_doc::{Node, Transform};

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

/// Moves a handle by a distance in the coordinates of the layer. The opposite side stays
/// in place. Dragging past it flips the layer, so its size never becomes negative.
pub(crate) fn resize(start: &Node, handle: Handle, distance: Vec2) -> (Transform, Size) {
    let (x0, x1) = side(start.size.width, handle.x, distance.x);
    let (y0, y1) = side(start.size.height, handle.y, distance.y);
    let rect = Rect::new(x0, y0, x1, y1).abs();
    let size = rect.size();
    // Rotation turns around the center, so the new center decides about the position.
    let center = start.transform.to_affine(start.size) * rect.center();
    let transform = Transform {
        position: center - size.to_vec2() / 2.0,
        flip_x: start.transform.flip_x ^ (x1 < x0),
        flip_y: start.transform.flip_y ^ (y1 < y0),
        ..start.transform
    };
    (transform, size)
}

/// Where a side from 0 to `length` starts and ends after moving its handle.
fn side(length: f64, handle: i8, distance: f64) -> (f64, f64) {
    match handle {
        0 => (0.0, length),
        1 => (0.0, length + distance),
        _ => (distance, length),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Parent};

    fn layer() -> Node {
        let page = Parent::Page(Document::new().add_page("Page 1"));
        let rect = Rect::new(10.0, 20.0, 110.0, 60.0);
        Node::rectangle(page, "Rectangle", rect, Color::hex(0))
    }

    fn handle(x: i8, y: i8) -> Handle {
        Handle { x, y }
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
            let (transform, size) = resize(&layer(), handle(x, y), distance);
            let rect = Rect::from_origin_size(transform.position, size);
            assert_eq!(rect, expected, "handle {x}, {y}");
        }
    }

    #[test]
    fn dragging_past_the_opposite_side_flips() {
        let (transform, size) = resize(&layer(), handle(1, 0), Vec2::new(-130.0, 0.0));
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
        let (transform, size) = resize(&start, handle(1, 1), Vec2::new(40.0, 25.0));
        assert_eq!(size, Size::new(140.0, 65.0));
        let after = transform.to_affine(size) * Point::ZERO;
        assert!(before.distance(after) < 1e-9, "{before:?} {after:?}");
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
