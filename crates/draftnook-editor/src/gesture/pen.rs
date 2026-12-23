//! Drawing a path point by point.
//!
//! Until the path is finished, it is not in the document. So the whole path becomes one
//! undo step, and undo can take back single points before.

use draftnook_doc::kurbo::{Affine, BezPath, Point, Rect, Shape, Size, Vec2};
use draftnook_doc::{FillRule, Node, NodeKind, Op, Outline, Parent, Stroke};
use draftnook_vector::{Anchor, Contour, contours, path, smooth};

use super::snapping::SNAP_REACH;
use super::{Action, HANDLE_REACH, INK};
use crate::snap::{self, Snap};
use crate::{Editor, Modifiers, Tool};

/// Sizes below this could not be saved. They only come from rounding errors.
const MIN_SIZE: f64 = 0.001;

/// What the canvas shows while a path is being drawn, all on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// With a preview of the part that the next click would add.
    pub line: BezPath,
    pub anchors: Vec<Anchor>,
    /// Where the next point is in line with others.
    pub snap: Snap,
}

/// The path that is being drawn. Like in `Drawing`, all points are on the page.
#[derive(Debug, Clone, Default)]
pub(crate) struct Pen {
    anchors: Vec<Anchor>,
    /// Set if the pen goes on with a line of the edited path.
    continued: Option<Continued>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Continued {
    pub contour: usize,
    /// The pen draws at the end, so a line that goes on at its start is turned around.
    pub is_reversed: bool,
    /// How many points there were before.
    points: usize,
}

impl Pen {
    /// How many points undo leaves in place.
    fn old_points(&self) -> usize {
        self.continued.map_or(0, |continued| continued.points)
    }
}

impl Editor {
    /// `pointer` is where the next point would be, on the canvas.
    pub fn drawing(&self, pointer: Option<Point>, modifiers: Modifiers) -> Option<Drawing> {
        if let Some(Action::Pencil { points }) = self.gesture.as_ref().map(|now| &now.action) {
            let anchors = points.iter().copied().map(Anchor::corner).collect();
            let line = Contour {
                anchors,
                is_closed: false,
            };
            return Some(Drawing {
                line: path(&[line]),
                anchors: vec![],
                snap: Snap::default(),
            });
        }
        let anchors = self.pen.clone()?.anchors;
        let mut contour = Contour {
            anchors: anchors.clone(),
            is_closed: false,
        };
        let mut snap = Snap::default();
        if let Some(pointer) = pointer.filter(|_| self.gesture.is_none()) {
            let next;
            (next, snap) = self.pen_point(pointer, modifiers);
            contour.anchors.push(Anchor::corner(next));
        }
        Some(Drawing {
            line: path(&[contour]),
            anchors,
            snap,
        })
    }

    /// With Shift, the line from the last point only runs in steps of 45 degrees.
    fn pen_point(&self, screen: Point, modifiers: Modifiers) -> (Point, Snap) {
        let anchors = self.pen_anchors();
        let last = anchors.last();
        if self.is_on_start(screen)
            && let Some(first) = anchors.first()
        {
            return (first.point, Snap::default());
        }
        match last.filter(|_| modifiers.shift) {
            Some(last) => {
                let distance = in_steps(self.view.to_page(screen) - last.point);
                (last.point + distance, Snap::default())
            }
            None => {
                let mut others: Vec<_> = anchors.iter().map(|anchor| anchor.point).collect();
                if let Some(edited) = self.edited_path() {
                    others.extend(edited.points().map(|(_, point)| point));
                }
                let point = self.page_point(screen);
                let snap = self.snap_to_points(point, &others, modifiers);
                (point + snap.offset, snap)
            }
        }
    }

    fn pen_anchors(&self) -> &[Anchor] {
        self.pen.as_ref().map_or(&[], |pen| &pen.anchors)
    }

