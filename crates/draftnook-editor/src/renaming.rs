//! New names for several layers at once.

use draftnook_doc::{NodeId, Op, Parent, Prop};

use crate::Editor;

/// How to make new names from the old ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Renaming {
    /// Only this part of the old name changes, wherever it is. Empty for the whole name.
    pub search: String,
    /// `{n}` stands for a number, and `{name}` for the old name.
    pub pattern: String,
    /// The first number.
    pub start: u32,
    /// Whether the lowest layer in the tree gets the first number.
    pub from_bottom: bool,
}

impl Renaming {
    /// `index` counts from the top of the tree, and `count` is the number of layers.
    fn name(&self, old: &str, index: usize, count: usize) -> String {
        let index = match self.from_bottom {
            true => count - 1 - index,
            false => index,
        };
        let number = (u64::from(self.start) + index as u64).to_string();
        // The old name goes last, because it could contain "{n}" itself.
        let text = self.pattern.replace("{n}", &number).replace("{name}", old);
        let new = match self.search.is_empty() {
            true => text,
            false => old.replace(&self.search, &text),
        };
        match new.trim() {
            "" => old.to_owned(),
            new => new.to_owned(),
        }
    }
}

impl Editor {
    /// The selected layers from the top of the tree to its bottom, with their old and new
    /// names. Layers inside of instances have the names of their component.
    pub fn new_names(&self, renaming: &Renaming) -> Vec<(NodeId, String, String)> {
        let layers = self.selection_in_tree();
        let count = layers.len();
        let names = layers.into_iter().enumerate().filter_map(|(index, id)| {
            let old = self.document.node(id)?.name.clone();
            let new = renaming.name(&old, index, count);
            Some((id, old, new))
        });
        names.collect()
    }

    pub fn rename_layers(&mut self, renaming: &Renaming) {
        let names = self.new_names(renaming).into_iter();
        let changed = names.filter(|(_, old, new)| old != new);
        let ops = changed.map(|(node, _, new)| Op::Set {
            node,
            prop: Prop::Name(new),
        });
        self.commit(ops.collect());
    }

    fn selection_in_tree(&self) -> Vec<NodeId> {
        let mut waiting = vec![Parent::Page(self.page)];
        let mut found = vec![];
        while let Some(parent) = waiting.pop() {
            let mut has_layout = false;
            if let Parent::Node(id) = parent {
                let node = self.document.node(id);
                has_layout = node.is_some_and(|node| node.auto_layout().is_some());
                if self.selection.contains(&id) && !self.document.is_inside_instance(id) {
                    found.push(id);
                }
            }
            // The last one is the next one. The tree starts with the front layer, except in
            // an auto layout.
            let children = self.document.children(parent).unwrap_or_default().iter();
            let start = waiting.len();
            waiting.extend(children.map(|id| Parent::Node(*id)));
            if has_layout {
                waiting[start..].reverse();
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{AutoLayout, Color, Direction, Document, Node};

    #[test]
    fn a_pattern_makes_a_name() {
        let renaming = |search: &str, pattern: &str| Renaming {
            search: search.to_owned(),
            pattern: pattern.to_owned(),
            start: 5,
            from_bottom: false,
        };
        for (search, pattern, old, expected) in [
            ("", "Card {n}", "Frame", "Card 6"),
            ("", "{name} {n}", "Frame {n}", "Frame {n} 6"),
            ("", " ", "Frame", "Frame"),
            ("Frame", "Card", "Big Frame", "Big Card"),
            (" copy", "", "Card copy", "Card"),
            ("Row", "Card", "Frame", "Frame"),
        ] {
            assert_eq!(renaming(search, pattern).name(old, 1, 3), expected);
        }
    }

    #[test]
    fn ten_layers_get_numbers_in_the_order_of_the_tree() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut row = Node::frame(page, "Row", rect);
        row.layout = Some(AutoLayout::new(Direction::Row));
        let row = document.add_node(row).unwrap();
        let mut add = |parent| {
            let node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let inside = [(); 5].map(|()| add(Parent::Node(row)));
        let outside = [(); 5].map(|()| add(page));
        let mut editor = Editor::new(document);
        for id in inside.iter().chain(&outside) {
            editor.add_to_selection(*id);
        }

        let mut renaming = Renaming {
            pattern: "{n}".to_owned(),
            start: 1,
            ..Renaming::default()
        };
        // The front layer is at the top, but an auto layout starts with its first one.
        let tree = outside.iter().rev().chain(&inside).copied();
        let tree: Vec<_> = tree.collect();
        let order: Vec<_> = (1..=10).map(|number| number.to_string()).collect();
        let names = |editor: &Editor| -> Vec<_> {
            let nodes = tree.iter().map(|id| editor.document.node(*id).unwrap());
            nodes.map(|node| node.name.clone()).collect()
        };
        editor.rename_layers(&renaming);
        assert_eq!(names(&editor), order);
        renaming.from_bottom = true;
        editor.rename_layers(&renaming);
        assert!(names(&editor).iter().eq(order.iter().rev()));
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert!(names(&editor).iter().all(|name| name == "Rectangle"));
    }
}
