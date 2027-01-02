//! Dragging layers, also into another frame or as a copy, and moving them with the arrow
//! keys.

use std::cmp::Ordering;

use draftnook_doc::kurbo::{Point, Vec2};
use draftnook_doc::{NodeId, NodeKind, Op, Parent, Prop, Transform};
use draftnook_scene::SceneItem;

use super::{Action, COPY_DISTANCE, Gesture, Moving};
use crate::Editor;
use crate::clipboard::copied_ids;
use crate::layout::arrange::Order;
use crate::layout::resize::turned;

impl Editor {
    /// The layers that would move if the drag ended now, and whether as copies. `None` with
    /// Alt if the copies would lie on their originals or very close to them.
    pub(super) fn dragged(&self) -> Option<(&Gesture, &Moving, bool)> {
        let gesture = self.gesture.as_ref().filter(|gesture| gesture.moved)?;
        let Action::Move(moving) = &gesture.action else {
            return None;
        };
        let copies = self.makes_copies(gesture, moving)?;
        Some((gesture, moving, copies))
    }

    fn makes_copies(&self, gesture: &Gesture, moving: &Moving) -> Option<bool> {
        if !gesture.modifiers.alt {
            return Some(false);
        }
        let is_far = gesture.now.distance(gesture.start) >= COPY_DISTANCE;
        // Snapping, or a high zoom with whole pixels, can lead back to the start.
        let is_away = || {
            self.insertion(gesture, moving).is_some()
                || self.move_snap(gesture, moving).offset.hypot() > 1e-6
        };
        (is_far && is_away()).then_some(true)
    }

    /// With Alt, the selection becomes the copies, and the originals stay.
    pub(super) fn prepare_copies(&mut self) {
        let Some(gesture) = &self.gesture else {
            return;
        };
        let Action::Move(moving) = &gesture.action else {
            return;
        };
        let copies = self.makes_copies(gesture, moving) == Some(true);
        if !copies {
            self.selection = moving.layers.clone();
            return;
        }
        if !moving.copies.is_empty() {
            self.selection = copied_ids(&moving.copies);
            return;
        }
        let layers = moving.layers.clone();
        let copies = self.copy_layers(&layers);
        self.selection = copied_ids(&copies);
        if let Some(gesture) = &mut self.gesture
            && let Action::Move(moving) = &mut gesture.action
        {
            moving.copies = copies;
        }
    }

    /// Moves the layers or their copies, and puts them into the frame under the pointer.
    pub(super) fn drag_layers(
        &self,
        gesture: &Gesture,
        moving: &Moving,
        distance: Vec2,
    ) -> Vec<Op> {
        let Some(copies) = self.makes_copies(gesture, moving) else {
            return vec![];
        };
        let target = match self.insertion(gesture, moving) {
            Some(insertion) => Some((insertion.parent, insertion.index)),
            None => {
                let parent = self.new_container(gesture, moving);
                parent.map(|parent| (parent, self.front_of(parent)))
            }
        };
        let ops = match target {
            _ if copies => self.insert_copies(&moving.copies, target, distance),
            Some((parent, index)) => self.move_into(&moving.layers, parent, index, distance),
            None => self.move_layers_by(&moving.layers, distance),
        };
        self.with_cells(gesture, moving, ops)
    }

    /// Whether the current drag is duplicating selected layers via Alt/Option.
    pub fn is_duplicating(&self) -> bool {
        self.dragged().is_some_and(|(.., copies)| copies)
    }

    /// Where a drag puts the selection. `None` if it ends in the frame where it started
    /// or while Space is held to suppress reparenting.
    pub(super) fn new_container(&self, gesture: &Gesture, moving: &Moving) -> Option<Parent> {
        if gesture.modifiers.space {
            return None;
        }
        let target = self.container(gesture, moving, gesture.now);
        let start = match self.layout_of(moving) {
            Some(layout) => layout,
            None => self.container(gesture, moving, gesture.start),
        };
        let is_old = |id: &NodeId| {
            let node = self.document.node(*id);
            node.is_some_and(|node| node.parent == target)
        };
        let force_nesting = gesture.modifiers.ctrl && target.node().is_some();
        ((target != start || force_nesting) && !moving.layers.iter().all(is_old)).then_some(target)
    }

