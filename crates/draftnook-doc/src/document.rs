use std::collections::BTreeMap;

use crate::{Node, Parent};

/// Identifies a layer. Unique within a document and never used again after deleting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageId(u64);

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    /// The layers directly on the page, from back to front.
    pub children: Vec<NodeId>,
}

/// Everything that is saved. The fields are private, so that parents and children
/// always agree with each other.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pages: Vec<Page>,
    // Unlike a HashMap, this always has the same order. Files and tests are repeatable.
    nodes: BTreeMap<NodeId, Node>,
    next_id: u64,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub fn add_page(&mut self, name: impl Into<String>) -> PageId {
        let id = PageId(self.take_id());
        self.pages.push(Page {
            id,
            name: name.into(),
            children: vec![],
        });
        id
    }

    /// Adds a layer in front of the others in its parent. Returns `None` and changes
    /// nothing if the parent does not exist or if the layer already lists children.
    pub fn add_node(&mut self, node: Node) -> Option<NodeId> {
        if !node.children.is_empty() {
            return None;
        }
        // Reserved only after the parent was found, so a failure really changes nothing.
        let id = NodeId(self.next_id);
        let siblings = match node.parent {
            Parent::Page(page) => {
                let page = self.pages.iter_mut().find(|other| other.id == page)?;
                &mut page.children
            }
            Parent::Node(parent) => &mut self.nodes.get_mut(&parent)?.children,
        };
        siblings.push(id);
        self.take_id();
        self.nodes.insert(id, node);
        Some(id)
    }

    fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;
    use kurbo::Rect;

    fn rectangle(parent: Parent) -> Node {
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        Node::rectangle(parent, "Rectangle", rect, Color::hex(0))
    }

    #[test]
    fn layers_are_listed_from_back_to_front() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let back = document.add_node(rectangle(Parent::Page(page))).unwrap();
        let front = document.add_node(rectangle(Parent::Page(page))).unwrap();
        let inside = document.add_node(rectangle(Parent::Node(back))).unwrap();
        assert_eq!(document.page(page).unwrap().children, [back, front]);
        assert_eq!(document.node(back).unwrap().children, [inside]);
    }

    #[test]
    fn a_missing_parent_changes_nothing() {
        let mut document = Document::new();
        document.add_page("Page 1");
        let before = document.clone();
        assert_eq!(document.add_node(rectangle(Parent::Page(PageId(99)))), None);
        assert_eq!(document.add_node(rectangle(Parent::Node(NodeId(99)))), None);
        assert_eq!(document, before);
    }

    #[test]
    fn every_id_is_new() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut ids = vec![page.0];
        for _ in 0..3 {
            ids.push(document.add_node(rectangle(Parent::Page(page))).unwrap().0);
            ids.push(document.add_page("Another page").0);
        }
        let count = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }
}
