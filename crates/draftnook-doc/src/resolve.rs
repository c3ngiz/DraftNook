//! Turns instances into ordinary layers, so that the rest of the program can lay them out,
//! draw them and select them like any other.

use std::collections::BTreeMap;

use kurbo::Rect;

use crate::validate::MAX_DEPTH;
use crate::{
    BindTarget, Document, Instance, Node, NodeId, NodeKind, Parent, PropertyId, PropertyValue,
    Subtree,
};

/// Ten components that each contain the next one ten times would need more memory than any
/// computer has. Instances beyond this limit stay empty.
const MAX_NODES: usize = 100_000;

/// Where a layer of a resolved document comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    /// The instance in the document that shows this layer.
    pub instance: NodeId,
    /// See `Override::path`. Empty for the instance itself.
    pub path: Vec<NodeId>,
    /// If this layer is an instance: its component, and all changes that have an effect.
    pub shows: Option<Instance>,
}

impl Document {
    /// The same document with the content of every instance and the values of variables.
    /// The new layers have IDs that only depend on the instance and the original, so they
    /// are the same every time.
    pub fn resolved(&self) -> Self {
        let mut result = self.clone();
        for (id, node) in &mut result.nodes {
            self.fill_in(*id, node, None);
        }
        let nodes = self.nodes.iter();
        let mut open: Vec<_> = nodes
            .filter(|(_, node)| node.instance().is_some())
            .map(|(id, _)| *id)
            .collect();
        while let Some(id) = open.pop() {
            let content = result
                .nodes
                .get(&id)
                .and_then(|node| self.expanded(id, node));
            let Some(content) = content else {
                continue;
            };
            let size = content.nodes.len();
            let levels = levels(&content);
            if result.nodes.len() + size > MAX_NODES
                || result.depth(Parent::Node(id)) + levels > MAX_DEPTH + 1
            {
                continue;
            }
            result.remember(id, &content);
            let instances = content.nodes.iter();
            let instances = instances.filter(|(_, node)| node.instance().is_some());
            open.extend(instances.map(|(id, _)| *id));
            result.nodes.extend(content.nodes);
        }
        result.apply_variables();
        result
    }

    /// Only for a resolved document. `None` for layers outside of all instances.
    pub fn origin(&self, id: NodeId) -> Option<&Origin> {
        self.origins.get(&id)
    }

    /// The component and the changes of an instance, also in a resolved document.
    pub fn instance(&self, id: NodeId) -> Option<&Instance> {
        let shown = self.origin(id).and_then(|origin| origin.shows.as_ref());
        shown.or_else(|| self.node(id)?.instance())
    }

    /// Whether the layer is a part of an instance, but not the instance itself.
    pub fn is_inside_instance(&self, id: NodeId) -> bool {
        self.origin(id)
            .is_some_and(|origin| !origin.path.is_empty())
    }

    /// All layers that only exist because of an instance.
    pub fn ids_inside_instances(&self) -> impl Iterator<Item = NodeId> {
        let inside = self
            .origins
            .iter()
            .filter(|(_, origin)| !origin.path.is_empty());
        inside.map(|(id, _)| *id)
    }

    /// What an instance shows at this place, before auto layout.
    pub fn shown_in(&self, instance: &Node, path: &[NodeId]) -> Option<Node> {
        // Every ID is good enough to find the layers again.
        let id = NodeId::default();
        let Some((first, rest)) = path.split_first() else {
            let mut content = self.expanded(id, instance)?;
            let node = content.nodes.remove(&id);
            // Another component can look the same.
            return node.map(|node| Node {
                children: vec![instance.instance().map_or(id, |shown| shown.component)],
                ..node
            });
        };
        let inner = self
            .expanded(id, instance)?
            .nodes
            .remove(&id.inside(*first))?;
        match inner.instance() {
            Some(_) => self.shown_in(&inner, rest),
            None => rest.is_empty().then_some(inner),
        }
    }

    /// A layer for copying: instances have no content, but know their changes.
    pub fn collapsed(&self, root: NodeId) -> Option<Subtree> {
        self.collapsed_if(root, |_| true)
    }