    pub(super) fn container(&self, gesture: &Gesture, moving: &Moving, screen: Point) -> Parent {
        // A vector inside an icon or a group belongs to that container, even
        // when explicitly selected and dragged past its bounds.
        for id in &moving.layers {
            if let Some(node) = self.document.node(*id)
                && matches!(node.kind, NodeKind::Path(_))
                && let Parent::Node(parent) = node.parent
                && (crate::canvas::pick::is_icon(&self.document, parent)
                    || self
                        .document
                        .node(parent)
                        .is_some_and(|p| p.kind.is_group()))
            {
                return node.parent;
            }
        }
        let page = self.view.to_page(screen);
        let mut layers = moving
            .layers
            .iter()
            .filter_map(|id| self.document.node(*id));
        let has_section = layers.any(|node| node.kind == NodeKind::Section);
        let target =
            self.container_matching(&gesture.before, page, &moving.layers, has_section, |id| {
                if gesture.modifiers.ctrl
                    || has_section
                    || self.document.kind() != draftnook_doc::DocumentKind::Design
                {
                    return true;
                }
                let Some(node) = self.document.node(id) else {
                    return false;
                };
                if !node.is_frame()
                    || node.auto_layout().is_some()
                    || moving
                        .layers
                        .iter()
                        .all(|layer| self.is_inside(*layer, &[id]))
                {
                    return true;
                }
                // Compare the selection in the destination frame's axes, even
                // when the frame is rotated. Ctrl/Command forces deeper nesting.
                let Some(frame) = gesture.before.item(id) else {
                    return false;
                };
                let inverse = frame.transform.inverse();
                let bounds = moving
                    .layers
                    .iter()
                    .filter_map(|layer| gesture.before.item(*layer))
                    .map(|item| (inverse * item.transform).transform_rect_bbox(item.size.to_rect()))
                    .reduce(|a, b| a.union(b));
                bounds.is_none_or(|b| {
                    b.width() <= frame.size.width + 1e-6 && b.height() <= frame.size.height + 1e-6
                })
            });
        // Inside of an auto layout, a drag goes past the other layers and not into them.
        match (self.layout_of(moving), target) {
            (Some(Parent::Node(layout)), Parent::Node(id)) if self.is_inside(id, &[layout]) => {
                Parent::Node(layout)
            }
            _ => target,
        }
    }

    /// The auto layout from which the layers are taken.
    pub(super) fn layout_of(&self, moving: &Moving) -> Option<Parent> {
        let node = self.document.node(*moving.layers.first()?)?;
        self.document.layout_around(node).map(|_| node.parent)
    }

    /// The frame that would receive the layers if the current drag ended now.
    pub fn drop_target(&self) -> Option<&SceneItem> {
        let (gesture, moving, _) = self.dragged()?;
        self.scene()
            .item(self.new_container(gesture, moving)?.node()?)
    }

    /// Moves the selection by a distance on the page, for example with the arrow keys.
    /// Inside of an auto layout, this changes the order.
    pub fn nudge(&mut self, distance: Vec2) {
        if self.is_dragging() {
            return;
        }
        if self.path_edit.is_some() {
            let ops = self.move_points(distance).unwrap_or_default();
            self.commit(ops);
        } else if let Some(ops) = self.nudge_cells(distance) {
            self.commit(ops);
        } else if let Some(direction) = self.along_layout(distance) {
            match direction {
                Ordering::Greater => self.reorder(Order::Forward),
                Ordering::Less => self.reorder(Order::Backward),
                Ordering::Equal => {}
            }
        } else {
            let ops = self.move_layers_by(&self.top_selection(), distance);
            self.commit(ops);
        }
    }

