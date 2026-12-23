//! Whiteboards, and what makes them different from designs.

use serde::{Deserialize, Serialize};

use crate::{Document, Node, OpError, Prop, Subtree};

/// What a document is for. Everything else about it is the same, so all kinds share the
/// canvas, the file format and most of the layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DocumentKind {
    /// Screens and components.
    #[default]
    Design,
    /// A whiteboard for ideas and diagrams.
    Board,
}

impl DocumentKind {
    pub(crate) fn is_design(&self) -> bool {
        *self == Self::Design
    }

    /// What this kind of document is called in the app.
    pub fn name(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Board => "board",
        }
    }
}

impl Document {
    /// An empty document of this kind.
    pub fn of_kind(kind: DocumentKind) -> Self {
        let mut document = Self::new();
        document.kind = kind;
        document
    }

    pub fn kind(&self) -> DocumentKind {
        self.kind
    }

    /// Components and prototypes only exist in designs.
    pub(crate) fn check_belongs(&self, node: &Node) -> Result<(), OpError> {
        let is_for_design = node.component.is_some()
            || node.component_set.is_some()
            || node.instance().is_some()
            || !node.interactions.is_empty();
        match self.kind == DocumentKind::Board && is_for_design {
            true => Err(OpError::WrongDocument),
            false => Ok(()),
        }
    }

    pub(crate) fn check_prop_belongs(&self, prop: &Prop) -> Result<(), OpError> {
        let is_for_design = match prop {
            Prop::Component(new) | Prop::ComponentSet(new) => new.is_some(),
            Prop::Interactions(new) => !new.is_empty(),
            Prop::Kind(crate::NodeKind::Instance(_)) => true,
            _ => false,
        };
        match self.kind == DocumentKind::Board && is_for_design {
            true => Err(OpError::WrongDocument),
            false => Ok(()),
        }
    }

    /// Makes copied layers fit into this document. `None` if that is not possible.
    pub fn adapted(&self, mut subtree: Subtree) -> Option<Subtree> {
        if self.kind == DocumentKind::Board {
            for node in subtree.nodes.values_mut() {
                node.component = None;
                node.component_set = None;
                node.interactions.clear();
            }
        }
        let mut nodes = subtree.nodes.values();
        let belongs = nodes.all(|node| self.check_belongs(node).is_ok());
        belongs.then_some(subtree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Component, Interaction, Op, Parent, Trigger};
    use kurbo::Rect;

    #[test]
    fn a_board_has_no_components_and_no_prototypes() {
        let mut board = Document::of_kind(DocumentKind::Board);
        let page = Parent::Page(board.add_page("Page 1"));
        let frame = Node::frame(page, "Frame", Rect::new(0.0, 0.0, 10.0, 10.0));
        let node = board.add_node(frame.clone()).unwrap();
        for prop in [
            Prop::Component(Some(Component::default())),
            Prop::Interactions(vec![Interaction {
                trigger: Trigger::Click,
                actions: vec![],
            }]),
        ] {
            let refused = board.apply(Op::Set { node, prop });
            assert_eq!(refused, Err(OpError::WrongDocument));
        }
        let component = Node {
            component: Some(Component::default()),
            ..frame
        };
        assert_eq!(board.add_node(component.clone()), None);
        let id = board.reserve_id();
        let copy = board.adapted(Subtree::single(id, component)).unwrap();
        assert_eq!(copy.nodes[&id].component, None);
    }
}