    /// What an instance shows, as ordinary layers. Instances inside of it stay instances.
    pub fn detached(&self, instance: NodeId) -> Option<Subtree> {
        let mut layers = self.collapsed_if(instance, |id| id != instance)?;
        if let Some(root) = layers.nodes.get_mut(&instance) {
            root.interactions = self.interactions(instance).cloned().collect();
        }
        // The properties stay behind in the component.
        layers
            .nodes
            .values_mut()
            .for_each(|node| node.links.clear());
        Some(layers)
    }

    /// The component of an instance, or of one inside of it.
    pub fn component_in(&self, instance: &Node, path: &[NodeId]) -> Option<NodeId> {
        let shown = instance.instance()?;
        let Some((first, rest)) = path.split_first() else {
            return Some(shown.component);
        };
        let root = NodeId::default();
        let mut content = self.expanded(root, instance)?.nodes;
        self.component_in(&content.remove(&root.inside(*first))?, rest)
    }

    /// The value of a property for an instance, or for one inside of it.
    pub fn value_in(
        &self,
        instance: &Node,
        path: &[NodeId],
        id: PropertyId,
    ) -> Option<PropertyValue> {
        let shown = instance.instance()?;
        let Some((first, rest)) = path.split_first() else {
            let mut properties = self.properties(shown.component).iter();
            let property = properties.find(|property| property.id == id)?;
            return Some(shown.value(property).unwrap_or(&property.default).clone());
        };
        let root = NodeId::default();
        let mut content = self.expanded(root, instance)?.nodes;
        self.value_in(&content.remove(&root.inside(*first))?, rest, id)
    }

    fn collapsed_if(&self, root: NodeId, stays: impl Fn(NodeId) -> bool) -> Option<Subtree> {
        let mut nodes = BTreeMap::new();
        let mut open = vec![root];
        while let Some(id) = open.pop() {
            let mut node = self.node(id)?.clone();
            if let Some(instance) = self.instance(id).filter(|_| stays(id)) {
                node = node.into_instance(instance.clone());
            }
            open.extend(&node.children);
            nodes.insert(id, node);
        }
        Some(Subtree { root, nodes })
    }

    /// The ID that a resolved document uses for this layer of an instance.
    pub fn id_inside(&self, instance: NodeId, path: &[NodeId]) -> NodeId {
        path.iter().fold(instance, |outer, id| outer.inside(*id))
    }

    fn remember(&mut self, id: NodeId, content: &Subtree) {
        let shows = self.nodes.get(&id).and_then(Node::instance).cloned();
        let origin = self.origins.entry(id).or_insert(Origin {
            instance: id,
            path: vec![],
            shows: None,
        });
        origin.shows = shows;
        let origin = origin.clone();
        let Some(component) = &origin.shows else {
            return;
        };
        let inner = self.with_descendants(component.component);
        for original in inner {
            let inner = id.inside(original);
            if content.nodes.contains_key(&inner) {
                let mut path = origin.path.clone();
                path.push(original);
                let origin = Origin {
                    instance: origin.instance,
                    path,
                    shows: None,
                };
                self.origins.insert(inner, origin);
            }
        }
    }

    /// The instance as a frame with its content. Instances inside of it stay instances, but
    /// know the changes that belong to them. `None` if the component is missing.
    fn expanded(&self, id: NodeId, node: &Node) -> Option<Subtree> {
        let instance = node.instance()?;
        let component = instance.component;
        let is_frame = |node: &&Node| matches!(node.kind, NodeKind::Frame { .. });
        self.node(component).filter(is_frame)?;
        let new_id = |old: NodeId| match old == component {
            true => id,
            false => id.inside(old),
        };
        let mut nodes = BTreeMap::new();
        for old in self.with_descendants(component) {
            let mut new = self.node(old)?.clone();
            if let Parent::Node(parent) = &mut new.parent {
                *parent = new_id(*parent);
            }
            new.children
                .iter_mut()
                .for_each(|child| *child = new_id(*child));
            new.component = None;
            new.component_set = None;
            self.fill_in(old, &mut new, Some(instance));
            nodes.insert(new_id(old), new);
        }
        let root = nodes.get_mut(&id)?;
        // Whether it is visible is up to the instance.
        let mut bindings = root.bindings.clone();
        bindings.remove(&BindTarget::Visible);
        bindings.extend(&node.bindings);
        *root = Node {
            bindings,
            name: node.name.clone(),
            parent: node.parent,
            transform: node.transform,
            visible: node.visible,
            locked: node.locked,
            absolute: node.absolute,
            constraints: node.constraints,
            grid: node.grid,
            exports: node.exports.clone(),
            annotations: node.annotations.clone(),
            notes: node.notes.clone(),
            // Only its own ones. See `Document::interactions`.
            interactions: node.interactions.clone(),
            when_scrolled: node.when_scrolled,
            ready: node.ready.clone(),
            ..root.clone()
        };
        for change in &instance.overrides {
            let (target, path) = match change.path.split_first() {
                Some((first, rest)) => (id.inside(*first), rest),
                None => (id, &[][..]),
            };
            // The layer can be gone, or belong to a component that was exchanged.
            if let Some(node) = nodes.get_mut(&target) {
                node.change(path, change.prop.clone());
            }
        }
        Some(Subtree { root: id, nodes })
    }
}