    pub(crate) fn move_layers_by(&self, nodes: &[NodeId], distance: Vec2) -> Vec<Op> {
        if distance == Vec2::ZERO {
            return vec![];
        }
        let moved = nodes.iter().filter_map(|id| {
            let id = *id;
            let node = self.document.node(id)?;
            // Inside a rotated parent, "right on the page" is another direction.
            let to_parent = self.document.to_page(node.parent).inverse();
            let distance = turned(to_parent, distance);
            let transform = Transform {
                position: node.transform.position + distance,
                ..node.transform
            };
            Some(Op::Set {
                node: id,
                prop: Prop::Transform(transform),
            })
        });
        moved.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gesture::tests::{ALT, NONE, SHIFT, bounds, drag, one_layer};
    use crate::{Command, Modifiers};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Anchor, BoardLayer, Color, Connector, Document, DocumentKind, Node};

    #[test]
    fn oversized_artwork_keeps_its_order_until_deep_nesting_is_requested() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let screen = doc
            .add_node(Node::frame(page, "Screen", Rect::new(0., 0., 400., 300.)))
            .unwrap();
        let parent = Parent::Node(screen);
        let layer = doc
            .add_node(Node::rectangle(
                parent,
                "Box",
                Rect::new(0., 0., 100., 100.),
                Color::hex(0),
            ))
            .unwrap();
        let button = doc
            .add_node(Node::frame(
                parent,
                "Button",
                Rect::new(150., 50., 300., 90.),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        let at = (220., 70.).into();
        for force in [false, true] {
            editor.pick_up(layer, (50., 50.).into(), NONE);
            editor.pointer_move(at, NONE);
            assert!(editor.drop_target().is_none());
            assert_eq!(editor.scene().items[1].node, layer);
            if force {
                editor.pointer_move(at, Modifiers { ctrl: true, ..NONE });
                assert_eq!(editor.drop_target().unwrap().node, button);
            }
            let preview = std::sync::Arc::clone(editor.scene());
            editor.pointer_up();
            assert_eq!(editor.scene(), &preview);
            let expected = if force { Parent::Node(button) } else { parent };
            assert_eq!(editor.document.node(layer).unwrap().parent, expected);
            editor.run(Command::Undo);
        }
    }

    #[test]
    fn exact_fit_can_nest_but_space_preserves_the_original_parent() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let target = doc
            .add_node(Node::frame(page, "Target", Rect::new(100., 0., 160., 40.)))
            .unwrap();
        let layer = doc
            .add_node(Node::rectangle(
                page,
                "Box",
                Rect::new(0., 0., 60., 40.),
                Color::hex(0),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.pick_up(layer, (30., 20.).into(), NONE);
        editor.pointer_move((130., 20.).into(), NONE);
        assert_eq!(editor.drop_target().unwrap().node, target);
        editor.pointer_move(
            (130., 20.).into(),
            Modifiers {
                space: true,
                ..NONE
            },
        );
        assert!(editor.drop_target().is_none());
        editor.pointer_up();
        assert_eq!(editor.document.node(layer).unwrap().parent, page);
    }

    #[test]
    fn entering_a_frame_preserves_layers_above_the_frame() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let frame = doc
            .add_node(Node::frame(page, "Screen", Rect::new(100., 0., 300., 200.)))
            .unwrap();
        let child = doc
            .add_node(Node::rectangle(
                Parent::Node(frame),
                "Background",
                Rect::new(0., 0., 200., 200.),
                Color::hex(0),
            ))
            .unwrap();
        let sibling = doc
            .add_node(Node::rectangle(
                page,
                "Overlay",
                Rect::new(250., 0., 280., 100.),
                Color::hex(0),
            ))
            .unwrap();
        let layer = doc
            .add_node(Node::rectangle(
                page,
                "Box",
                Rect::new(0., 0., 40., 40.),
                Color::hex(0),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.pick_up(layer, (20., 20.).into(), NONE);
        editor.pointer_move((150., 70.).into(), NONE);
        let split = std::sync::Arc::clone(editor.layer_preview().unwrap().0);
        editor.pointer_move((180., 80.).into(), NONE);
        assert!(std::sync::Arc::ptr_eq(
            &split,
            editor.layer_preview().unwrap().0
        ));
        let preview = std::sync::Arc::clone(editor.scene());
        assert_eq!(
            preview
                .items
                .iter()
                .map(|i| (i.node, i.end))
                .collect::<Vec<_>>(),
            [(frame, 3), (child, 2), (layer, 3), (sibling, 4)]
        );
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
        assert_eq!(
            editor.document.node(frame).unwrap().children,
            [child, layer]
        );
    }

    #[test]
    fn a_drag_moves_by_the_same_distance_on_the_screen() {
        for zoom in [0.5, 1.0, 4.0] {
            let mut editor = one_layer(zoom);
            drag(&mut editor, (20.0, 20.0), (60.0, 0.0), NONE);
            let origin = bounds(&editor)[0].origin();
            assert_eq!(origin, Point::new(40.0 / zoom, -20.0 / zoom));
            editor.run(Command::Undo);
            assert_eq!(bounds(&editor)[0].origin(), Point::ZERO);
            assert!(!editor.is_enabled(Command::Undo));
        }
    }

    #[test]
    fn layers_end_at_whole_pixels_unless_that_is_off() {
        let mut editor = one_layer(1.0);
        let id = editor.scene().items[0].node;
        let place = Prop::Transform(Transform::at((10.4, 20.6).into()));
        editor.commit(vec![Op::Set {
            node: id,
            prop: place,
        }]);
        drag(&mut editor, (50.0, 50.0), (60.0, 60.0), NONE);
        assert_eq!(bounds(&editor)[0].origin(), Point::new(20.0, 31.0));
        // The other direction stays as it was.
        editor.run(Command::Undo);
        drag(&mut editor, (50.0, 50.0), (60.0, 52.0), SHIFT);
        let origin = bounds(&editor)[0].origin();
        assert!(origin.distance((20.0, 20.6).into()) < 1e-9);
        editor.run(Command::Undo);
        drag(&mut editor, (110.4, 120.6), (130.0, 130.0), NONE);
        let Rect { x1, y1, .. } = bounds(&editor)[0];
        assert_eq!((x1, y1), (130.0, 130.0));

        editor.run(Command::TogglePixels);
        editor.run(Command::Undo);
        drag(&mut editor, (50.0, 50.0), (60.5, 60.0), NONE);
        let origin = bounds(&editor)[0].origin();
        assert!(origin.distance((20.9, 30.6).into()) < 1e-9);
    }

    #[test]
    fn shift_locks_the_axis_and_small_movements_are_clicks() {
        let mut editor = one_layer(1.0);
        drag(&mut editor, (20.0, 20.0), (60.0, 30.0), SHIFT);
        assert_eq!(bounds(&editor)[0].origin(), Point::new(40.0, 0.0));

        let mut editor = one_layer(1.0);
        drag(&mut editor, (20.0, 20.0), (22.0, 20.0), NONE);
        assert!(!editor.is_enabled(Command::Undo));
        assert_eq!(editor.selection.len(), 1);
    }

    #[test]
    fn alt_only_copies_after_a_real_drag() {
        let mut editor = one_layer(1.0);
        drag(&mut editor, (20.0, 20.0), (25.0, 20.0), ALT);
        assert_eq!(bounds(&editor).len(), 1);
        assert_eq!(bounds(&editor)[0].origin(), Point::ZERO);
        assert!(!editor.is_enabled(Command::Undo));

        // Back to the start, after the copy was visible.
        let original = editor.selection.clone();
        editor.pointer_down((20.0, 20.0).into(), ALT);
        editor.pointer_move((60.0, 60.0).into(), ALT);
        assert_eq!(bounds(&editor).len(), 2);
        editor.pointer_move((20.0, 20.0).into(), ALT);
        assert_eq!(bounds(&editor).len(), 1);
        editor.pointer_up();
        assert_eq!(editor.selection, original);
        assert!(!editor.is_enabled(Command::Undo));

        drag(&mut editor, (20.0, 20.0), (60.0, 20.0), ALT);
        assert_eq!(bounds(&editor).len(), 2);
        assert_ne!(editor.selection, original);
        editor.run(Command::Undo);
        assert_eq!(bounds(&editor).len(), 1);
    }

    #[test]
    fn a_copy_never_lies_exactly_on_its_original() {
        // Two layers that the first one snaps to, in both directions.
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        for origin in [(0.0, 0.0), (0.0, 400.0), (400.0, 0.0)] {
            let rect = Rect::from_origin_size(origin, (100.0, 60.0));
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap();
        }
        let mut editor = Editor::new(document);
        editor.set_canvas_size((1000.0, 1000.0).into());
        editor.view = crate::View::default();
        editor.pointer_down((50.0, 30.0).into(), ALT);
        editor.pointer_move((55.9, 35.9).into(), ALT);
        assert!(editor.guides().guides.is_empty());
        editor.pointer_up();
        assert_eq!(bounds(&editor).len(), 3);

        // Here, 9 pixels on the screen are less than half a pixel on the page.
        let mut editor = one_layer(32.0);
        drag(&mut editor, (20.0, 20.0), (29.0, 20.0), ALT);
        assert_eq!(bounds(&editor).len(), 1);
    }

    #[test]
    fn the_text_of_a_connector_does_not_snap() {
        let mut document = Document::of_kind(DocumentKind::Board);
        let page = Parent::Page(document.add_page("Page 1"));
        let ends = [(0.0, 0.0), (200.0, 0.0)].map(|end| Anchor::Point(end.into()));
        let rect = Rect::new(100.0, 200.0, 300.0, 200.0);
        let mut line = Node::rectangle(page, "Line", rect, Color::hex(0));
        line.kind = NodeKind::Board(BoardLayer::Connector(Connector::new(ends)));
        let shape = |rect| Node::rectangle(page, "Shape", rect, Color::hex(0));
        let nodes = [
            line,
            shape(Rect::new(140.0, 195.0, 170.0, 205.0)),
            shape(Rect::new(500.0, 230.0, 600.0, 330.0)),
        ];
        let ids = nodes.map(|node| document.add_node(node).unwrap());
        let mut editor = Editor::new(document);
        editor.set_canvas_size((1000.0, 1000.0).into());
        editor.view = crate::View::default();
        editor.toggle(ids[0]);
        editor.toggle(ids[1]);
        editor.pointer_down((150.0, 200.0).into(), NONE);
        editor.pointer_move((150.0, 223.0).into(), NONE);
        // The lower edge of the shape reaches the upper edge of the other one.
        assert_eq!(editor.guides().offset.y, 25.0);
    }

    #[test]
    fn moving_inside_a_rotated_parent_follows_the_pointer() {
        let mut editor = one_layer(1.0);
        let outer = editor.scene().items[0].node;
        let rect = Rect::new(20.0, 20.0, 40.0, 40.0);
        let inner = Node::rectangle(Parent::Node(outer), "Inner", rect, Color::hex(0));
        let inner = editor.source.add_node(inner).unwrap();
        let turned = Transform {
            rotation: 90.0,
            ..Transform::at(Point::ZERO)
        };
        editor.commit(vec![Op::Set {
            node: outer,
            prop: Prop::Transform(turned),
        }]);
        editor.selection = vec![inner];
        let before = bounds(&editor)[1];
        editor.nudge(Vec2::new(10.0, 0.0));
        let moved = bounds(&editor)[1].origin() - before.origin();
        assert!((moved - Vec2::new(10.0, 0.0)).hypot() < 1e-9, "{moved:?}");
    }

    #[test]
    fn dragging_into_a_rotated_frame_keeps_the_place_on_the_screen() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(200.0, 0.0, 400.0, 200.0));
        frame.transform.rotation = 30.0;
        let frame = document.add_node(frame).unwrap();
        let mut add = |rect| {
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        };
        let layer = add(Rect::new(0.0, 80.0, 40.0, 120.0));
        add(Rect::new(0.0, 0.0, 10.0, 10.0));
        let before = document.clone();
        let mut editor = Editor::new(document);

        editor.pointer_down((20.0, 100.0).into(), NONE);
        editor.pointer_move((320.0, 100.0).into(), NONE);
        assert_eq!(editor.drop_target().map(|item| item.node), Some(frame));
        editor.pointer_up();
        let node = editor.document.node(layer).unwrap();
        assert_eq!(node.parent, Parent::Node(frame));
        assert_eq!(node.transform.rotation, -30.0);
        let bounds = editor.scene().item(layer).unwrap().bounds();
        let expected = Rect::new(300.0, 80.0, 340.0, 120.0);
        assert!(bounds.origin().distance(expected.origin()) < 1e-6);

        // Dragging it back out must also find the page again.
        drag(
            &mut editor,
            (320.0, 100.0),
            (20.0, 100.0),
            Modifiers { ctrl: true, ..NONE },
        );
        assert_eq!(editor.document.node(layer).unwrap().parent, page);
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);
    }

