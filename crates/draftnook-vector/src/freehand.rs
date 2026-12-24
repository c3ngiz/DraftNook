//! Turns a drawn line into smooth curves.

use draftnook_doc::kurbo::simplify::{SimplifyOptLevel, SimplifyOptions, simplify_bezpath};
use draftnook_doc::kurbo::{BezPath, Point};

/// How often the average with both neighbors is taken.
const PASSES: usize = 8;

/// Turns the points of a freehand line into a few curves, which are about `accuracy` away
/// from them at most.
pub fn smooth(points: &[Point], accuracy: f64) -> BezPath {
    let mut points = points.to_vec();
    points.dedup();
    let points = calm(&points, accuracy / 2.0);
    let options = SimplifyOptions::default().opt_level(SimplifyOptLevel::Optimize);
    simplify_bezpath(spline(&points), accuracy / 2.0, &options)
}

/// Removes the trembling of the hand. No point moves farther than `reach`, so corners stay.
fn calm(points: &[Point], reach: f64) -> Vec<Point> {
    let mut calm = points.to_vec();
    for _ in 0..PASSES {
        let last = calm.clone();
        for index in 1..points.len().saturating_sub(1) {
            let middle = last[index - 1].midpoint(last[index + 1]);
            let new = last[index].midpoint(middle);
            let distance = new - points[index];
            let part = (reach / distance.hypot()).min(1.0);
            calm[index] = points[index] + distance * part;
        }
    }
    calm
}

/// A curve through all points without a bend. The direction in a point is the one from the
/// point before to the point after it.
fn spline(points: &[Point]) -> BezPath {
    let mut path = BezPath::new();
    let Some(first) = points.first() else {
        return path;
    };
    path.move_to(*first);
    let at = |index: usize| points[index.min(points.len() - 1)];
    for index in 1..points.len() {
        let (from, to) = (at(index - 1), at(index));
        let before = at(index.saturating_sub(2));
        path.curve_to(
            from + (to - before) / 6.0,
            to - (at(index + 1) - from) / 6.0,
            to,
        );
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{ParamCurve, Vec2};

    #[test]
    fn a_drawn_circle_becomes_few_curves() {
        let center = Point::new(100.0, 100.0);
        // Once exact, and once as a trembling hand would draw it.
        for tremble in [0.0, 0.4] {
            let points: Vec<_> = (0..500)
                .map(|step| {
                    let angle = f64::from(step) / 500.0 * std::f64::consts::TAU;
                    let radius = 80.0 + tremble * f64::from(step * 7919 % 13 - 6) / 6.0;
                    center + Vec2::from_angle(angle) * radius
                })
                .collect();
            let path = smooth(&points, 1.0);
            let curves: Vec<_> = path.segments().collect();
            assert!(curves.len() < 20, "{} curves", curves.len());
            for curve in curves {
                for step in 0..=10 {
                    let point = curve.eval(f64::from(step) / 10.0);
                    let off = (point.distance(center) - 80.0).abs();
                    assert!(off < 1.0, "{off} px");
                }
            }
        }
    }

    #[test]
    fn short_lines_stay_as_they_are() {
        assert!(smooth(&[], 1.0).elements().is_empty());
        let points = [Point::ZERO, Point::ZERO, Point::new(10.0, 0.0)];
        let path = smooth(&points, 1.0);
        assert_eq!(path.segments().count(), 1);
        assert_eq!(path.segments().next().unwrap().end(), points[2]);
    }
}
