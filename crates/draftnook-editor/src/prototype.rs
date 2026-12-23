//! What the prototype tab needs to know about the page.

use draftnook_doc::{Action, NodeId};

use crate::Editor;

impl Editor {
    /// The layers that the action can lead to when it belongs to this layer.
    pub fn targets(&self, layer: NodeId, action: &Action) -> Vec<NodeId> {
        let document = &self.document;
        let own = document.screen_of(layer);
        match action {
            // Scrolling stays on the screen.
            Action::ScrollTo { .. } => {
                let layers = own.map(|own| document.with_descendants(own));
                let is_other = |id: &NodeId| Some(*id) != own && *id != layer;
                layers.into_iter().flatten().filter(is_other).collect()
            }
            Action::ChangeTo { .. } => {
                let mut found = vec![];
                for (around, set) in document.sets_around(layer) {
                    let shown = document.instance(around);
                    let now = shown.map_or(around, |shown| shown.component);
                    let variants = document.variants(set).into_iter();
                    found.extend(variants.map(|(id, _)| id).filter(|id| *id != now));
                }
                found
            }
            _ => {
                let mut screens = document.screens(self.page);
                screens.retain(|screen| Some(*screen) != own);
                screens
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Document, Node, Parent, Transition};

    #[test]
    fn only_screens_of_the_same_page_are_targets() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let other = Parent::Page(document.add_page("Page 2"));
        let mut add = |parent, name| {
            let node = Node::frame(parent, name, Rect::new(0.0, 0.0, 10.0, 10.0));
            document.add_node(node).unwrap()
        };
        let first = add(page, "First");
        let button = add(Parent::Node(first), "Button");
        let card = add(Parent::Node(first), "Card");
        let second = add(page, "Second");
        add(Parent::Node(second), "Inside");
        add(other, "Far");
        let editor = Editor::new(document);

        let transition = Transition::default();
        let target = None;
        let navigate = Action::Navigate { target, transition };
        assert_eq!(editor.targets(button, &navigate), [second]);
        let scroll = Action::ScrollTo { target, transition };
        assert_eq!(editor.targets(button, &scroll), [card]);
    }
}
