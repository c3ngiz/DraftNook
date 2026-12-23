//! All colors of the selected layers and of everything inside them.

use std::collections::BTreeMap;

use draftnook_doc::{Color, Document, Node, NodeId, Op, Prop};

use crate::Editor;

/// One color, no matter how often it is used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsedColor {
    /// Before the current drag.
    pub saved: Color,
    /// As it is visible now.
    pub shown: Color,
}

impl Editor {
    /// The most frequent color first. With another opacity, it is another color.
    pub fn selection_colors(&self) -> Vec<UsedColor> {
        let mut counts: BTreeMap<_, (usize, usize, UsedColor)> = BTreeMap::new();
        for id in self.selected_and_inside() {
            let colors = |document: &Document| document.node(id).map(Node::colors);
            let saved = colors(&self.document).unwrap_or_default();
            // While a color is dragged, it stays at its place.
            let shown = colors(self.shown()).unwrap_or_default();
            for (saved, shown) in saved.into_iter().zip(shown) {
                let place = counts.len();
                let color = UsedColor { saved, shown };
                let entry = counts.entry((saved.to_bytes(), saved.variable));
                entry.or_insert((0, place, color)).0 += 1;
            }
        }
        let mut colors: Vec<_> = counts.into_values().collect();
        colors.sort_by_key(|(count, place, _)| (std::cmp::Reverse(*count), *place));
        colors.into_iter().map(|(.., color)| color).collect()
    }

    /// Replaces the color wherever the selection uses it.
    pub fn replace_color(&self, old: Color, new: Color) -> Vec<Op> {
        let mut ops = vec![];
        for id in self.selected_and_inside() {
            let Some(before) = self.document.node(id) else {
                continue;
            };
            let mut node = before.clone();
            node.change_colors(|color| match is_same(color, old) {
                true => new,
                false => color,
            });
            let mut set = |prop| ops.push(Op::Set { node: id, prop });
            if node.fills != before.fills {
                set(Prop::Fills(node.fills));
            }
            if node.strokes != before.strokes {
                set(Prop::Strokes(node.strokes));
            }
            if node.effects != before.effects {
                set(Prop::Effects(node.effects));
            }
        }
        ops
    }

    /// Of the selection, only keeps the layers with this color, also those deep inside.
    pub fn select_color(&mut self, color: Color) {
        let mut found = self.selected_and_inside();
        found.retain(|id| {
            let colors = self.document.node(*id).map(Node::colors);
            let mut colors = colors.into_iter().flatten();
            colors.any(|other| is_same(other, color))
        });
        self.selection = found;
    }

    fn selected_and_inside(&self) -> Vec<NodeId> {
        let top = self.top_selection().into_iter();
        top.flat_map(|id| self.document.with_descendants(id))
            .collect()
    }
}

/// A color that only looks the same but belongs to a variable is another one.
fn is_same(a: Color, b: Color) -> bool {
    (a.to_bytes(), a.variable) == (b.to_bytes(), b.variable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Edit};
    use draftnook_doc::kurbo::{Rect, Vec2};
    use draftnook_doc::{
        Effect, EffectKind, Fill, Gradient, GradientKind, GradientStop, Paint, Parent, Shadow,
        Stroke,
    };

    const RED: Color = Color::hex(0xFF0000);
    const BLUE: Color = Color::hex(0x0000FF);

    /// Red is a fill of the frame, a stop of a gradient and a shadow. Half red is a stroke.
    fn editor() -> (Editor, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut frame = Node::frame(page, "Frame", rect);
        frame.fills = vec![Fill::solid(RED)];
        let frame = document.add_node(frame).unwrap();
        let mut child = Node::rectangle(Parent::Node(frame), "Child", rect, BLUE);
        let stop = |offset, color| GradientStop { offset, color };
        let stops = vec![stop(0.0, RED), stop(1.0, BLUE)];
        child.fills[0].paint = Paint::Gradient(Gradient::new(GradientKind::Linear, stops));
        child.strokes = vec![Stroke::solid(RED.with_alpha(0.5), 1.0)];
        child.effects = vec![Effect::new(EffectKind::DropShadow(Shadow {
            offset: Vec2::ZERO,
            blur: 1.0,
            spread: 0.0,
            color: RED,
        }))];
        let child = document.add_node(child).unwrap();
        let mut editor = Editor::new(document);
        editor.selection = vec![frame];
        (editor, child)
    }

    fn colors(editor: &Editor) -> Vec<[u8; 4]> {
        let colors = editor.selection_colors().into_iter();
        colors.map(|color| color.shown.to_bytes()).collect()
    }

    #[test]
    fn replaces_a_color_everywhere_in_one_step() {
        let (mut editor, child) = editor();
        let half = RED.with_alpha(0.5).to_bytes();
        let before = [RED.to_bytes(), BLUE.to_bytes(), half];
        assert_eq!(colors(&editor), before);

        // During a drag, the color passes another one of the list and stays separate.
        let ops = editor.replace_color(RED, BLUE);
        assert_eq!(ops.len(), 3);
        editor.edit(Some(Edit { ops, done: false }));
        assert_eq!(colors(&editor), [BLUE.to_bytes(), BLUE.to_bytes(), half]);
        let ops = editor.replace_color(RED, Color::hex(0));
        editor.edit(Some(Edit { ops, done: true }));
        assert_eq!(colors(&editor)[0], [0, 0, 0, 255]);
        editor.run(Command::Undo);
        assert_eq!(colors(&editor), before);

        editor.select_color(BLUE);
        assert_eq!(editor.selection, [child]);
    }
}