impl Node {
    fn into_instance(self, instance: Instance) -> Self {
        let rect = Rect::from_origin_size(self.transform.position, self.size);
        let mut bindings = self.bindings;
        bindings.retain(|target, _| *target == BindTarget::Visible);
        Self {
            transform: self.transform,
            visible: self.visible,
            locked: self.locked,
            absolute: self.absolute,
            constraints: self.constraints,
            grid: self.grid,
            exports: self.exports,
            annotations: self.annotations,
            notes: self.notes,
            interactions: self.interactions,
            when_scrolled: self.when_scrolled,
            ready: self.ready,
            links: self.links,
            bindings,
            ..Self::new(self.parent, self.name, rect, NodeKind::Instance(instance))
        }
    }
}

impl Subtree {
    /// Components become instances of themselves, if `name` knows them.
    pub fn with_instances(mut self, name: impl Fn(NodeId) -> Option<String>) -> Self {
        let mut copy = Self {
            root: self.root,
            nodes: BTreeMap::new(),
        };
        // The component keeps its ID, so its instance needs another one.
        let is_component = |node: &Node, id| node.component.is_some() && name(id).is_some();
        let new_id = |nodes: &BTreeMap<NodeId, Node>, id: NodeId| match nodes.get(&id) {
            Some(node) if is_component(node, id) => id.inside(id),
            _ => id,
        };
        copy.root = new_id(&self.nodes, self.root);
        let mut open = vec![self.root];
        while let Some(id) = open.pop() {
            let key = new_id(&self.nodes, id);
            let Some(mut node) = self.nodes.get(&id).cloned() else {
                continue;
            };
            if key != id {
                node = node.into_instance(Instance::new(id));
                node.name = name(id).unwrap_or(node.name);
            }
            // Instances cannot be variants.
            if node
                .children
                .iter()
                .any(|child| new_id(&self.nodes, *child) != *child)
            {
                node.component_set = None;
            }
            open.extend(&node.children);
            for child in &mut node.children {
                *child = new_id(&self.nodes, *child);
            }
            copy.nodes.insert(key, node);
        }
        self.nodes.clear();
        copy
    }
}

