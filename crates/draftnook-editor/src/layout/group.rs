//! Groups, and frames around the selection.

use std::collections::BTreeSet;

use draftnook_doc::kurbo::{Affine, Rect, Size};
use draftnook_doc::{
    BooleanOperation, Document, Fill, MaskMode, Node, NodeId, NodeKind, Op, OpError, Parent, Prop,
    StyleKind, Subtree, Transform,
};

use crate::Editor;
use crate::gesture::{NEW_FILL, place_connector};
use crate::layout::resize::scaled;

impl Editor {
    /// Puts the selection into a new group or frame, which takes the place of the
    /// selected layer in front.
    pub(crate) fn wrap_selection(&mut self, kind: NodeKind) {
        self.wrap(kind, None);
    }

    /// Makes a single layer a mask, or a normal layer again. Of several layers, the one at
    /// the back becomes the mask, and a group keeps it away from all other layers.
    pub(crate) fn toggle_mask(&mut self) {
        match self.top_selection()[..] {
            [id] => {
                let mask = self.document.node(id).and_then(|node| node.mask);
                let prop = Prop::Mask(mask.is_none().then_some(MaskMode::Alpha));
                self.commit(vec![Op::Set { node: id, prop }]);
            }
            _ => self.wrap(NodeKind::Group, Some(MaskMode::Alpha)),
        }
    }

    fn wrap(&mut self, kind: NodeKind, mask: Option<MaskMode>) {
        let nodes = self.ordered_selection();
        if let Some(id) = self.wrap_layers(nodes, kind, mask) {
            self.select_new(vec![id]);
        }
    }

    /// The new layer, which contains the others in this order.
    pub(crate) fn wrap_layers(
        &mut self,
        nodes: Vec<NodeId>,
        kind: NodeKind,
        mask: Option<MaskMode>,
    ) -> Option<NodeId> {
        let (parent, index) = nodes.last().and_then(|id| self.document.place(*id))?;
        let from_page = self.document.to_page(parent).inverse();
        let bounds = nodes.iter().filter_map(|id| {
            let node = self.document.measured(*id)?;
            let place = from_page * self.document.to_page(node.parent);
            let place = place * node.transform.to_affine(node.size);
            Some(place.transform_rect_bbox(node.size.to_rect()))
        });
        let bounds = bounds.reduce(|all, node| all.union(node))?;
        let (name, look) = match &kind {
            NodeKind::Group if mask.is_some() => ("Mask group", None),
            NodeKind::Group => ("Group", None),
            NodeKind::Boolean { operation } => match operation {
                BooleanOperation::Union => ("Union", nodes.last()),
                // The layer at the back is what remains.
                BooleanOperation::Subtract => ("Subtract", nodes.first()),
                BooleanOperation::Intersect => ("Intersect", nodes.last()),
                BooleanOperation::Exclude => ("Exclude", nodes.last()),
            },
            _ => ("Frame", None),
        };
        let rect = match kind.is_group() {
            true => Rect::from_origin_size(bounds.origin(), Size::ZERO),
            false => bounds,
        };
        let mut wrapper = Node::new(parent, name, rect, kind);
        if let Some(look) = look.and_then(|id| self.document.node(*id)) {
            wrapper.fills = look.fills.clone();
            wrapper.strokes = look.strokes.clone();
            let style = look.styles.get(&StyleKind::Fills);
            wrapper.styles = style
                .map(|id| (StyleKind::Fills, *id))
                .into_iter()
                .collect();
            // A group, for example, has no color.
            if wrapper.fills.is_empty() && wrapper.strokes.is_empty() {
                wrapper.fills = vec![Fill::solid(NEW_FILL)];
            }
        }
        let to_wrapper = wrapper.transform.to_affine(wrapper.size).inverse() * from_page;
        let id = self.source.reserve_id();
        let mut ops = vec![Op::Insert {
            subtree: Subtree::single(id, wrapper),
            parent,
            index: index + 1,
        }];
        if let (Some(_), [node, ..]) = (mask, &nodes[..]) {
            let prop = Prop::Mask(mask);
            ops.push(Op::Set { node: *node, prop });
        }
        for (index, node) in nodes.into_iter().enumerate() {
            ops.push(Op::Move {
                node,
                parent: Parent::Node(id),
                index,
            });
            ops.extend(self.moved_to(node, to_wrapper));
        }
        self.commit(ops);
        Some(id)
    }

