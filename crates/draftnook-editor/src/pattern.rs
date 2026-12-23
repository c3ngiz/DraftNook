//! Filling one layer with repetitions of another one.

use draftnook_doc::{Fill, NodeId, NodeKind, Op, Paint, Prop};

use crate::Editor;
use crate::arrange::in_page_order;

impl Editor {
    /// The layer to fill and the layer to repeat, if exactly two are selected. A layer
    /// that contains the other one is refused, because the pattern would contain itself.
    pub(crate) fn pattern_pair(&self) -> Option<(NodeId, NodeId)> {
        let nodes = in_page_order(&self.document, self.page, &self.top_selection());
        let [back, front] = nodes[..] else {
            return None;
        };
        let has_fills = self.document.node(back)?.kind != NodeKind::Group;
        (has_fills && !self.document.draws(front, back)).then_some((back, front))
    }

    /// The pattern lies on the fills that are already there.
    pub(crate) fn fill_with_pattern(&mut self) {
        let Some((node, source)) = self.pattern_pair() else {
            return;
        };
        let Some(mut fills) = self.document.node(node).map(|node| node.fills.clone()) else {
            return;
        };
        fills.push(Fill {
            paint: Paint::Pattern {
                source,
                spacing: 0.0,
                scale: 1.0,
            },
            opacity: 1.0,
            visible: true,
        });
        let prop = Prop::Fills(fills);
        self.commit(vec![Op::Set { node, prop }]);
        self.selection = vec![node];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, PastePlace};
    use draftnook_doc::sample;

    fn pattern(editor: &Editor) -> Option<NodeId> {
        let node = editor.document.node(editor.selection[0])?;
        node.fills.last()?.pattern()
    }

    #[test]
    fn the_back_layer_repeats_the_front_layer() {
        let mut editor = Editor::new(sample::cards(2));
        let items = &editor.scene().items;
        let (back, front) = (items[0].node, items[1].node);
        editor.selection = vec![front, back];
        editor.run(Command::FillWithPattern);
        assert_eq!(editor.selection, [back]);
        assert_eq!(pattern(&editor), Some(front));

        // The other way around, both would contain themselves.
        editor.selection = vec![back, front];
        editor.run(Command::SendToBack);
        editor.selection = vec![front];
        editor.run(Command::SendToBack);
        editor.selection = vec![back, front];
        assert!(!editor.is_enabled(Command::FillWithPattern));
    }

    #[test]
    fn a_pattern_is_not_pasted_into_another_document() {
        let mut editor = Editor::new(sample::cards(2));
        let items = &editor.scene().items;
        let (back, front) = (items[0].node, items[1].node);
        editor.selection = vec![back, front];
        editor.run(Command::FillWithPattern);
        let alone = editor.copy().unwrap();
        editor.paste(&alone, PastePlace::Same);
        assert_eq!(pattern(&editor), Some(front));

        // There, the number of the source could belong to any other layer.
        let mut other = Editor::new(sample::cards(2));
        other.paste(&alone, PastePlace::Same);
        assert_eq!(pattern(&other), None);
    }
}
