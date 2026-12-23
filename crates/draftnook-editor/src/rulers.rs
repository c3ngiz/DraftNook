//! Rulers beside the canvas, and the lines that are dragged out of them.
//!
//! In all pairs here, 0 stands for x, so a vertical line, and 1 for y.

use draftnook_doc::kurbo::{Line, Point, Rect, Vec2};
use draftnook_doc::{Document, NodeId, Op, PageProp, Parent, Prop, RulerLines};

use draftnook_scene::SceneItem;

use crate::{Editor, Tool};

/// How wide a ruler is on the screen.
pub const RULER_SIZE: f64 = 20.0;
/// How close the pointer must be to a line, in screen pixels.
const REACH: f64 = 3.0;

/// One line that was dragged out of a ruler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RulerLine {
    /// The line moves with this frame, or belongs to the page.
    pub owner: Parent,
    pub axis: usize,
    /// Its place among the lines of the owner in this direction.
    pub index: usize,
    /// Measured from the owner.
    pub at: f64,
    /// On the page. One of a frame ends at its borders.
    pub line: Line,
}

/// A line that is being dragged.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DraggedLine {
    axis: usize,
    /// Where it was, or `None` for a new one.
    old: Option<(Parent, usize)>,
}

impl DraggedLine {
    /// Where it can move to on the screen.
    pub fn direction(self) -> Vec2 {
        match self.axis {
            0 => Vec2::new(1.0, 0.0),
            _ => Vec2::new(0.0, 1.0),
        }
    }
}

impl Editor {
    pub fn shows_rulers(&self) -> bool {
        self.shows_rulers
    }

    pub fn is_on_ruler(&self, screen: Point) -> bool {
        self.shows_rulers && (screen.x < RULER_SIZE || screen.y < RULER_SIZE)
    }

    /// Nothing while the rulers are hidden.
    pub fn ruler_lines(&self) -> Vec<RulerLine> {
        if !self.shows_rulers {
            return vec![];
        }
        let end = self.canvas_size().to_vec2().to_point();
        let [start, end] = [Point::ZERO, end].map(|corner| self.view.to_page(corner));
        let document = self.shown();
        let mut owners = vec![(Parent::Page(self.page), start, end)];
        if let Some(page) = document.page(self.page) {
            let frames = page.children.iter().filter(|id| self.has_ruler_lines(**id));
            owners.extend(frames.filter_map(|id| {
                let bounds = self.scene().item(*id)?.bounds();
                let end = Point::new(bounds.x1, bounds.y1);
                Some((Parent::Node(*id), bounds.origin(), end))
            }));
        }
        let mut all = vec![];
        for (owner, start, end) in owners {
            let from = match owner {
                Parent::Page(_) => Point::ZERO,
                Parent::Node(_) => start,
            };
            for (axis, lines) in lines_of(document, owner).iter().enumerate() {
                all.extend(lines.iter().enumerate().map(|(index, at)| RulerLine {
                    owner,
                    axis,
                    index,
                    at: *at,
                    line: match axis {
                        0 => Line::new((from.x + at, start.y), (from.x + at, end.y)),
                        _ => Line::new((start.x, from.y + at), (end.x, from.y + at)),
                    },
                }));
            }
        }
        all
    }

    /// Frames directly on the page, unless they are turned.
    fn has_ruler_lines(&self, id: NodeId) -> bool {
        let is_plain = self.document.origin(id).is_none();
        let node = self.document.node(id).filter(|_| is_plain);
        node.is_some_and(|node| node.is_frame() && node.visible && node.transform.rotation == 0.0)
    }

    /// Where layers can snap to lines, except to those of the dragged layers.
    pub(crate) fn ruler_edges(&self, ignored: &[NodeId]) -> [Vec<f64>; 2] {
        let mut edges = [vec![], vec![]];
        for line in self.ruler_lines() {
            let is_ignored = matches!(line.owner, Parent::Node(id) if ignored.contains(&id));
            if !is_ignored {
                let Point { x, y } = line.line.p0;
                edges[line.axis].push([x, y][line.axis]);
            }
        }
        edges
    }

