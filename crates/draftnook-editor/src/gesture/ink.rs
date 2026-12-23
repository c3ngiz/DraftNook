//! Drawing on a board by hand, and removing what was drawn.

use draftnook_doc::kurbo::Point;
use draftnook_doc::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Node, NodeId, NodeKind, Stroke,
};
use draftnook_vector::smooth;

use super::pen::fitted;
use super::{Action, INK, Tool};
use crate::Editor;

/// The first one is for new lines of the marker.
pub const INK_COLORS: [(&str, Color); 8] = [
    ("Black", INK),
    ("Red", Color::hex(0xE5484D)),
    ("Orange", Color::hex(0xF2762E)),
    ("Yellow", Color::hex(0xFFD93D)),
    ("Green", Color::hex(0x3DAA5C)),
    ("Blue", Color::hex(0x3E7BFA)),
    ("Purple", Color::hex(0x8E5CF7)),
    ("Pink", Color::hex(0xEC5FA8)),
];

/// How far beside a line the eraser still finds it, in screen pixels.
const ERASER_REACH: f64 = 8.0;

/// What a pen draws with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    pub color: Color,
    pub width: f64,
}

/// Each pen of a board keeps its own ink.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Inks {
    marker: Ink,
    highlighter: Ink,
}

impl Default for Inks {
    fn default() -> Self {
        Self {
            marker: Ink {
                color: INK_COLORS[0].1,
                width: 4.0,
            },
            highlighter: Ink {
                color: INK_COLORS[3].1,
                width: 16.0,
            },
        }
    }
}

impl Editor {
    /// `None` if the tool is no pen of a board.
    pub fn ink(&self) -> Option<Ink> {
        match self.tool {
            Tool::Marker => Some(self.inks.marker),
            Tool::Highlighter => Some(self.inks.highlighter),
            _ => None,
        }
    }

    /// Changes the ink of the current pen.
    pub fn set_ink(&mut self, ink: Ink) {
        match self.tool {
            Tool::Marker => self.inks.marker = ink,
            Tool::Highlighter => self.inks.highlighter = ink,
            _ => {}
        }
    }

    /// Adds a line through these points of the page. The tool stays, because a drawing has
    /// many lines.
    pub(super) fn finish_ink(&mut self, ink: Ink, points: &[Point]) {
        let line = smooth(points, self.smoothness / self.view.zoom());
        // A single click is no line.
        if line.elements().len() < 2 {
            return;
        }
        let (outline, area) = fitted(line, FillRule::NonZero);
        let parent = self.container_at(self.scene(), points[0], &[], false);
        let (name, blend) = match self.tool {
            Tool::Highlighter => ("Highlighter", Some(BlendMode::Multiply)),
            _ => ("Marker", None),
        };
        let stroke = Stroke {
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..Stroke::solid(ink.color, ink.width)
        };
        let node = Node {
            strokes: vec![stroke],
            blend,
            ..Node::new(parent, name, area, NodeKind::Path(outline))
        };
        let id = self.source.reserve_id();
        let ops = self.insert(id, node).into_iter().collect();
        self.commit(ops);
        self.selection.clear();
    }

    /// Adds the lines on the way to `now` to those that the eraser has touched.
    pub(super) fn erase(&mut self, now: Point) {
        let Some(gesture) = &self.gesture else {
            return;
        };
        let Action::Erase { lines } = &gesture.action else {
            return;
        };
        let mut lines = lines.clone();
        let steps = (gesture.now.distance(now) / ERASER_REACH).ceil().max(1.0);
        for step in 0..=steps as usize {
            let at = gesture.now.lerp(now, step as f64 / steps);
            let page = self.view.to_page(at);
            let reach = ERASER_REACH / self.view.zoom();
            // Several lines can lie on top of each other.
            while let Some(line) = gesture.before.hit_path(page, reach, &lines).last()
                && self.is_drawn(*line)
            {
                lines.push(*line);
            }
        }
        if let Some(gesture) = &mut self.gesture {
            gesture.now = now;
            gesture.action = Action::Erase { lines };
        }
        let ops = self.gesture_ops();
        self.preview(ops);
    }

    fn is_drawn(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        node.is_some_and(|node| matches!(node.kind, NodeKind::Path(_)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Size;
    use draftnook_doc::{Document, DocumentKind};

    fn draw(editor: &mut Editor, y: f64) {
        editor.pointer_down((100.0, y).into(), Modifiers::NONE);
        for step in 1..20 {
            let x = 100.0 + 20.0 * f64::from(step);
            editor.pointer_move((x, y + x.sin()).into(), Modifiers::NONE);
        }
        editor.pointer_up();
    }

    #[test]
    fn every_line_is_one_step() {
        let mut board = Editor::new(Document::of_kind(DocumentKind::Board));
        board.set_canvas_size(Size::new(1000.0, 800.0));
        let count = |board: &Editor| board.document().pages()[0].children.len();
        board.run(Command::MarkerTool);
        draw(&mut board, 100.0);
        draw(&mut board, 200.0);
        board.run(Command::HighlighterTool);
        draw(&mut board, 300.0);
        assert_eq!(count(&board), 3);
        board.run(Command::Undo);
        assert_eq!(count(&board), 2);
        board.run(Command::Redo);

        // It moves fast, so there are points on both sides of the lines only.
        board.run(Command::EraserTool);
        board.pointer_down((250.0, 150.0).into(), Modifiers::NONE);
        board.pointer_move((250.0, 400.0).into(), Modifiers::NONE);
        board.pointer_up();
        assert_eq!(count(&board), 1);
        board.run(Command::Undo);
        assert_eq!(count(&board), 3);
    }
}
