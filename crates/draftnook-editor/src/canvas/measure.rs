//! The distances from the selection to another layer.

use draftnook_doc::NodeId;
use draftnook_doc::kurbo::{Line, Point, Rect};

use crate::canvas::pick::PickMode;
use crate::{Editor, Modifiers};

/// Distance lines from the selection to `target`, plus dashed extension guides for diagonal pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub target: NodeId,
    pub lines: Vec<Line>,
    pub guides: Vec<Line>,
}

impl Editor {
    /// Measures distances from the selection to the layer under `screen` (respecting `modifiers.ctrl`
    /// for deep `Option+Cmd` targeting), or falls back to the selected layer's parent.
    pub fn measure(&self, screen: Point, modifiers: Modifiers) -> Option<Measurement> {
        if self.is_dragging() || self.is_typing() || (!self.tool.selects() && !self.dev_mode) {
            return None;
        }
        let mode = if modifiers.ctrl {
            PickMode::Deepest
        } else {
            PickMode::Click
        };
        let hit = self.pick(screen, mode);
        let target = hit
            .filter(|id| !self.selection.contains(id))
            .or_else(|| self.document.node(*self.selection.first()?)?.parent.node())?;
        let area = self.selection_box()?;
        let other = self.scene().item(target)?;
        let (lines, guides) = distances_with_guides(area.bounds(), other.bounds());
        Some(Measurement {
            target,
            lines,
            guides,
        })
    }

    /// Lines from the selection to the layer under the pointer, or else to the parent.
    pub fn distances(&self, screen: Point) -> Vec<Line> {
        self.measure(screen, Modifiers::NONE)
            .map_or_else(Vec::new, |measurement| measurement.lines)
    }
}

/// If the rectangles are beside each other, these are the gaps between them. If they
/// overlap, or if one lies inside the other, they are the distances of equal sides.
/// Also returns dashed extension guides when `a` and `b` are diagonally separated.
fn distances_with_guides(a: Rect, b: Rect) -> (Vec<Line>, Vec<Line>) {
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
    let mut guides = vec![];
    if beside {
        let p0 = Point::new(a.x1.min(b.x1), y);
        let p1 = Point::new(a.x0.max(b.x0), y);
        pairs.push((p0, p1));
        if below {
            let bx = if b.x0 >= a.x1 { b.x0 } else { b.x1 };
            let by = if b.y0 >= a.y1 { b.y0 } else { b.y1 };
            guides.push(Line::new(Point::new(bx, y), Point::new(bx, by)));
        }
    }
    if below {
        let p0 = Point::new(x, a.y1.min(b.y1));
        let p1 = Point::new(x, a.y0.max(b.y0));
        pairs.push((p0, p1));
        if beside {
            let bx = if b.x0 >= a.x1 { b.x0 } else { b.x1 };
            let by = if b.y0 >= a.y1 { b.y0 } else { b.y1 };
            guides.push(Line::new(Point::new(x, by), Point::new(bx, by)));
        }
    }
    if !beside && !below {
        for (from, to) in [(a.x0, b.x0), (a.x1, b.x1)] {
            pairs.push((Point::new(from, y), Point::new(to, y)));
        }
        for (from, to) in [(a.y0, b.y0), (a.y1, b.y1)] {
            pairs.push((Point::new(x, from), Point::new(x, to)));
        }
    }
    let lines = pairs
        .into_iter()
        .filter(|(from, to)| from != to)
        .map(|(from, to)| Line::new(from, to))
        .collect();
    guides.retain(|line| line.p0 != line.p1);
    (lines, guides)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Node, Parent};

    const A: Rect = Rect::new(0.0, 0.0, 100.0, 40.0);

    fn lengths(b: Rect) -> Vec<(f64, f64)> {
        let (lines, _) = distances_with_guides(A, b);
        lines
            .into_iter()
            .map(|line| line.p1 - line.p0)
            .map(|vector| (vector.x.abs(), vector.y.abs()))
            .collect()
    }

    #[test]
    fn beside_there_are_gaps() {
        let right = Rect::new(130.0, 20.0, 200.0, 90.0);
        assert_eq!(lengths(right), [(30.0, 0.0)]);
        // The line runs at a height that both have.
        assert_eq!(distances_with_guides(A, right).0[0].p0.y, 30.0);
        assert!(distances_with_guides(A, right).1.is_empty());
        assert_eq!(lengths(Rect::new(-50.0, 0.0, -20.0, 40.0)), [(20.0, 0.0)]);
        let corner = Rect::new(110.0, 60.0, 200.0, 90.0);
        assert_eq!(lengths(corner), [(10.0, 0.0), (0.0, 20.0)]);
        assert_eq!(distances_with_guides(A, corner).1.len(), 2);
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

    #[test]
    fn option_cmd_measures_to_deep_nested_child() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let screen = document
            .add_node(Node::frame(
                page,
                "Screen",
                Rect::new(0.0, 0.0, 300.0, 200.0),
            ))
            .unwrap();
        let selected = document
            .add_node(Node::rectangle(
                Parent::Node(screen),
                "Selected",
                Rect::new(0.0, 0.0, 40.0, 40.0),
                Color::hex(0),
            ))
            .unwrap();
        let card = document
            .add_node(Node::frame(
                Parent::Node(screen),
                "Card",
                Rect::new(100.0, 0.0, 220.0, 100.0),
            ))
            .unwrap();
        let inner = document
            .add_node(Node::rectangle(
                Parent::Node(card),
                "Inner",
                Rect::new(20.0, 20.0, 60.0, 60.0),
                Color::hex(0),
            ))
            .unwrap();
        let mut editor = Editor::new(document);
        editor.select(selected);

        // Normal Option hover targets the outer Card (60px gap).
        let normal = editor
            .measure((140.0, 40.0).into(), Modifiers::NONE)
            .unwrap();
        assert_eq!(normal.target, card);
        assert_eq!((normal.lines[0].p1.x - normal.lines[0].p0.x).abs(), 60.0);

        // Option+Cmd deep hover targets the nested Inner rectangle (80px gap).
        let deep = editor
            .measure(
                (140.0, 40.0).into(),
                Modifiers {
                    ctrl: true,
                    ..Modifiers::NONE
                },
            )
            .unwrap();
        assert_eq!(deep.target, inner);
        assert_eq!((deep.lines[0].p1.x - deep.lines[0].p0.x).abs(), 80.0);
    }
}