/// How many layers lie in each other.
fn levels(content: &Subtree) -> usize {
    let mut levels = 0;
    let mut open = vec![(content.root, 1)];
    while let Some((id, level)) = open.pop() {
        levels = levels.max(level);
        let children = content.nodes.get(&id).into_iter();
        let children = children.flat_map(|node| &node.children);
        open.extend(children.map(|child| (*child, level + 1)));
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Fill, Op, Prop, TextContent};
    use kurbo::{Point, Size};

    struct Example {
        document: Document,
        page: Parent,
        /// Contains the label.
        button: NodeId,
        label: NodeId,
        /// Contains an instance of the button.
        card: NodeId,
        inner: NodeId,
    }

    fn instance(parent: Parent, component: NodeId) -> Node {
        let rect = Rect::new(50.0, 60.0, 50.0, 60.0);
        Node::new(
            parent,
            "Instance",
            rect,
            NodeKind::Instance(Instance::new(component)),
        )
    }

    fn example() -> Example {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut add = |node| document.add_node(node).unwrap();
        let button = add(Node::frame(page, "Button", Rect::new(0.0, 0.0, 80.0, 30.0)));
        let kind = NodeKind::Text(TextContent::new("Label"));
        let label = Node::new(Parent::Node(button), "Label", Rect::ZERO, kind);
        let label = add(label);
        let card = add(Node::frame(page, "Card", Rect::new(0.0, 0.0, 300.0, 200.0)));
        let inner = add(instance(Parent::Node(card), button));
        Example {
            document,
            page,
            button,
            label,
            card,
            inner,
        }
    }

    fn change(document: &mut Document, id: NodeId, path: &[NodeId], prop: Prop) {
        let mut node = document.node(id).unwrap().clone();
        node.change(path, prop);
        let prop = Prop::Kind(node.kind);
        document.apply(Op::Set { node: id, prop }).unwrap();
    }

    fn text(document: &Document, id: NodeId) -> &str {
        match &document.node(id).unwrap().kind {
            NodeKind::Text(content) => &content.text,
            _ => panic!("no text"),
        }
    }

    #[test]
    fn instances_follow_their_component() {
        let Example {
            mut document,
            page,
            button,
            label,
            ..
        } = example();
        let ids = [(); 100].map(|()| document.add_node(instance(page, button)).unwrap());
        change(
            &mut document,
            ids[1],
            &[label],
            Prop::Text("Own".to_owned()),
        );
        let red = vec![Fill::solid(Color::hex(0xFF0000))];
        for (node, prop) in [
            (button, Prop::Fills(red.clone())),
            (button, Prop::Size(Size::new(90.0, 40.0))),
            (label, Prop::Text("New".to_owned())),
        ] {
            document.apply(Op::Set { node, prop }).unwrap();
        }
        let resolved = document.resolved();
        for id in ids {
            let node = resolved.node(id).unwrap();
            assert_eq!(node.fills, red);
            assert_eq!(node.size, Size::new(90.0, 40.0));
            assert_eq!(node.transform.position, Point::new(50.0, 60.0));
            let expected = if id == ids[1] { "Own" } else { "New" };
            assert_eq!(node.children, [id.inside(label)]);
            assert_eq!(text(&resolved, node.children[0]), expected);
        }
        // The IDs stay the same, and the original is unchanged.
        assert_eq!(document.resolved(), resolved);
        assert!(document.node(ids[0]).unwrap().children.is_empty());
    }

    #[test]
    fn the_outermost_change_wins() {
        let Example {
            mut document,
            page,
            button,
            label,
            card,
            inner,
        } = example();
        let outer = document.add_node(instance(page, card)).unwrap();
        let shown = |document: &Document| {
            let resolved = document.resolved();
            let id = resolved.id_inside(outer, &[inner, label]);
            let origin = resolved.origin(id).unwrap();
            assert_eq!(
                (origin.instance, &origin.path[..]),
                (outer, &[inner, label][..])
            );
            text(&resolved, id).to_owned()
        };
        assert_eq!(shown(&document), "Label");
        let set = |text: &str| Prop::Text(text.to_owned());
        change(&mut document, inner, &[label], set("Middle"));
        assert_eq!(shown(&document), "Middle");
        change(&mut document, outer, &[inner, label], set("Outer"));
        assert_eq!(shown(&document), "Outer");

        // The look of the inner instance as a whole, and another component for it.
        change(&mut document, outer, &[inner], Prop::Opacity(0.5));
        let id = document.id_inside(outer, &[inner]);
        assert_eq!(document.resolved().node(id).unwrap().opacity, 0.5);
        assert_eq!(document.resolved().instance(id).unwrap().component, button);
        let other = Node::frame(page, "Other", Rect::new(0.0, 0.0, 10.0, 10.0));
        let other = document.add_node(other).unwrap();
        change(&mut document, outer, &[inner], Prop::Swap(other));
        let resolved = document.resolved();
        assert_eq!(resolved.instance(id).unwrap().component, other);
        assert_eq!(resolved.node(id).unwrap().size, Size::new(10.0, 10.0));
        assert!(resolved.node(id).unwrap().children.is_empty());
    }

    #[test]
    fn too_many_layers_leave_instances_empty() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut last = None;
        for _ in 0..12 {
            let frame = Node::frame(page, "Frame", Rect::ZERO);
            let frame = document.add_node(frame).unwrap();
            for component in std::iter::repeat_n(last, 10).flatten() {
                let node = instance(Parent::Node(frame), component);
                document.add_node(node).unwrap();
            }
            last = Some(frame);
        }
        assert!(document.resolved().nodes.len() <= MAX_NODES);
    }
}
