//! How a connector is drawn: its line with round corners, the arrows and the text.

use draftnook_doc::kurbo::{self, BezPath, ParamCurve, Rect, Size};
use draftnook_doc::{Document, LineEnd, Node, NodeId};
use draftnook_text::Fonts;

use crate::shapes::widest;

/// How round the corners are.
const CORNER_RADIUS: f64 = 8.0;
/// Between the line and its text.
const LABEL_GAP: f64 = 6.0;

/// What is drawn for a connector.
pub(crate) struct Line {
    pub path: BezPath,
    /// Around its text.
    pub label: Rect,
}

/// `node` is the measured layer, and the result is in its coordinates.
pub(crate) fn line(document: &Document, id: NodeId, node: &Node, fonts: &Fonts) -> Option<Line> {
    let connector = node.connector()?;
    let saved = document.node(id)?.transform.to_affine(Size::ZERO);
    let to_box = node.transform.to_affine(node.size).inverse() * saved;
    let points: Vec<_> = document
        .route(id)?
        .into_iter()
        .map(|p| to_box * p)
        .collect();
    let segments = points
        .windows(2)
        .map(|ends| kurbo::Line::new(ends[0], ends[1]));
    let segments: Vec<_> = segments.collect();
    let longest = segments
        .iter()
        .max_by(|a, b| a.length().total_cmp(&b.length()));
    let size = fonts.layout(&connector.text, Size::ZERO).size;
    let label = Rect::from_center_size(longest?.midpoint(), size);
    let gap = match connector.text.text.is_empty() {
        true => Rect::ZERO,
        false => label.inflate(LABEL_GAP, 0.0),
    };
    let mut path = BezPath::new();
    path.move_to(segments.first()?.p0);
    for (index, segment) in segments.iter().enumerate() {
        // Every corner takes a part of the lines at both of its sides.
        let rounded = |other: Option<&kurbo::Line>| {
            other.map_or(0.0, |other| {
                let shorter = segment.length().min(other.length());
                CORNER_RADIUS.min(shorter / 2.0) / segment.length()
            })
        };
        let next = segments.get(index + 1);
        let before = index.checked_sub(1).and_then(|index| segments.get(index));
        let straight = segment.subsegment(rounded(before)..1.0 - rounded(next));
        for (from, to) in outside(straight, gap) {
            if from > 0.0 {
                path.move_to(straight.eval(from));
            }
            path.line_to(straight.eval(to));
        }
        if let Some(next) = next {
            // The text can hide the end of this line.
            path.move_to(straight.p1);
            let radius = CORNER_RADIUS.min(segment.length().min(next.length()) / 2.0);
            path.quad_to(segment.p1, next.eval(radius / next.length()));
        }
    }
    let head = 4.0 * widest(&node.strokes);
    let ends = [segments.first()?.reversed(), *segments.last()?];
    for (cap, line) in connector.caps.iter().zip(ends) {
        let length = line.length();
        if *cap == LineEnd::Arrow && length > 0.0 {
            let back = (line.p0 - line.p1) / length * head;
            path.move_to(line.p1 + back + back.turn_90());
            path.line_to(line.p1);
            path.line_to(line.p1 + back - back.turn_90());
        }
    }
    Some(Line { path, label })
}

/// The parts of a line that do not cross the area, from 0 to 1.
fn outside(line: kurbo::Line, area: Rect) -> Vec<(f64, f64)> {
    let mut inside = (0.0_f64, 1.0_f64);
    let direction = line.p1 - line.p0;
    for (start, direction, min, max) in [
        (line.p0.x, direction.x, area.x0, area.x1),
        (line.p0.y, direction.y, area.y0, area.y1),
    ] {
        if direction != 0.0 {
            let (a, b) = ((min - start) / direction, (max - start) / direction);
            inside = (inside.0.max(a.min(b)), inside.1.min(a.max(b)));
        } else if !(min..=max).contains(&start) {
            return vec![(0.0, 1.0)];
        }
    }
    if inside.0 >= inside.1 {
        return vec![(0.0, 1.0)];
    }
    let rest = [(0.0, inside.0), (inside.1, 1.0)].into_iter();
    rest.filter(|(from, to)| from < to).collect()
}
