//! The same path with fewer points.

use draftnook_doc::kurbo::simplify::{SimplifyOptLevel, SimplifyOptions, simplify_bezpath};
use draftnook_doc::kurbo::{BezPath, Line, ParamCurve, ParamCurveNearest, PathEl, PathSeg, Point};

use crate::{Contour, contours};

/// Bends of less than about six degrees are not kept as corners.
const CORNER: f64 = 0.1;

/// The same shape with fewer points, which may be off by `tolerance`. Corners stay.
pub fn simplified(all: &[Contour], tolerance: f64) -> Vec<Contour> {
    let simplify = |contour: &Contour| {
        let new = contours(&with_fewer_points(contour, tolerance));
        // Very small parts can disappear completely.
        let new = new.into_iter().next().filter(|new| new.anchors.len() > 1);
        let new = new.filter(|new| new.anchors.len() < contour.anchors.len());
        new.unwrap_or_else(|| contour.clone())
    };
    all.iter().map(simplify).collect()
}

fn with_fewer_points(contour: &Contour, tolerance: f64) -> BezPath {
    let mut path = BezPath::new();
    let segments = (0..contour.anchors.len()).filter_map(|index| contour.segment(index));
    let segments: Vec<_> = segments.collect();
    let Some(first) = segments.first() else {
        return path;
    };
    path.move_to(first.start());
    // The search for curves would make straight lines a little crooked.
    let is_line = |segment: &PathSeg| matches!(segment, PathSeg::Line(_));
    for run in segments.chunk_by(|a, b| is_line(a) == is_line(b)) {
        if is_line(&run[0]) {
            let mut points = vec![run[0].start()];
            points.extend(run.iter().map(|segment| segment.end()));
            add_lines(&points, tolerance, &mut path);
        } else {
            let options = SimplifyOptions::default()
                .angle_thresh(CORNER)
                .opt_level(SimplifyOptLevel::Optimize);
            let curves = BezPath::from_path_segments(run.iter().copied());
            let new = simplify_bezpath(curves, tolerance, &options);
            path.extend(new.into_iter().skip(1));
        }
    }
    if contour.is_closed {
        path.push(PathEl::ClosePath);
    }
    path
}

/// Leaves out points that are close to the line between their neighbors. The point that is
/// farthest away stays, and both halves are treated the same way (Douglas-Peucker).
fn add_lines(points: &[Point], tolerance: f64, path: &mut BezPath) {
    let [start, middle @ .., end] = points else {
        return;
    };
    let line = Line::new(*start, *end);
    let distances = middle
        .iter()
        .map(|point| line.nearest(*point, 1e-6).distance_sq.sqrt());
    let farthest = distances.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
    match farthest.filter(|(_, distance)| *distance > tolerance) {
        Some((index, _)) => {
            add_lines(&points[..index + 2], tolerance, path);
            add_lines(&points[index + 1..], tolerance, path);
        }
        None => path.line_to(*end),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path;
    use draftnook_doc::kurbo::{Affine, Circle, Rect, Shape};

    /// The largest distance from many points of the first path to the second one.
    fn distance(from: &BezPath, to: &BezPath) -> f64 {
        let points = from
            .segments()
            .flat_map(|segment| (0..8).map(move |step| segment.eval(f64::from(step) / 8.0)));
        let nearest = points.map(|point| {
            let all = to.segments().map(|s| s.nearest(point, 1e-6).distance_sq);
            all.fold(f64::INFINITY, f64::min).sqrt()
        });
        nearest.fold(0.0, f64::max)
    }

    #[test]
    fn the_shape_stays_within_the_tolerance() {
        // A circle and a rectangle, both with many points that are not needed.
        let mut circle = contours(&Circle::new((50.0, 50.0), 40.0).to_path(0.1)).remove(0);
        let mut square = contours(&Rect::new(0.0, 0.0, 30.0, 30.0).to_path(0.1)).remove(0);
        for contour in [&mut circle, &mut square] {
            for index in (0..contour.anchors.len()).rev() {
                contour.insert(index, 0.6);
                contour.insert(index, 0.3);
            }
        }
        let old = [circle, square];
        let shape = path(&old);
        for tolerance in [0.05, 0.5, 2.0] {
            let new = simplified(&old, tolerance);
            let points: Vec<_> = new.iter().map(|contour| contour.anchors.len()).collect();
            assert!(points[0] <= 6 && points[1] <= 5, "{points:?}");
            assert!(new.iter().all(|contour| contour.is_closed));
            let new = path(&new);
            let off = distance(&new, &shape).max(distance(&shape, &new));
            assert!(off <= tolerance, "{off} with a tolerance of {tolerance}");
        }
        // A tiny shape does not disappear.
        let tiny = contours(&(Affine::scale(0.001) * shape));
        assert_eq!(simplified(&tiny, 2.0).len(), 2);
    }
}
