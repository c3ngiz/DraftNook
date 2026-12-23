//! The distances from the selection to another layer.

use draftnook_doc::Parent;
use draftnook_doc::kurbo::{Line, Point, Rect};

use crate::pick::PickMode;
use crate::{Editor, Tool};

impl Editor {
    /// Lines from the selection to the layer under the pointer, or else to the parent.
    pub fn distances(&self, screen: Point) -> Vec<Line> {
        if self.is_dragging() || self.is_typing() || self.tool != Tool::Move {
            return vec![];
        }
        let hit = self.pick(screen, PickMode::Click);
        let other = hit.filter(|id| !self.selection.contains(id)).or_else(|| {
            match self.document.node(*self.selection.first()?)?.parent {
                Parent::Node(parent) => Some(parent),
                Parent::Page(_) => None,
            }
        });
        let other = other.and_then(|id| self.scene().item(id));
        match (self.selection_box(), other) {
            (Some(area), Some(other)) => {
                let bounds = area.transform.transform_rect_bbox(area.size.to_rect());
                distances(bounds, other.bounds())
            }
            _ => vec![],
        }
    }
}

/// If the rectangles are beside each other, these are the gaps between them. If they
/// overlap, or if one lies inside the other, they are the distances of equal sides.
fn distances(a: Rect, b: Rect) -> Vec<Line> {
    let shared = a.intersect(b);
    let (beside, below) = (a.x1 <= b.x0 || b.x1 <= a.x0, a.y1 <= b.y0 || b.y1 <= a.y0);
    let y = if below {
        a.center().y
    } else {
        shared.center().y
    };
    let x = if beside {
        a.center().x
    } else {
        shared.center().x
    };
    let mut pairs = vec![];
    if beside {
        pairs.push((Point::new(a.x1.min(b.x1), y), Point::new(a.x0.max(b.x0), y)));
    }
    if below {
        pairs.push((Point::new(x, a.y1.min(b.y1)), Point::new(x, a.y0.max(b.y0))));
    }
    if !beside && !below {
        for (from, to) in [(a.x0, b.x0), (a.x1, b.x1)] {
            pairs.push((Point::new(from, y), Point::new(to, y)));
        }
        for (from, to) in [(a.y0, b.y0), (a.y1, b.y1)] {
            pairs.push((Point::new(x, from), Point::new(x, to)));
        }
    }
    let lines = pairs.into_iter().filter(|(from, to)| from != to);
    lines.map(|(from, to)| Line::new(from, to)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Rect = Rect::new(0.0, 0.0, 100.0, 40.0);

    fn lengths(b: Rect) -> Vec<(f64, f64)> {
        let lines = distances(A, b).into_iter();
        let lengths = lines.map(|line| line.p1 - line.p0);
        lengths
            .map(|vector| (vector.x.abs(), vector.y.abs()))
            .collect()
    }

    #[test]
    fn beside_there_are_gaps() {
        let right = Rect::new(130.0, 20.0, 200.0, 90.0);
        assert_eq!(lengths(right), [(30.0, 0.0)]);
        // The line runs at a height that both have.
        assert_eq!(distances(A, right)[0].p0.y, 30.0);
        assert_eq!(lengths(Rect::new(-50.0, 0.0, -20.0, 40.0)), [(20.0, 0.0)]);
        let corner = Rect::new(110.0, 60.0, 200.0, 90.0);
        assert_eq!(lengths(corner), [(10.0, 0.0), (0.0, 20.0)]);
    }

    #[test]
    fn inside_and_overlapping_the_sides_count() {
        let around = Rect::new(-10.0, -20.0, 130.0, 80.0);
        let expected = [(10.0, 0.0), (30.0, 0.0), (0.0, 20.0), (0.0, 40.0)];
        assert_eq!(lengths(around), expected);
        let overlapping = Rect::new(60.0, 0.0, 160.0, 30.0);
        assert_eq!(
            lengths(overlapping),
            [(60.0, 0.0), (60.0, 0.0), (0.0, 10.0)]
        );
        assert_eq!(lengths(A), []);
    }
}