    /// Two shapes can be combined, and a single boolean group can get another operation.
    pub(crate) fn can_combine(&self) -> bool {
        match self.top_selection()[..] {
            [] => false,
            [id] => {
                let node = self.document.node(id);
                node.is_some_and(|node| matches!(node.kind, NodeKind::Boolean { .. }))
            }
            _ => true,
        }
    }

    pub(crate) fn combine(&mut self, operation: BooleanOperation) {
        let kind = NodeKind::Boolean { operation };
        match self.top_selection()[..] {
            [node] => self.commit(vec![Op::Set {
                node,
                prop: Prop::Kind(kind),
            }]),
            _ => self.wrap_selection(kind),
        }
    }

    /// Whether the selection has groups or frames that `ungroup` could remove.
    pub(crate) fn can_ungroup(&self) -> bool {
        self.selection
            .iter()
            .any(|id| is_container(&self.document, *id))
    }

    /// Removes the selected groups and frames, but keeps the layers inside.
    pub(crate) fn ungroup(&mut self) {
        let (mut ops, mut children) = (vec![], vec![]);
        // Every step changes the places of the layers for the next one.
        let mut document = self.document.clone();
        for id in self.ordered_selection() {
            let Some(node) = self.document.node(id) else {
                continue;
            };
            let Some((parent, index)) = document.place(id) else {
                continue;
            };
            if !is_container(&self.document, id) {
                children.push(id);
                continue;
            }
            let from_page = self.document.to_page(parent).inverse();
            let mut steps = vec![];
            for (offset, child) in node.children.iter().enumerate() {
                steps.push(Op::Move {
                    node: *child,
                    parent,
                    index: index + 1 + offset,
                });
                steps.extend(self.moved_to(*child, from_page));
            }
            steps.push(Op::Remove { node: id });
            for step in &steps {
                if document.apply(step.clone()).is_err() {
                    return;
                }
            }
            children.extend(&node.children);
            ops.extend(steps);
        }
        self.commit(ops);
        self.select_new(children);
    }

    /// Keeps the place on the page when the parent changes. `from_page` leads into the
    /// new parent.
    pub(crate) fn moved_to(&self, id: NodeId, from_page: Affine) -> Option<Op> {
        let node = self.document.node(id)?;
        let old = self.document.to_page(node.parent) * node.transform.to_affine(node.size);
        let transform = node.transform.with_affine(from_page * old, node.size);
        (transform != node.transform).then_some(Op::Set {
            node: id,
            prop: Prop::Transform(transform),
        })
    }
}

fn is_container(document: &Document, id: NodeId) -> bool {
    let is_container = |node: &Node| {
        let kind = matches!(
            node.kind,
            NodeKind::Group | NodeKind::Boolean { .. } | NodeKind::Section | NodeKind::Frame { .. }
        );
        kind && !node.children.is_empty() && document.instance(id).is_none()
    };
    document.node(id).is_some_and(is_container)
}