    /// Snaps to the height and the side of other points, and to guides. Ctrl turns this
    /// off.
    pub(super) fn snap_to_points(
        &self,
        point: Point,
        others: &[Point],
        modifiers: Modifiers,
    ) -> Snap {
        if modifiers.ctrl {
            return Snap::default();
        }
        let area = |point: Point| Rect::from_points(point, point);
        let moving = snap::Moving {
            bounds: area(point),
            x: vec![point.x],
            y: vec![point.y],
        };
        let mut edges = self.ruler_edges(&[]);
        if let Parent::Node(frame) = self.container_at(self.scene(), point, &[], false)
            && let Some(frame) = self.scene().item(frame)
        {
            let guides = self.guide_edges(frame);
            for (all, new) in edges.iter_mut().zip(guides) {
                all.extend(new);
            }
        }
        let others: Vec<_> = others.iter().copied().map(area).collect();
        snap::snap(&moving, &others, &edges, SNAP_REACH / self.view.zoom())
    }

    /// Whether a click here closes the path.
    fn is_on_start(&self, screen: Point) -> bool {
        let reach = HANDLE_REACH / self.view.zoom();
        let page = self.view.to_page(screen);
        let anchors = self.pen_anchors();
        anchors.len() > 1 && anchors[0].point.distance(page) <= reach
    }

    pub(super) fn press_pen(&mut self, now: Point, modifiers: Modifiers) -> Action {
        if self.pen.is_none() {
            if self.continue_path(now) {
                return Action::Pen { closes: false };
            }
            // While a path is edited, a new line becomes a part of it.
            if self.path_edit.is_none() {
                self.selection.clear();
            }
        }
        let closes = self.is_on_start(now);
        if !closes {
            let point = self.pen_point(now, modifiers).0;
            let anchors = &mut self.pen.get_or_insert_default().anchors;
            // A double-click must not leave two points in the same place.
            match anchors.last_mut().filter(|last| last.point == point) {
                // After a curve, this lets the path go on as a corner.
                Some(last) => last.after = Vec2::ZERO,
                None => anchors.push(Anchor::corner(point)),
            }
        }
        Action::Pen { closes }
    }

    /// Goes on with an open line of the edited or selected path if one ends here.
    fn continue_path(&mut self, now: Point) -> bool {
        let Some((node, (contour, index))) = self.open_end_at(now) else {
            return false;
        };
        if self.path_edit.is_none() {
            self.edit_path(node);
        }
        let line = self.edited_path().map(|shown| {
            let line = shown.contours[contour].clone();
            on_other(line, shown.transform)
        });
        let Some(mut line) = line else {
            return false;
        };
        let is_reversed = index == 0;
        if is_reversed {
            line.reverse();
        }
        self.pen = Some(Pen {
            continued: Some(Continued {
                contour,
                is_reversed,
                points: line.anchors.len(),
            }),
            anchors: line.anchors,
        });
        true
    }

    /// Dragging pulls two handles out of the new point. With Alt, only the one toward the
    /// next point follows, so the path gets a bend.
    pub(super) fn drag_pen(&mut self, now: Point, modifiers: Modifiers, closes: bool) {
        let now = self.page_point(now);
        let Some(pen) = &mut self.pen else {
            return;
        };
        // The line that was already there keeps its shape.
        let is_old = pen.anchors.len() == pen.old_points();
        let anchor = match closes {
            true => pen.anchors.first_mut(),
            false => pen.anchors.last_mut(),
        };
        let Some(anchor) = anchor else {
            return;
        };
        let mut handle = now - anchor.point;
        if modifiers.shift {
            handle = in_steps(handle);
        }
        if closes {
            // The path already leaves this point in its own direction.
            anchor.before = -handle;
            return;
        }
        anchor.after = handle;
        if !modifiers.alt && !is_old {
            anchor.before = -handle;
        }
    }

    /// Takes back the last point.
    pub(crate) fn undo_pen(&mut self) {
        if let Some(pen) = &mut self.pen {
            pen.anchors.pop();
            if pen.anchors.is_empty() || pen.anchors.len() < pen.old_points() {
                self.pen = None;
            }
        }
    }

