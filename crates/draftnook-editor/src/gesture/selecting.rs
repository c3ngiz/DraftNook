//! What a click or a frame around layers selects.

use draftnook_doc::kurbo::{Point, Rect};
use draftnook_doc::{Node, NodeId, NodeKind};
use draftnook_scene::Siblings;

use super::{Action, HIT_REACH, Modifiers};
use crate::Editor;
use crate::canvas::pick::{PickMode, pick};

impl Editor {
    /// The layer that a click at `screen` with `modifiers` would target, for live hover
    /// highlighting (including `Cmd/Ctrl` deep-select preview).
    pub fn hovered_layer(&self, screen: Point, modifiers: Modifiers) -> Option<NodeId> {
        if self.is_dragging() || self.is_typing() || (!self.tool.selects() && !self.dev_mode) {
            return None;
        }
        if !self.dev_mode
            && (self.is_on_ruler(screen)
                || self.resize_direction(screen).is_some()
                || self.rotates_at(screen)
                || self.has_direct_handle_at(screen))
        {
            return None;
        }
        let mode = if modifiers.ctrl {
            PickMode::Deepest
        } else {
            PickMode::Click
        };
        self.pick(screen, mode)
    }

    /// Every unlocked, visible layer covering `screen`, ordered front-to-back.
    pub fn layers_at(&self, screen: Point) -> Vec<NodeId> {
        self.scene()
            .hit_all(self.view.to_page(screen), HIT_REACH / self.view.zoom(), &[])
    }

    /// Selects what is under the pointer, so that it can be moved at once. Returns the
    /// selection for the case that this is only a click.
    pub(super) fn press(&mut self, hit: NodeId, shift: bool) -> Option<Vec<NodeId>> {
        let is_selected = self.selection.contains(&hit);
        match (shift, is_selected) {
            (true, true) => {
                let others = self.selection.iter().copied();
                Some(others.filter(|id| *id != hit).collect())
            }
            (true, false) => {
                self.toggle(hit);
                None
            }
            // All selected layers may be moved, but a click means only this one.
            (false, true) => Some(vec![hit]),
            (false, false) => {
                self.selection = vec![hit];
                None
            }
        }
    }

    /// Selects one level deeper. The two clicks before have already selected something.
    pub fn double_click(&mut self, screen: Point) {
        if self.is_typing() {
            self.select_around(false);
            return;
        }
        if self.path_edit.is_some() && self.tool.selects() && !self.is_dragging() {
            self.toggle_point(screen);
            return;
        }
        let is_editing = self.cropping.is_some() || self.path_edit.is_some();
        if !self.tool.selects() || self.is_dragging() || is_editing {
            return;
        }
        // On a text that is already selected, there is nothing deeper to select.
        let hit = self.pick(screen, PickMode::DoubleClick);
        self.selection = Vec::from_iter(hit);
        if self.dev_mode {
            return;
        }
        if let Some(id) = hit.filter(|id| self.can_crop(*id)) {
            self.start_crop(id);
        }
        if let Some(id) = hit.filter(|id| self.can_edit_path(*id)) {
            self.edit_path(id);
        }
        if let Some(id) = hit
            && let Some(part) = self.part_at(id, screen)
        {
            self.type_into_part(id, part, false);
            self.click_text(screen, false);
            self.stop_text_drag();
        }
    }

    /// While typing, this selects the entire paragraph.
    pub fn triple_click(&mut self) {
        self.select_around(true);
    }

    /// Before a context menu opens: selects the layer there, unless it is part of the
    /// selection already.
    pub fn select_at(&mut self, screen: Point) {
        self.finish_typing();
        let hit = self.pick(screen, PickMode::Click);
        if !hit.is_some_and(|id| self.selection.contains(&id)) {
            self.selection = Vec::from_iter(hit);
        }
    }

    pub(crate) fn pick(&self, screen: Point, mode: PickMode) -> Option<NodeId> {
        let path =
            self.scene()
                .hit_path(self.view.to_page(screen), HIT_REACH / self.view.zoom(), &[]);
        pick(&self.document, &path, mode, &self.selection)
    }

    /// The rectangle on the page that is being dragged to select layers.
    pub fn marquee(&self) -> Option<Rect> {
        let gesture = self.gesture.as_ref()?;
        let is_marquee = matches!(
            gesture.action,
            Action::Marquee { .. } | Action::PointMarquee { .. }
        );
        (is_marquee && gesture.moved).then(|| {
            let corner = |screen| self.view.to_page(screen);
            Rect::from_points(corner(gesture.start), corner(gesture.now))
        })
    }

