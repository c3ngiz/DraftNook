//! The areas that the lines of a path enclose, for the paint bucket.

use draftnook_doc::kurbo::{BezPath, ParamCurve, Shape};
use draftnook_doc::{BooleanOperation, FillRule};

use crate::{combine, contours, path};

/// Slivers below this only come from rounding errors.
const MIN_AREA: f64 = 1e-3;

/// All parts into which the lines of a path cut its inside. They do not overlap. Two circles
/// that cross, for example, have three. `None` if they cannot be calculated.
///
/// shortcut: a line that crosses itself is one part, until someone needs its loops.
pub fn areas(lines: &BezPath) -> Option<Vec<BezPath>> {
    let mut areas: Vec<BezPath> = vec![];
    for contour in contours(lines) {
        let new = path(&[contour]);
        let combine = |operation, first: &BezPath, second: &BezPath| {
            let part = |path: &BezPath| (path.clone(), FillRule::NonZero);
            combine(operation, &[part(first), part(second)])
        };
        let mut rest = new.clone();
        let mut next = vec![];
        for area in &areas {
            next.push(combine(BooleanOperation::Intersect, area, &new)?);
            next.push(combine(BooleanOperation::Subtract, area, &new)?);
            rest = combine(BooleanOperation::Subtract, &rest, area)?;
        }
        // Makes sure that its direction is the same as for the others.
        next.push(combine(BooleanOperation::Union, &rest, &BezPath::new())?);
        areas = next.iter().flat_map(connected).collect();
    }
    Some(areas)
}

/// Cuts a combined shape into parts that do not touch. A hole belongs to the part around it.
fn connected(shape: &BezPath) -> Vec<BezPath> {
    let all: Vec<_> = contours(shape)
        .into_iter()
        .map(|contour| path(&[contour]))
        .filter(|path| path.area().abs() > MIN_AREA)
        .collect();
    // The direction tells holes from other lines, and the largest line cannot be a hole.
    let largest = all
        .iter()
        .map(Shape::area)
        .max_by(|a, b| a.abs().total_cmp(&b.abs()));
    let sign = largest.unwrap_or_default().signum();
    let (mut parts, holes): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|path| path.area().signum() == sign);
    // The smallest part around a hole is the right one.
    parts.sort_by(|a, b| a.area().abs().total_cmp(&b.area().abs()));
    for hole in holes {
        let bounds = hole.bounding_box();
        let around = |part: &&mut BezPath| {
            let outer = part.bounding_box();
            let is_larger = part.area().abs() > hole.area().abs();
            let middle = hole.segments().next().map(|segment| segment.eval(0.5));
            is_larger
                && outer.union(bounds) == outer
                && middle.is_some_and(|point| part.contains(point))
        };
        if let Some(part) = parts.iter_mut().find(around) {
            part.extend(hole);
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Circle, Rect};

    #[test]
    fn lines_cut_their_inside_into_areas() {
        let circle = |x: f64, radius: f64| Circle::new((x, 50.0), radius).to_path(1e-3);
        let square = |at: f64, size: f64| Rect::new(at, at, at + size, at + size).to_path(1e-3);
        for (lines, sizes) in [
            (vec![square(0.0, 10.0)], vec![100.0]),
            // The left, the middle and the right part.
            (
                vec![square(0.0, 10.0), square(5.0, 10.0)],
                vec![75.0, 25.0, 75.0],
            ),
            // A ring, and what is inside. Its hole does not get lost.
            (vec![square(0.0, 10.0), square(4.0, 2.0)], vec![96.0, 4.0]),
            // A bar that cuts a square into two parts outside of it.
            (
                vec![
                    square(0.0, 10.0),
                    Rect::new(4.0, -1.0, 6.0, 11.0).to_path(1e-3),
                ],
                vec![40.0, 40.0, 20.0, 2.0, 2.0],
            ),
        ] {
            let lines: BezPath = lines.into_iter().flatten().collect();
            let areas = areas(&lines).unwrap();
            let mut found: Vec<_> = areas.iter().map(|area| area.area().abs()).collect();
            let mut sizes = sizes;
            found.sort_by(f64::total_cmp);
            sizes.sort_by(f64::total_cmp);
            assert_eq!(found.len(), sizes.len(), "{found:?}");
            let is_near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-3;
            assert!(found.iter().zip(&sizes).all(is_near), "{found:?}");
        }
        let circles: BezPath = [circle(40.0, 20.0), circle(60.0, 20.0)]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(areas(&circles).unwrap().len(), 3);
    }
}
