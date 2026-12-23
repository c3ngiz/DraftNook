//! Rectangles with round corners that begin softly, as on phones.

use draftnook_doc::kurbo::{BezPath, Point, Rect, Vec2};

/// The radii start at the top left and go clockwise. A normal round corner starts suddenly.
/// With `smoothing`, from 0 to 1, a longer curve leads into it, for up to twice the radius.
/// Large radii and long curves get as much as there is room for.
pub fn smooth_corners(rect: Rect, radii: [f64; 4], smoothing: f64) -> BezPath {
    // Half of the shorter side for every corner, so neighbors never overlap.
    let room = rect.width().min(rect.height()) / 2.0;
    let (left, top, right, bottom) = (rect.x0, rect.y0, rect.x1, rect.y1);
    // Each corner, and the direction in which the path reaches it.
    let corners = [
        (Point::new(left, top), Vec2::new(0.0, -1.0)),
        (Point::new(right, top), Vec2::new(1.0, 0.0)),
        (Point::new(right, bottom), Vec2::new(0.0, 1.0)),
        (Point::new(left, bottom), Vec2::new(-1.0, 0.0)),
    ];
    let mut path = BezPath::new();
    for ((corner, before), radius) in corners.into_iter().zip(radii) {
        let after = Vec2::new(-before.y, before.x);
        let radius = radius.min(room);
        // Measured from the corner, back along one side and on along the other one.
        let at = |back: f64, on: f64| corner - before * back + after * on;
        let length = (radius * (1.0 + smoothing)).min(room);
        if path.is_empty() {
            path.move_to(at(length, 0.0));
        } else {
            path.line_to(at(length, 0.0));
        }
        if radius <= 0.0 {
            continue;
        }
        let smoothing = length / radius - 1.0;
        // A part of the circle remains in the middle. The curves turn by this angle each.
        let angle = (45.0 * smoothing).to_radians();
        let (sin, cos) = angle.sin_cos();
        let (near, far) = (radius * (1.0 - cos), radius * (1.0 - sin));
        // The handles are in line with the side and with the start of the circle.
        let last = radius * (angle / 2.0).tan() * cos;
        let handle = (length - far - last) / 3.0;
        path.curve_to(
            at(length - 2.0 * handle, 0.0),
            at(far + last, 0.0),
            at(far, near),
        );
        let turn = std::f64::consts::FRAC_PI_2 - 2.0 * angle;
        if turn > 1e-9 {
            let handle = 4.0 / 3.0 * (turn / 4.0).tan() * radius;
            path.curve_to(
                at(far - handle * cos, near + handle * sin),
                at(near + handle * sin, far - handle * cos),
                at(near, far),
            );
        }
        path.curve_to(
            at(0.0, far + last),
            at(0.0, length - 2.0 * handle),
            at(0.0, length),
        );
    }
    path.close_path();
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{ParamCurve, Shape};

    const RECT: Rect = Rect::new(10.0, 20.0, 110.0, 80.0);

    #[test]
    fn without_smoothing_it_is_a_normal_round_rectangle() {
        for radii in [[10.0, 0.0, 30.0, 20.0], [500.0; 4]] {
            let path = smooth_corners(RECT, radii, 0.0);
            let normal = RECT.to_rounded_rect((radii[0], radii[1], radii[2], radii[3]));
            assert!((path.area() - normal.area()).abs() < 1.0, "{radii:?}");
            let normal = normal.to_path(0.01);
            for segment in path.segments() {
                let point = segment.eval(0.5);
                let near = normal.segments().map(|normal| {
                    use draftnook_doc::kurbo::ParamCurveNearest;
                    normal.nearest(point, 0.001).distance_sq
                });
                assert!(near.fold(f64::MAX, f64::min) < 0.01, "{point:?}");
            }
        }
    }

    #[test]
    fn neighboring_corners_never_overlap() {
        for radius in [5.0, 20.0, 29.0, 100.0] {
            for smoothing in [0.3, 0.6, 1.0] {
                let path = smooth_corners(RECT, [radius; 4], smoothing);
                let bounds = path.bounding_box();
                let is_same = |a: f64, b: f64| (a - b).abs() < 1e-6;
                assert!(is_same(bounds.x0, RECT.x0) && is_same(bounds.y1, RECT.y1));
                // Along the top, the path only goes to the right.
                let mut last = f64::MIN;
                for segment in path.segments().filter(|part| part.start().y < 50.0) {
                    let end = segment.end();
                    if end.y < 50.0 && end.x < 110.0 - 1e-6 {
                        assert!(end.x >= last - 1e-6, "{radius} {smoothing}");
                        last = end.x;
                    }
                }
            }
        }
    }

    #[test]
    fn a_smooth_corner_starts_earlier_and_keeps_its_middle() {
        let starts = |smoothing| {
            let path = smooth_corners(RECT, [10.0; 4], smoothing);
            path.segments().next().unwrap().start().y
        };
        assert_eq!((starts(0.0), starts(1.0)), (30.0, 40.0));
        // The middle of the round part, on the diagonal.
        let path = smooth_corners(RECT, [10.0; 4], 0.5);
        let middle = path.segments().nth(1).unwrap().eval(0.5);
        let distance = middle.distance(Point::new(20.0, 30.0));
        assert!((distance - 10.0).abs() < 0.01, "{distance}");
    }
}