/// The operations that give a layer a new box. For a group, they stretch what is inside.
pub(crate) fn place(document: &Document, id: NodeId, transform: Transform, size: Size) -> Vec<Op> {
    let set = |prop| Op::Set { node: id, prop };
    if let Some(node) = document.node(id).filter(|node| node.connector().is_some()) {
        let old = document.measured(id);
        let prop = old.and_then(|old| place_connector(node, &old, transform, size));
        return prop.map(set).into_iter().collect();
    }
    let Some(group) = document.node(id).filter(|node| node.kind.is_group()) else {
        return vec![set(Prop::Transform(transform)), set(Prop::Size(size))];
    };
    let Some(old) = document.measured(id) else {
        return vec![];
    };
    // Leads from the box to the coordinates of the group. This stays the same.
    let corner =
        group.transform.to_affine(Size::ZERO).inverse() * old.transform.to_affine(old.size);
    let affine = transform.to_affine(size) * corner.inverse();
    let transform = transform.with_affine(affine, Size::ZERO);
    let mut ops = vec![set(Prop::Transform(transform))];
    if size != old.size {
        let scale = corner * stretch(old.size, size) * corner.inverse();
        for child in &group.children {
            if let Some(node) = document.measured(*child) {
                let (transform, size) = scaled(&node, Affine::IDENTITY, scale);
                ops.extend(place(document, *child, transform, size));
            }
        }
    }
    ops
}

/// Makes a box as large as another one. A box around lines can have no width or height,
/// and then nothing stretches in that direction.
pub(crate) fn stretch(old: Size, new: Size) -> Affine {
    let factor = |new: f64, old: f64| if old > 0.0 { new / old } else { 1.0 };
    Affine::scale_non_uniform(factor(new.width, old.width), factor(new.height, old.height))
}