    #[test]
    fn dragging_over_a_sibling_overlay_keeps_the_frame_underneath_as_drop_target() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Design"));
        let frame = document
            .add_node(Node::frame(
                page,
                "Section",
                Rect::new(100.0, 0.0, 400.0, 200.0),
            ))
            .unwrap();
        // A sibling rectangle sitting on top of part of the frame on the page.
        document
            .add_node(Node::rectangle(
                page,
                "Overlay",
                Rect::new(180.0, 40.0, 260.0, 120.0),
                Color::hex(0x222222),
            ))
            .unwrap();
        let layer = document
            .add_node(Node::rectangle(
                page,
                "Box",
                Rect::new(0.0, 0.0, 40.0, 40.0),
                Color::hex(0xcccccc),
            ))
            .unwrap();
        let mut editor = Editor::new(document);
        editor.pick_up(layer, (20.0, 20.0).into(), NONE);
        // Move over the frame itself, then directly over the sibling overlay on top of it.
        editor.pointer_move((150.0, 80.0).into(), NONE);
        assert_eq!(editor.drop_target().map(|item| item.node), Some(frame));
        editor.pointer_move((220.0, 80.0).into(), NONE);
        assert_eq!(editor.drop_target().map(|item| item.node), Some(frame));
        editor.pointer_up();
        assert_eq!(
            editor.document.node(layer).unwrap().parent,
            Parent::Node(frame)
        );
    }

    #[test]
    fn dragging_a_group_with_offset_children_keeps_fast_preview_without_teleport() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Design"));
        let group = document
            .add_node(Node::new(
                page,
                "Group",
                Rect::new(0.0, 0.0, 80.0, 80.0),
                NodeKind::Group,
            ))
            .unwrap();
        let child = document
            .add_node(Node::rectangle(
                Parent::Node(group),
                "Child",
                Rect::new(30.0, 40.0, 70.0, 80.0),
                Color::hex(0x336699),
            ))
            .unwrap();
        let mut editor = Editor::new(document);
        let before = editor.scene().item(child).unwrap().bounds();
        editor.pick_up(group, (50.0, 60.0).into(), NONE);
        editor.pointer_move((100.0, 90.0).into(), NONE);
        assert!(editor.layer_drag().is_some());
        let during = editor.scene().item(child).unwrap().bounds();
        assert_eq!(during, before + Vec2::new(50.0, 30.0));
        let preview = std::sync::Arc::clone(editor.scene());
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
    }

    #[test]
    fn dragging_into_a_section_and_back_to_start_keeps_layer_drag_alive() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Design"));
        let section = document
            .add_node(Node::new(
                page,
                "Section",
                Rect::new(100.0, 0.0, 300.0, 200.0),
                NodeKind::Section,
            ))
            .unwrap();
        let layer = document
            .add_node(Node::rectangle(
                page,
                "Box",
                Rect::new(0.0, 0.0, 40.0, 40.0),
                Color::hex(0xaaaaaa),
            ))
            .unwrap();
        let mut editor = Editor::new(document);
        editor.pick_up(layer, (20.0, 20.0).into(), NONE);
        editor.pointer_move((180.0, 80.0).into(), NONE);
        assert_eq!(editor.drop_target().map(|item| item.node), Some(section));
        assert!(editor.layer_drag().is_some());
        // Returning directly over the drag origin must keep layer_drag active.
        editor.pointer_move((20.0, 20.0).into(), NONE);
        assert!(editor.layer_drag().is_some());
        editor.pointer_move((180.0, 80.0).into(), NONE);
        let preview = std::sync::Arc::clone(editor.scene());
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
        assert_eq!(
            editor.document.node(layer).unwrap().parent,
            Parent::Node(section)
        );
    }
}
