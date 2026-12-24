//! Which layers are selected, and how commands and clicks change that.

use std::collections::HashSet;

use draftnook_doc::{Node, NodeId, Parent};
use draftnook_scene::SceneItem;

use crate::Editor;
use crate::layout::arrange::in_page_order;

impl Editor {
    pub fn selection(&self) -> &[NodeId] {
        &self.selection
    }

    pub fn select(&mut self, node: NodeId) {
        self.finish_typing();
        self.selection = vec![node];
    }

    /// Adds a layer to the selection, or removes it. A layer and its parent are never
    /// selected together, because everything that happens to the parent includes it.
    pub fn toggle(&mut self, node: NodeId) {
        self.finish_typing();
        if let Some(index) = self.selection.iter().position(|id| *id == node) {
            self.selection.remove(index);
        } else {
            self.add_to_selection(node);
        }
    }

    pub(crate) fn add_to_selection(&mut self, node: NodeId) {
        let mut selection = std::mem::take(&mut self.selection);
        selection.retain(|id| {
            *id != node && !self.is_inside(*id, &[node]) && !self.is_inside(node, &[*id])
        });
        selection.push(node);
        self.selection = selection;
    }

    /// Whether one of the layers around this one is in `parents`.
    pub(crate) fn is_inside(&self, node: NodeId, parents: &[NodeId]) -> bool {
        self.has_around(node, |parent| parents.contains(&parent))
    }

    pub(crate) fn has_around(&self, node: NodeId, is_wanted: impl Fn(NodeId) -> bool) -> bool {
        let mut parents = self.document.with_parents(node).skip(1);
        parents.any(is_wanted)
    }

    /// The selection without layers whose parent is selected too, because everything
    /// that happens to the parent already includes them.
    pub(crate) fn top_selection(&self) -> Vec<NodeId> {
        let selected: HashSet<_> = self.selection.iter().copied().collect();
        let ids = self.selection.iter().copied();
        ids.filter(|id| !self.has_around(*id, |parent| selected.contains(&parent)))
            .collect()
    }

    /// The selection from back to front, without layers inside of other selected ones.
    pub(crate) fn ordered_selection(&self) -> Vec<NodeId> {
        in_page_order(&self.document, self.page, &self.top_selection())
    }

    pub(crate) fn selected_nodes(&self) -> impl Iterator<Item = &Node> {
        self.selection
            .iter()
            .filter_map(|id| self.document.node(*id))
    }

    /// The layers beside the selected ones. Without a selection, or with layers from several
    /// places, those of the page. Hidden and locked ones cannot be clicked either.
    pub(crate) fn selectable(&self) -> Vec<NodeId> {
        let mut nodes = self.siblings();
        nodes.retain(|id| self.is_selectable(*id));
        nodes
    }

    fn is_selectable(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        node.is_some_and(|node| node.visible && !node.locked)
    }

    /// Selects the layer after the selected ones, in the order from back to front. After the
    /// last one comes the first again.
    pub(crate) fn select_beside(&mut self, is_backwards: bool) {
        let mut siblings = self.siblings();
        if is_backwards {
            siblings.reverse();
        }
        let selected = siblings.iter().rposition(|id| self.selection.contains(id));
        siblings.rotate_left(selected.map_or(0, |last| last + 1));
        let Some(next) = siblings.into_iter().find(|id| self.is_selectable(*id)) else {
            return;
        };
        if self.document.slides().contains(&next) {
            return self.show_slide(next);
        }
        self.selection = vec![next];
        // Nobody would see what is selected now.
        let bounds = self.scene().item(next).map(SceneItem::bounds);
        if let Some(bounds) = bounds.filter(|bounds| !bounds.overlaps(self.visible_area())) {
            let center = self.canvas_size().to_rect().center();
            let distance = center - self.view.to_screen(bounds.center());
            self.view = self.view.pan_by(distance);
        }
    }

    /// Everything in the parent that `selectable` means.
    fn siblings(&self) -> Vec<NodeId> {
        let mut parents = self.selected_nodes().map(|node| node.parent);
        let parent = match parents.next() {
            Some(first) if parents.all(|parent| parent == first) => first,
            None if let Some(slide) = self.current_slide() => Parent::Node(slide),
            _ => Parent::Page(self.page),
        };
        self.document.children(parent).unwrap_or_default().to_vec()
    }

    pub(crate) fn selected_children(&self) -> Vec<NodeId> {
        self.selected_nodes()
            .flat_map(|node| node.children.clone())
            .collect()
    }

    pub(crate) fn selected_parents(&self) -> Vec<NodeId> {
        let mut parents = vec![];
        for node in self.selected_nodes() {
            if let Parent::Node(parent) = node.parent
                && !parents.contains(&parent)
            {
                parents.push(parent);
            }
        }
        parents
    }
}