/// Removes groups that have become empty. `parents` have lost layers.
pub(crate) fn remove_empty(
    document: &mut Document,
    parents: BTreeSet<NodeId>,
    ops: &mut Vec<Op>,
) -> Result<(), OpError> {
    for mut id in parents {
        while let Some(node) = document.node(id)
            && node.kind.is_group()
            && node.children.is_empty()
        {
            let parent = node.parent;
            let op = Op::Remove { node: id };
            document.apply(op.clone())?;
            ops.push(op);
            match parent {
                Parent::Node(parent) => id = parent,
                Parent::Page(_) => break,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::Color;
    use draftnook_doc::kurbo::{Point, Vec2};

    #[test]
    fn shapes_are_combined_and_change_their_operation() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut layers = vec![];
        for (rect, color) in [
            (Rect::new(0.0, 0.0, 20.0, 20.0), 1),
            (Rect::new(10.0, 10.0, 30.0, 30.0), 2),
        ] {
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(color));
            layers.push(document.add_node(node).unwrap());
        }
        let mut editor = Editor::new(document);
        editor.selection = layers.clone();
        editor.run(Command::Subtract);
        let group = editor.selection[0];
        let node = editor.document.node(group).unwrap();
        // The color comes from the layer that is cut.
        assert_eq!(node.fills, [Fill::solid(Color::hex(1))]);
        assert_eq!(node.children, layers);
        let hit = |editor: &Editor, at: f64| editor.scene().hit_test(Point::new(at, at));
        // Its parts can still be found.
        assert_eq!(hit(&editor, 5.0), Some(layers[0]));
        editor.run(Command::Intersect);
        assert_eq!(editor.selection, [group]);
        assert_eq!(
            editor.document.node(group).unwrap().kind,
            NodeKind::Boolean {
                operation: BooleanOperation::Intersect
            }
        );
        editor.run(Command::Ungroup);
        assert!(editor.document.node(group).is_none());
        assert_eq!(editor.selection, layers);
    }

    #[test]
    fn the_layer_at_the_back_becomes_the_mask() {
        let (mut editor, _, layers) = editor();
        editor.selection = layers.to_vec();
        editor.run(Command::ToggleMask);
        let mask = |editor: &Editor, id| editor.document.node(id).unwrap().mask;
        let group = editor.selection[0];
        assert_eq!(editor.document.node(group).unwrap().children, layers);
        assert_eq!(mask(&editor, layers[0]), Some(MaskMode::Alpha));
        assert_eq!(mask(&editor, layers[1]), None);
        editor.selection = vec![layers[0]];
        editor.run(Command::ToggleMask);
        assert_eq!(mask(&editor, layers[0]), None);
    }

    /// A rotated frame on the page with two layers inside, the second one rotated.
    fn editor() -> (Editor, NodeId, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(100.0, 50.0, 500.0, 350.0));
        frame.transform.rotation = 30.0;
        let frame = document.add_node(frame).unwrap();
        let mut add = |rect, rotation| {
            let parent = Parent::Node(frame);
            let mut node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0));
            node.transform.rotation = rotation;
            document.add_node(node).unwrap()
        };
        let a = add(Rect::new(10.0, 20.0, 60.0, 40.0), 0.0);
        let b = add(Rect::new(100.0, 100.0, 160.0, 120.0), 45.0);
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(1000.0, 800.0));
        editor.selection = vec![b, a];
        (editor, frame, [a, b])
    }

    /// Two corners of every layer on the page, rounded because of tiny errors.
    fn places(editor: &Editor, nodes: [NodeId; 2]) -> [[Point; 2]; 2] {
        nodes.map(|id| {
            let item = editor.scene().item(id).unwrap();
            let far = Point::new(item.size.width, item.size.height);
            [Point::ZERO, far].map(|corner| {
                let point = item.transform * corner;
                Point::new((point.x * 1e6).round(), (point.y * 1e6).round())
            })
        })
    }

    #[test]
    fn grouping_and_ungrouping_change_no_position() {
        for command in [Command::Group, Command::WrapInFrame] {
            let (mut editor, frame, nodes) = editor();
            let before = places(&editor, nodes);
            editor.run(command);
            let group = editor.selection[0];
            assert_eq!(editor.document.node(group).unwrap().children, nodes);
            assert_eq!(places(&editor, nodes), before);
            let distance = Vec2::new(70.0, 30.0);
            editor.nudge(distance);
            assert_ne!(places(&editor, nodes), before);
            editor.nudge(-distance);
            editor.run(Command::Ungroup);
            assert_eq!(editor.selection, nodes);
            assert_eq!(editor.document.node(frame).unwrap().children, nodes);
            assert!(editor.document.node(group).is_none());
            assert_eq!(places(&editor, nodes), before);
        }
    }

    #[test]
    fn a_group_follows_its_layers_and_disappears_with_them() {
        let (mut editor, frame, [a, b]) = editor();
        editor.selection = vec![a];
        editor.run(Command::Group);
        let inner = editor.selection[0];
        editor.run(Command::Group);
        let outer = editor.selection[0];
        let size = |editor: &Editor| editor.document.measured(outer).unwrap().size;
        assert_eq!(size(&editor), Size::new(50.0, 20.0));
        editor.commit(vec![Op::Set {
            node: a,
            prop: Prop::Size(Size::new(80.0, 10.0)),
        }]);
        assert_eq!(size(&editor), Size::new(80.0, 10.0));
        editor.selection = vec![a];
        editor.run(Command::Delete);
        assert!(editor.document.node(inner).is_none());
        assert_eq!(editor.document.node(frame).unwrap().children, [b]);
        editor.run(Command::Undo);
        assert_eq!(size(&editor), Size::new(80.0, 10.0));
    }

    #[test]
    fn resizing_a_group_stretches_what_is_inside() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let nodes = [(10.0, 20.0), (50.0, 60.0)].map(|(from, to)| {
            let rect = Rect::new(from, from, to, to);
            let node = Node::rectangle(page, "Rectangle", rect, Color::hex(0));
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(1000.0, 800.0));
        editor.selection = nodes.to_vec();
        editor.run(Command::Group);
        // From (10, 10) to (60, 60). Pulling the corner makes it twice as large.
        let [from, to] = [60.0, 110.0].map(|at| editor.view.to_screen(Point::new(at, at)));
        editor.pointer_down(from, Modifiers::NONE);
        editor.pointer_move(to, Modifiers::NONE);
        editor.pointer_up();
        let bounds = |id| editor.scene().item(id).unwrap().bounds();
        assert_eq!(bounds(nodes[0]), Rect::new(10.0, 10.0, 30.0, 30.0));
        assert_eq!(bounds(nodes[1]), Rect::new(90.0, 90.0, 110.0, 110.0));
    }
}