    /// Selects what the marquee touches, in addition to `kept`. The marquee has to
    /// surround a frame on the page to select it, or else it selects what is inside.
    /// With `deep` (`Cmd/Ctrl+Drag`), descends recursively to select touched leaf layers.
    pub(super) fn select_marquee(&mut self, kept: Vec<NodeId>, deep: bool) {
        let Some(area) = self.marquee() else {
            return;
        };
        let mut found = vec![];
        if deep {
            self.touched_deep(self.scene().top_items(), area, &mut found);
        } else {
            self.touched(self.scene().top_items(), area, &mut found);
        }
        self.selection = kept;
        for id in found {
            self.add_to_selection(id);
        }
    }

    pub(super) fn touched(&self, items: Siblings, area: Rect, found: &mut Vec<NodeId>) {
        for (index, item) in items.filter(|(_, item)| !item.locked) {
            let node = self.document.node(item.node);
            if node.is_some_and(|node| node.kind == NodeKind::Section) {
                match area.union(item.bounds()) == area {
                    true => found.push(item.node),
                    false => self.touched(self.scene().children(index), area, found),
                }
                continue;
            }
            let is_frame =
                node.is_some_and(Node::is_frame) && self.document.instance(item.node).is_none();
            if !is_frame {
                found.extend(item.touches(area).then_some(item.node));
            } else if area.union(item.bounds()) == area {
                found.push(item.node);
            } else if item.touches(area) || !item.clip {
                let children = self.scene().children(index).map(|(_, child)| child);
                let touched = children.filter(|child| !child.locked && child.touches(area));
                found.extend(touched.map(|child| child.node));
            }
        }
    }

    fn touched_deep(&self, items: Siblings, area: Rect, found: &mut Vec<NodeId>) {
        for (index, item) in items.filter(|(_, item)| !item.locked) {
            if !item.touches(area) && item.clip {
                continue;
            }
            let mut children = self.scene().children(index).peekable();
            let has_children = children.peek().is_some();
            if has_children {
                let before = found.len();
                self.touched_deep(self.scene().children(index), area, found);
                if found.len() == before && item.touches(area) {
                    let is_section = self
                        .document
                        .node(item.node)
                        .is_some_and(|node| node.kind == NodeKind::Section);
                    if !is_section {
                        found.push(item.node);
                    }
                }
            } else if item.touches(area) {
                found.push(item.node);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::tests::NONE;
    use draftnook_doc::{Color, Document, Node, Parent};

    #[test]
    fn hovered_layer_switches_to_deepest_with_ctrl() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let outer = document
            .add_node(Node::frame(
                page,
                "Outer",
                Rect::new(0.0, 0.0, 200.0, 200.0),
            ))
            .unwrap();
        let inner_frame = document
            .add_node(Node::frame(
                Parent::Node(outer),
                "Card",
                Rect::new(20.0, 20.0, 120.0, 120.0),
            ))
            .unwrap();
        let leaf = document
            .add_node(Node::rectangle(
                Parent::Node(inner_frame),
                "Badge",
                Rect::new(10.0, 10.0, 50.0, 50.0),
                Color::hex(0),
            ))
            .unwrap();
        let editor = Editor::new(document);

        assert_eq!(
            editor.hovered_layer((40.0, 40.0).into(), NONE),
            Some(inner_frame)
        );
        assert_eq!(
            editor.hovered_layer((40.0, 40.0).into(), Modifiers { ctrl: true, ..NONE }),
            Some(leaf)
        );
    }

    #[test]
    fn cmd_marquee_selects_deep_nested_leaf_layers() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let outer = document
            .add_node(Node::frame(
                page,
                "Outer",
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ))
            .unwrap();
        let card = document
            .add_node(Node::frame(
                Parent::Node(outer),
                "Card",
                Rect::new(40.0, 40.0, 160.0, 160.0),
            ))
            .unwrap();
        let leaf = document
            .add_node(Node::rectangle(
                Parent::Node(card),
                "Leaf",
                Rect::new(20.0, 20.0, 60.0, 60.0),
                Color::hex(0),
            ))
            .unwrap();
        let mut editor = Editor::new(document);

        // Regular marquee inside Outer selects direct child Card.
        editor.pointer_down((10.0, 10.0).into(), NONE);
        editor.pointer_move((110.0, 110.0).into(), NONE);
        editor.pointer_up();
        assert_eq!(editor.selection(), &[card]);

        // Holding Cmd while dragging marquee from inside Outer selects nested Leaf directly.
        editor.selection.clear();
        let cmd = Modifiers { ctrl: true, ..NONE };
        editor.pointer_down((10.0, 10.0).into(), NONE);
        editor.pointer_move((110.0, 110.0).into(), cmd);
        editor.pointer_up();
        assert_eq!(editor.selection(), &[leaf]);

        // Starting Cmd+Drag marquee from empty canvas also selects nested Leaf directly.
        editor.selection.clear();
        editor.pointer_down((-10.0, -10.0).into(), cmd);
        editor.pointer_move((110.0, 110.0).into(), cmd);
        editor.pointer_up();
        assert_eq!(editor.selection(), &[leaf]);
    }
}
