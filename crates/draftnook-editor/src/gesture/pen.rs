//! Drawing a path point by point.
//!
//! Until the path is finished, it is not in the document. So the whole path becomes one
//! undo step, and undo can take back single points before.

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size, Vec2};
use draftnook_doc::{FillRule, Node, NodeKind, Op, Outline, Stroke};
use draftnook_vector::{Anchor, Contour, path};

use super::{Action, HANDLE_REACH, INK};
use crate::{Editor, Modifiers, Tool};

/// Sizes below this could not be saved. They only come from rounding errors.
const MIN_SIZE: f64 = 0.001;

/// What the canvas shows while a path is being drawn, all on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// With a preview of the part that the next click would add.
    pub line: BezPath,
    pub anchors: Vec<Anchor>,
}

impl Editor {
    /// `pointer` is where the next point would be, on the canvas.
    pub fn drawing(&self, pointer: Option<Point>, modifiers: Modifiers) -> Option<Drawing> {
        let anchors = self.pen.clone()?;
        let mut contour = Contour {
            anchors: anchors.clone(),
            is_closed: false,
        };
        if let Some(pointer) = pointer.filter(|_| self.gesture.is_none()) {
            let next = self.pen_point(pointer, modifiers);
            contour.anchors.push(Anchor::corner(next));
        }
        Some(Drawing {
            line: path(&[contour]),
            anchors,
        })
    }

    /// With Shift, the line from the last point only runs in steps of 45 degrees.
    fn pen_point(&self, screen: Point, modifiers: Modifiers) -> Point {
        let last = self.pen.as_ref().and_then(|anchors| anchors.last());
        if self.is_on_start(screen)
            && let Some(first) = self.pen.as_ref().and_then(|anchors| anchors.first())
        {
            return first.point;
        }
        match last.filter(|_| modifiers.shift) {
            Some(last) => last.point + in_steps(self.view.to_page(screen) - last.point),
            None => self.page_point(screen),
        }
    }

    /// Whether a click here closes the path.
    fn is_on_start(&self, screen: Point) -> bool {
        let reach = HANDLE_REACH / self.view.zoom();
        let page = self.view.to_page(screen);
        let anchors = self.pen.as_deref().unwrap_or_default();
        anchors.len() > 1 && anchors[0].point.distance(page) <= reach
    }

    pub(super) fn press_pen(&mut self, now: Point, modifiers: Modifiers) -> Action {
        self.selection.clear();
        let closes = self.is_on_start(now);
        if !closes {
            let point = self.pen_point(now, modifiers);
            let anchors = self.pen.get_or_insert_default();
            // A double-click must not leave two points in the same place.
            if anchors.last().is_none_or(|last| last.point != point) {
                anchors.push(Anchor::corner(point));
            }
        }
        Action::Pen { closes }
    }

    /// Takes back the last point.
    pub(crate) fn undo_pen(&mut self) {
        if let Some(anchors) = &mut self.pen {
            anchors.pop();
            if anchors.is_empty() {
                self.pen = None;
            }
        }
    }

    /// Adds the path to the document. A single point is not a path.
    pub(crate) fn finish_pen(&mut self, is_closed: bool) {
        let Some(anchors) = self.pen.take() else {
            return;
        };
        self.tool = Tool::Move;
        if anchors.len() < 2 {
            return;
        }
        let first = anchors[0].point;
        let contour = Contour { anchors, is_closed };
        let (outline, area) = fitted(path(&[contour]), FillRule::NonZero);
        let parent = self.container_at(self.scene(), first, &[], false);
        let node = Node {
            strokes: vec![Stroke::solid(INK, 1.0)],
            ..Node::new(parent, "Path", area, NodeKind::Path(outline))
        };
        let id = self.source.reserve_id();
        let ops: Vec<Op> = self.insert(id, node).into_iter().collect();
        self.commit(ops);
        self.select_new(vec![id]);
    }

    /// Ends a drawing whose tool was changed, no matter how.
    pub(crate) fn check_pen(&mut self) {
        if self.pen.is_some() && self.tool != Tool::Pen {
            let tool = self.tool;
            self.finish_pen(false);
            self.tool = tool;
        }
    }
}