    /// What a drag from here would move: a new line on a ruler, or an old one.
    pub(crate) fn ruler_line_at(&self, screen: Point) -> Option<DraggedLine> {
        if self.tool != Tool::Move || self.is_typing() {
            return None;
        }
        if self.is_on_ruler(screen) {
            let axis = match (screen.x < RULER_SIZE, screen.y < RULER_SIZE) {
                (true, true) => return None,
                (true, false) => 0,
                _ => 1,
            };
            return Some(DraggedLine { axis, old: None });
        }
        let page = self.view.to_page(screen);
        let reach = REACH / self.view.zoom();
        let found = self.ruler_lines().into_iter().rev().find(|line| {
            let (a, b) = (line.line.p0, line.line.p1);
            let area = Rect::from_points(a, b);
            area.inflate(reach, reach).contains(page)
        })?;
        Some(DraggedLine {
            axis: found.axis,
            old: Some((found.owner, found.index)),
        })
    }

    pub(crate) fn drag_ruler_line(&self, dragged: DraggedLine, now: Point) -> Vec<Op> {
        let DraggedLine { axis, old } = dragged;
        // Back on its ruler, the line is gone.
        let is_removed = [now.x, now.y][axis] < RULER_SIZE;
        let new = (!is_removed).then(|| {
            let page = self.view.to_page(now).round();
            let frames = self.scene().top_items().map(|(_, item)| item);
            // The last one lies in front of the others.
            let is_under =
                |item: &&SceneItem| self.has_ruler_lines(item.node) && item.bounds().contains(page);
            let frame = frames.filter(is_under).last();
            match frame {
                Some(frame) => {
                    let place = (page - frame.bounds().origin()).round();
                    (Parent::Node(frame.node), [place.x, place.y][axis])
                }
                None => (Parent::Page(self.page), [page.x, page.y][axis]),
            }
        });
        let mut ops = vec![];
        if let Some((owner, index)) = old {
            let mut lines = lines_of(&self.document, owner);
            if index < lines[axis].len() {
                lines[axis].remove(index);
            }
            if let Some((new_owner, at)) = new
                && new_owner == owner
            {
                lines[axis].insert(index.min(lines[axis].len()), at);
                return vec![set_lines(owner, lines)];
            }
            ops.push(set_lines(owner, lines));
        }
        if let Some((owner, at)) = new {
            let mut lines = lines_of(&self.document, owner);
            lines[axis].push(at);
            ops.push(set_lines(owner, lines));
        }
        ops
    }
}

fn lines_of(document: &Document, owner: Parent) -> RulerLines {
    let lines = match owner {
        Parent::Page(id) => document.page(id).map(|page| page.ruler_lines.clone()),
        Parent::Node(id) => document.node(id).map(|node| node.ruler_lines.clone()),
    };
    lines.unwrap_or_default()
}

fn set_lines(owner: Parent, lines: RulerLines) -> Op {
    match owner {
        Parent::Page(page) => Op::SetPage {
            page,
            prop: PageProp::RulerLines(lines),
        },
        Parent::Node(node) => Op::Set {
            node,
            prop: Prop::RulerLines(lines),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Size;
    use draftnook_doc::{Color, Node};

    fn drag(editor: &mut Editor, from: (f64, f64), to: (f64, f64)) {
        editor.pointer_down(from.into(), Modifiers::NONE);
        editor.pointer_move(to.into(), Modifiers::NONE);
        editor.pointer_up();
    }

    #[test]
    fn a_line_is_dragged_out_moved_and_put_back() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(100.0, 100.0, 300.0, 200.0);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let rect = Rect::new(400.0, 300.0, 440.0, 340.0);
        let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
        let layer = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(800.0, 600.0));
        editor.view = crate::View::default();
        let before = editor.document.clone();

        // Without rulers, this is a normal drag.
        drag(&mut editor, (5.0, 50.0), (350.0, 60.0));
        assert_eq!(editor.document, before);
        editor.run(Command::ToggleRulers);
        drag(&mut editor, (5.0, 50.0), (350.0, 60.0));
        let lines = editor.ruler_lines();
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].owner, lines[0].at), (page, 350.0));

        // A layer snaps to it.
        drag(&mut editor, (420.0, 320.0), (367.0, 420.0));
        let bounds = editor.scene().item(layer).unwrap().bounds();
        assert_eq!(bounds.x0, 350.0);

        // Into the frame, which then owns it.
        drag(&mut editor, (350.0, 20.5), (150.0, 150.0));
        let lines = editor.ruler_lines();
        assert_eq!((lines[0].owner, lines[0].at), (Parent::Node(frame), 50.0));
        assert_eq!(lines[0].line, Line::new((150.0, 100.0), (150.0, 200.0)));
        drag(&mut editor, (150.0, 150.0), (10.0, 150.0));
        assert!(editor.ruler_lines().is_empty());
        for _ in 0..4 {
            editor.run(Command::Undo);
        }
        assert_eq!(editor.document, before);
    }
}
