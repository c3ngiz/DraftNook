//! Moving the ends of a progressive blur on the canvas.

use draftnook_doc::kurbo::{Line, Point};
use draftnook_doc::{EffectKind, Node, Op, Progress, Prop};

use super::{Action, Gesture, HANDLE_REACH};
use crate::{Editor, Tool};

/// The first progressive blur of a layer, and its place in the list of effects.
fn progress(node: &Node) -> Option<(usize, Progress)> {
    let mut effects = node.effects.iter().enumerate();
    effects.find_map(|(index, effect)| match effect.kind {
        EffectKind::LayerBlur(blur) | EffectKind::BackgroundBlur(blur) if effect.visible => {
            Some((index, blur.progress?))
        }
        _ => None,
    })
}

impl Editor {
    /// Where the blur starts and where it is complete, on the screen. Only for a single
    /// selected layer.
    pub fn blur_ends(&self) -> Option<Line> {
        let [id] = self.selection[..] else {
            return None;
        };
        let item = self.scene().item(id)?;
        let is_busy = self.is_typing() || self.stop_place().is_some() || self.path_edit.is_some();
        if self.tool != Tool::Move || is_busy || item.locked {
            return None;
        }
        let (_, progress) = progress(self.shown().node(id)?)?;
        let [start, end] = [progress.start, progress.end].map(|point| {
            let point = Point::new(point.x * item.size.width, point.y * item.size.height);
            self.view.to_screen(item.transform * point)
        });
        Some(Line::new(start, end))
    }

    pub(super) fn press_blur_end(&self, screen: Point) -> Option<Action> {
        let line = self.blur_ends()?;
        // The end is in front, if both are at the same place.
        let ends = [(line.p1, true), (line.p0, false)].into_iter();
        let mut near = ends.filter(|(point, _)| point.distance(screen) <= HANDLE_REACH);
        near.next().map(|(_, is_end)| Action::BlurEnd { is_end })
    }

    pub(super) fn drag_blur_end(&self, gesture: &Gesture, is_end: bool) -> Option<Vec<Op>> {
        let id = *self.selection.first()?;
        let item = gesture.before.item(id)?;
        let node = self.document.node(id)?;
        let (index, mut progress) = progress(node)?;
        let to_layer = |screen| item.transform.inverse() * self.view.to_page(screen);
        let distance = to_layer(gesture.now) - to_layer(gesture.start);
        let point = match is_end {
            true => &mut progress.end,
            false => &mut progress.start,
        };
        // A layer can be a line without a height.
        point.x += distance.x / item.size.width.max(1e-3);
        point.y += distance.y / item.size.height.max(1e-3);
        let mut effects = node.effects.clone();
        effects[index].kind.blur_mut()?.progress = Some(progress);
        let prop = Prop::Effects(effects);
        Some(self.without_bindings(Op::Set { node: id, prop }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Blur, Color, Document, Effect, Parent};

    #[test]
    fn both_ends_follow_the_pointer() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 200.0, 100.0);
        let mut node = Node::rectangle(page, "Glass", rect, Color::hex(0));
        node.effects = vec![Effect::new(EffectKind::BackgroundBlur(Blur {
            blur: 8.0,
            progress: Some(Progress {
                start: Point::new(0.5, 0.0),
                end: Point::new(0.5, 1.0),
            }),
        }))];
        // Upside down, so the start is at the bottom.
        node.transform.rotation = 180.0;
        let id = document.add_node(node).unwrap();
        let mut editor = Editor::new(document);
        assert_eq!(editor.blur_ends(), None);
        editor.selection = vec![id];
        let to_page = |point| editor.view.to_page(point);
        let line = editor.blur_ends().unwrap();
        assert!(to_page(line.p0).distance(Point::new(100.0, 100.0)) < 1e-9);
        let target = editor.view.to_screen(Point::new(50.0, 50.0));
        editor.pointer_down(line.p0, Modifiers::NONE);
        editor.pointer_move(target, Modifiers::NONE);
        editor.pointer_up();
        let moved = editor.blur_ends().unwrap();
        assert!(moved.p0.distance(target) < 1e-9);
        assert!(moved.p1.distance(line.p1) < 1e-9);
        editor.run(Command::Undo);
        assert_eq!(editor.blur_ends(), Some(line));
    }
}