/// The path so that it starts at (0, 0), and where its box was.
pub(super) fn fitted(path: BezPath, fill_rule: FillRule) -> (Outline, Rect) {
    let bounds = path.bounding_box();
    let length = |length: f64| if length < MIN_SIZE { 0.0 } else { length };
    let size = Size::new(length(bounds.width()), length(bounds.height()));
    let outline = Outline {
        path: Affine::translate(-bounds.origin().to_vec2()) * path,
        size,
        fill_rule,
    };
    (outline, Rect::from_origin_size(bounds.origin(), size))
}

/// The closest distance along one of eight directions.
fn in_steps(distance: Vec2) -> Vec2 {
    let step = std::f64::consts::FRAC_PI_4;
    let angle = (distance.atan2() / step).round() * step;
    let direction = Vec2::from_angle(angle);
    let along = direction * distance.dot(direction);
    // The sine of 180 degrees is not exactly 0.
    let tidy = |value: f64| (value * 1e6).round() / 1e6;
    Vec2::new(tidy(along.x), tidy(along.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use crate::gesture::tests::drag;
    use draftnook_doc::Document;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..NONE
    };

    fn empty() -> Editor {
        let mut editor = Editor::new(Document::new());
        editor.run(Command::PenTool);
        editor
    }

    fn click(editor: &mut Editor, at: (f64, f64), modifiers: Modifiers) {
        drag(editor, at, at, modifiers);
    }

    /// The path of the only layer on the page.
    fn drawn(editor: &Editor) -> String {
        let item = &editor.scene().items[0];
        (item.transform * &item.path).to_svg()
    }

    #[test]
    fn clicks_draw_an_open_or_a_closed_path() {
        for (end, expected) in [
            (None, "M10,10 L60,10 L60,40"),
            (Some((11.0, 9.0)), "M10,10 L60,10 L60,40 Z"),
        ] {
            let mut editor = empty();
            for point in [(10.0, 10.0), (60.0, 10.0), (60.0, 40.0)] {
                click(&mut editor, point, NONE);
            }
            assert!(editor.scene().items.is_empty());
            match end {
                Some(end) => click(&mut editor, end, NONE),
                None => editor.cancel(),
            }
            assert_eq!(drawn(&editor), expected);
            assert_eq!(editor.tool, Tool::Move);
            assert_eq!(editor.selection.len(), 1);
            editor.run(Command::Undo);
            assert!(editor.scene().items.is_empty());
            assert!(!editor.is_enabled(Command::Undo));
        }
    }

    #[test]
    fn a_single_point_leaves_nothing() {
        let mut editor = empty();
        click(&mut editor, (10.0, 10.0), NONE);
        click(&mut editor, (10.0, 10.0), NONE);
        editor.run(Command::SelectChildren);
        assert!(editor.scene().items.is_empty());
        assert!(!editor.is_enabled(Command::Undo));
    }

    #[test]
    fn undo_takes_back_the_last_point() {
        let mut editor = empty();
        for point in [(10.0, 10.0), (60.0, 10.0), (60.0, 40.0)] {
            click(&mut editor, point, NONE);
        }
        editor.run(Command::Undo);
        click(&mut editor, (10.0, 50.0), NONE);
        editor.run(Command::MoveTool);
        assert_eq!(drawn(&editor), "M10,10 L60,10 L10,50");
    }

    #[test]
    fn shift_allows_eight_directions() {
        for (to, expected) in [
            ((100.0, 8.0), (100.0, 0.0)),
            ((60.0, 40.0), (50.0, 50.0)),
            ((-100.0, 9.0), (-100.0, 0.0)),
        ] {
            let mut editor = empty();
            click(&mut editor, (0.0, 0.0), NONE);
            click(&mut editor, to, SHIFT);
            let anchors = editor.drawing(None, NONE).unwrap().anchors;
            assert_eq!(anchors[1].point, Point::from(expected));
        }
    }
}