    /// Adds the path to the document. A single point is not a path.
    pub(crate) fn finish_pen(&mut self, is_closed: bool) {
        let Some(pen) = self.pen.take() else {
            return;
        };
        self.tool = Tool::Move;
        if !is_closed && pen.anchors.len() <= pen.old_points().max(1) {
            return;
        }
        let first = pen.anchors[0].point;
        let contour = Contour {
            anchors: pen.anchors,
            is_closed,
        };
        if self.path_edit.is_some() {
            return self.add_line(contour, pen.continued);
        }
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

    /// Adds a freehand line. Like a line of the pen, it is closed if it ends where it starts.
    pub(super) fn finish_pencil(&mut self, points: &[Point]) {
        let line = smooth(points, self.smoothness / self.view.zoom());
        let Some(Contour { anchors, .. }) = contours(&line).into_iter().next() else {
            return;
        };
        let reach = HANDLE_REACH / self.view.zoom();
        let length: f64 = points
            .windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .sum();
        let is_closed = anchors.len() > 2
            && length > 4.0 * reach
            && anchors[0].point.distance(anchors[anchors.len() - 1].point) <= reach;
        if self.path_edit.is_none() {
            self.selection.clear();
        }
        self.pen = Some(Pen {
            anchors,
            continued: None,
        });
        self.finish_pen(is_closed);
        // A drawing by hand has many lines.
        self.tool = Tool::Pencil;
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

/// The same line in other coordinates.
pub(super) fn on_other(line: Contour, transform: Affine) -> Contour {
    let linear = |handle: Vec2| (transform * handle.to_point()) - transform * Point::ZERO;
    let anchors = line.anchors.into_iter().map(|anchor| Anchor {
        point: transform * anchor.point,
        before: linear(anchor.before),
        after: linear(anchor.after),
    });
    Contour {
        anchors: anchors.collect(),
        ..line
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
pub(super) fn in_steps(distance: Vec2) -> Vec2 {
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
    use draftnook_doc::kurbo::PathEl;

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

    /// The path of the only layer on the page, with whole numbers.
    fn drawn(editor: &Editor) -> String {
        let item = &editor.scene().items[0];
        let round = |point: Point| point.round() + Vec2::ZERO;
        let elements = (item.transform * &item.path)
            .into_iter()
            .map(|part| match part {
                PathEl::MoveTo(end) => PathEl::MoveTo(round(end)),
                PathEl::LineTo(end) => PathEl::LineTo(round(end)),
                PathEl::CurveTo(a, b, end) => PathEl::CurveTo(round(a), round(b), round(end)),
                other => other,
            });
        elements.collect::<BezPath>().to_svg()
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
    fn dragging_draws_curves() {
        const ALT: Modifiers = Modifiers { alt: true, ..NONE };
        let mut editor = empty();
        drag(&mut editor, (0.0, 0.0), (30.0, 0.0), NONE);
        drag(&mut editor, (100.0, 100.0), (100.0, 130.0), NONE);
        editor.pointer_down((200.0, 0.0).into(), NONE);
        editor.pointer_move((200.0, 40.0).into(), NONE);
        editor.pointer_move((250.0, 0.0).into(), ALT);
        editor.pointer_up();
        let last = editor.drawing(None, NONE).unwrap().anchors[2];
        assert_eq!(last.before, Vec2::new(0.0, -40.0));
        assert_eq!(last.after, Vec2::new(50.0, 0.0));
        editor.run(Command::SelectChildren);
        let expected = "M0,0 C30,0 100,70 100,100 C100,130 200,-40 200,0";
        assert_eq!(drawn(&editor), expected);
    }

    #[test]
    fn the_pen_goes_on_at_both_ends() {
        for (start, expected) in [
            ((60.0, 10.0), "M10,10 L60,10 L60,40"),
            // The line keeps its direction.
            ((10.0, 10.0), "M60,40 L10,10 L60,10"),
        ] {
            let mut editor = empty();
            click(&mut editor, (10.0, 10.0), NONE);
            click(&mut editor, (60.0, 10.0), NONE);
            editor.cancel();
            let before = drawn(&editor);
            editor.run(Command::PenTool);
            click(&mut editor, start, NONE);
            click(&mut editor, (60.0, 40.0), NONE);
            // Only takes back the new points.
            for _ in 0..2 {
                editor.run(Command::Undo);
            }
            assert!(editor.pen.is_none());
            assert_eq!(drawn(&editor), before);
            click(&mut editor, start, NONE);
            click(&mut editor, (60.0, 40.0), NONE);
            editor.cancel();
            assert_eq!(drawn(&editor), expected);
            editor.run(Command::Undo);
            assert_eq!(drawn(&editor), before);
        }
    }

    #[test]
    fn several_lines_in_one_layer_can_be_joined() {
        let mut editor = empty();
        for line in [[(0.0, 0.0), (50.0, 0.0)], [(50.0, 50.0), (0.0, 50.0)]] {
            editor.run(Command::PenTool);
            for point in line {
                click(&mut editor, point, NONE);
            }
            editor.cancel();
            // The second line is drawn while the first one is edited.
            if editor.path_edit.is_none() {
                editor.run(Command::SelectChildren);
            }
        }
        assert_eq!(drawn(&editor), "M0,0 L50,0 M50,50 L0,50");
        assert_eq!(editor.scene().items.len(), 1);
        assert!(!editor.is_enabled(Command::JoinPoints));
        click(&mut editor, (50.0, 0.0), NONE);
        click(&mut editor, (50.0, 50.0), SHIFT);
        editor.run(Command::JoinPoints);
        assert_eq!(drawn(&editor), "M0,0 L50,0 L50,50 L0,50");
        click(&mut editor, (0.0, 0.0), NONE);
        click(&mut editor, (0.0, 50.0), SHIFT);
        editor.run(Command::JoinPoints);
        assert_eq!(drawn(&editor), "M0,0 L50,0 L50,50 L0,50 Z");
    }

    #[test]
    fn the_pencil_draws_a_closed_line() {
        let mut editor = empty();
        editor.run(Command::PencilTool);
        let at = |step: u32| {
            let angle = f64::from(step) / 60.0 * std::f64::consts::TAU;
            Point::new(100.0, 100.0) + Vec2::from_angle(angle) * 50.0
        };
        editor.pointer_down(at(0), NONE);
        for step in 1..60 {
            editor.pointer_move(at(step), NONE);
        }
        assert!(editor.scene().items.is_empty());
        editor.pointer_up();
        assert_eq!(editor.tool, Tool::Pencil);
        let drawn = drawn(&editor);
        assert!(drawn.ends_with('Z'), "{drawn}");
        assert!(drawn.matches('C').count() < 20, "{drawn}");
        // A click draws nothing, and one undo step is one line.
        click(&mut editor, (300.0, 300.0), NONE);
        editor.run(Command::Undo);
        assert!(editor.scene().items.is_empty());
    }

    #[test]
    fn points_snap_to_the_height_of_others() {
        let mut editor = empty();
        click(&mut editor, (0.0, 0.0), NONE);
        click(&mut editor, (100.0, 50.0), NONE);
        let ctrl = Modifiers { ctrl: true, ..NONE };
        for (modifiers, y) in [(NONE, 0.0), (ctrl, 4.0)] {
            click(&mut editor, (200.0, 4.0), modifiers);
            let anchors = editor.drawing(None, NONE).unwrap().anchors;
            assert_eq!(anchors[2].point, Point::new(200.0, y));
            editor.run(Command::Undo);
        }
        let hovered = editor.drawing(Some((200.0, 4.0).into()), NONE).unwrap();
        assert_eq!(hovered.snap.guides.len(), 1);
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
