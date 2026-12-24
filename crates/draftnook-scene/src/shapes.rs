//! The outlines of rectangles, lines, stars and ellipses.

use draftnook_doc::kurbo::{BezPath, Ellipse, PathEl, Shape, Size, Vec2};
use draftnook_doc::{LineEnd, Node, NodeKind, Stroke, kurbo};

use crate::{Corners, TOLERANCE};

pub(crate) fn path(node: &Node) -> BezPath {
    let rect = node.size.to_rect();
    match &node.kind {
        NodeKind::Ellipse {
            start,
            sweep,
            inner_radius,
        } => ellipse(
            node.size,
            start.to_radians(),
            sweep.to_radians(),
            *inner_radius,
        ),
        NodeKind::Polygon { points } => star(node.size, *points, None),
        NodeKind::Star {
            points,
            inner_ratio,
        } => star(node.size, *points, Some(*inner_ratio)),
        NodeKind::Line { start, end } => line(node, *start, *end),
        // Clicks between the layers of a group do not hit it.
        // The shape of a boolean group is calculated elsewhere, if that is possible.
        NodeKind::Group | NodeKind::Boolean { .. } => BezPath::new(),
        NodeKind::Path(outline) => outline.stretched(node.size),
        // The component of an instance is missing here. With a shape, the instance can still
        // be found and removed. For the board, see `board::look`.
        NodeKind::Instance(_) | NodeKind::Text(_) | NodeKind::Board(_) => rect.to_path(TOLERANCE),
        NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Rectangle
            if node.corner_radii == [0.0; 4] =>
        {
            rect.to_path(TOLERANCE)
        }
        NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Rectangle => {
            Corners::of(node).path(rect)
        }
    }
}

pub(crate) fn widest(strokes: &[Stroke]) -> f64 {
    let widths = strokes.iter().map(|stroke| stroke.width);
    widths.fold(0.0, f64::max)
}

pub(crate) fn line(node: &Node, start: LineEnd, end: LineEnd) -> BezPath {
    let length = node.size.width;
    let head = 4.0 * widest(&node.strokes);
    let mut path = BezPath::new();
    path.move_to((0.0, 0.0));
    path.line_to((length, 0.0));
    // `back` leads from the tip back along the line.
    for (kind, tip, back) in [(start, 0.0, head), (end, length, -head)] {
        if kind == LineEnd::Arrow {
            path.move_to((tip + back, -head));
            path.line_to((tip, 0.0));
            path.line_to((tip + back, head));
        }
    }
    path
}

/// Without an inner ratio, this is a polygon.
fn star(size: Size, points: u32, inner_ratio: Option<f64>) -> BezPath {
    let center = size.to_rect().center();
    let step = std::f64::consts::TAU / f64::from(points);
    let corner = |angle: f64, ratio: f64| {
        // An angle of 0 is at the top.
        let direction = Vec2::new(angle.sin() * size.width, -angle.cos() * size.height);
        center + direction / 2.0 * ratio
    };
    let mut path = BezPath::new();
    path.move_to(corner(0.0, 1.0));
    for index in 0..points {
        let angle = f64::from(index) * step;
        if index > 0 {
            path.line_to(corner(angle, 1.0));
        }
        if let Some(ratio) = inner_ratio {
            path.line_to(corner(angle + step / 2.0, ratio));
        }
    }
    path.close_path();
    path
}

fn ellipse(size: Size, start: f64, sweep: f64, inner_radius: f64) -> BezPath {
    let center = size.to_rect().center();
    let radii = size.to_vec2() / 2.0;
    let full = sweep.abs() >= std::f64::consts::TAU;
    if full && inner_radius == 0.0 {
        return Ellipse::new(center, radii, 0.0).to_path(TOLERANCE);
    }
    let outer = kurbo::Arc::new(center, radii, start, sweep, 0.0);
    // The inner edge runs backwards. That is what makes it a hole.
    let inner = kurbo::Arc::new(center, radii * inner_radius, start + sweep, -sweep, 0.0);
    let inner = inner.to_path(TOLERANCE);
    let mut path = outer.to_path(TOLERANCE);
    if full {
        path.close_path();
        path.extend(inner.elements().iter().copied());
    } else if inner_radius == 0.0 {
        path.line_to(center);
    } else {
        // One outline that goes there on the outside and comes back on the inside.
        let mut elements = inner.elements().iter().copied();
        if let Some(PathEl::MoveTo(start)) = elements.next() {
            path.line_to(start);
        }
        path.extend(elements);
    }
    path.close_path();
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipses_can_be_pies_and_rings() {
        let hits = |start, sweep, inner_radius| {
            let path = ellipse(Size::new(100.0, 100.0), start, sweep, inner_radius);
            // Top left and bottom right of the center, and almost the center itself.
            [(30.0, 30.0), (70.0, 70.0), (49.9, 49.9)].map(|point| path.contains(point.into()))
        };
        let full = std::f64::consts::TAU;
        assert_eq!(hits(0.0, full, 0.0), [true, true, true]);
        assert_eq!(hits(0.0, full, 0.5), [true, true, false]);
        // A quarter from the right to the bottom.
        assert_eq!(hits(0.0, full / 4.0, 0.0), [false, true, false]);
        assert_eq!(hits(0.0, full / 4.0, 0.6), [false, false, false]);
        assert_eq!(hits(0.0, full / 4.0, 0.5), [false, true, false]);
    }
}
