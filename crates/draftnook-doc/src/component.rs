//! Components and their instances.
//!
//! A frame becomes a component when its field `component` is set. An instance shows the
//! same content, but stores only which component it belongs to and what is different.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use serde::{Deserialize, Serialize};

use crate::{
    Anchor, BindTarget, Document, Fill, Node, NodeId, NodeKind, Op, OpError, PageId, Paint, Parent,
    Prop, Property, PropertyId, PropertyKind, PropertyValue,
};

/// What makes a frame a component. A set of components stores the same.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Component {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// For whoever uses the component.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// As it was typed or read from a file. Only `web_link` says whether to open it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    pub component: NodeId,
    /// At most one for each layer and kind of property.
    pub overrides: Vec<Override>,
}

/// A property that differs from the component.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Override {
    /// Leads to a layer of the component. If that is an instance itself, the path can go
    /// on inside of it. An empty path means the instance as a whole.
    pub path: Vec<NodeId>,
    pub prop: Prop,
}

/// The address, if it is safe to open. Files can come from anywhere, and an address that
/// is not one of a web page can start a program.
pub fn web_link(text: &str) -> Option<&str> {
    let text = text.trim();
    let is_plain = |letter: char| !letter.is_whitespace() && !letter.is_control();
    let is_web = ["https://", "http://"].iter().any(|start| {
        let found = text.get(..start.len());
        found.is_some_and(|found| found.eq_ignore_ascii_case(start)) && text.len() > start.len()
    });
    (is_web && text.chars().all(is_plain)).then_some(text)
}

impl Prop {
    /// Whether both change the same thing, no matter to which value.
    pub fn is_same_kind(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Binding(this, _), Self::Binding(other, _)) => this == other,
            (Self::Mode(this, _), Self::Mode(other, _)) => this == other,
            (Self::Style(this, _), Self::Style(other, _)) => this == other,
            (Self::Value(this, _), Self::Value(other, _)) => this == other,
            (Self::Link(this, _), Self::Link(other, _)) => this == other,
            _ => mem::discriminant(self) == mem::discriminant(other),
        }
    }

    /// Whether every instance has its own value. The others come from the component.
    pub fn is_own(&self) -> bool {
        matches!(
            self,
            Self::Name(_)
                | Self::Transform(_)
                | Self::Visible(_)
                | Self::Locked(_)
                | Self::Absolute(_)
                | Self::Constraints(_)
                | Self::Grid(_)
                | Self::Exports(_)
                | Self::Annotations(_)
                | Self::Notes(_)
                | Self::Interactions(_)
                | Self::WhenScrolled(_)
                | Self::Ready(_)
                | Self::Swap(_)
                | Self::Link(..)
                | Self::Binding(BindTarget::Visible, _)
        )
    }
}

impl Node {
    /// Takes back a change of an instance.
    pub fn reset(&mut self, path: &[NodeId], prop: &Prop) {
        if let NodeKind::Instance(instance) = &mut self.kind {
            instance.reset(path, prop);
        }
    }

    pub fn instance(&self) -> Option<&Instance> {
        match &self.kind {
            NodeKind::Instance(instance) => Some(instance),
            _ => None,
        }
    }

    /// Changes this layer, or one that it shows as an instance.
    pub fn change(&mut self, path: &[NodeId], prop: Prop) {
        match &mut self.kind {
            NodeKind::Instance(instance) if !path.is_empty() || !prop.is_own() => {
                instance.reset(path, &prop);
                let path = path.to_vec();
                instance.overrides.push(Override { path, prop });
            }
            // This is only the look of a text. What it says has its own property.
            NodeKind::Text(old) if let Prop::Kind(NodeKind::Text(mut new)) = prop => {
                new.text = mem::take(&mut old.text);
                *old = new;
            }
            // After swapping the component, a layer can be of another kind.
            kind if let Prop::Kind(new) = &prop
                && mem::discriminant(kind) != mem::discriminant(new) => {}
            _ => _ = prop.swap(self),
        }
    }
}

impl Prop {
    /// See `Node::change_links`.
    fn change_links(&mut self, change: &impl Fn(NodeId) -> NodeId) {
        match self {
            Self::Swap(component) | Self::Value(_, PropertyValue::Component(component)) => {
                *component = change(*component);
            }
            Self::Fills(fills) => {
                fills.iter_mut().for_each(|fill| fill.change_links(change));
            }
            Self::Strokes(strokes) => {
                let fills = strokes.iter_mut().map(|stroke| &mut stroke.fill);
                fills.for_each(|fill| fill.change_links(change));
            }
            _ => {}
        }
    }
}

impl Fill {
    fn change_links(&mut self, change: &impl Fn(NodeId) -> NodeId) {
        if let Paint::Pattern { source, .. } = &mut self.paint {
            *source = change(*source);
        }
    }
}

impl Node {
    /// Changes the IDs of all layers that this one uses, except for its children.
    pub fn change_links(&mut self, change: impl Fn(NodeId) -> NodeId) {
        self.paints_mut()
            .for_each(|fill| fill.change_links(&change));
        let components = self.component.iter_mut().chain(&mut self.component_set);
        for property in components.flat_map(|component| &mut component.properties) {
            if let PropertyValue::Component(id) = &mut property.default {
                *id = change(*id);
            }
            let preferred = property.preferred.iter_mut();
            preferred.for_each(|id| *id = change(*id));
        }
        let interactions = self.interactions.iter_mut();
        let actions = interactions.flat_map(|interaction| &mut interaction.actions);
        for action in actions {
            action.change_all(&mut |action| {
                if let Some(Some(target)) = action.target_mut() {
                    *target = change(*target);
                }
            });
        }
        for end in self
            .connector_mut()
            .into_iter()
            .flat_map(|line| &mut line.ends)
        {
            if let Anchor::Layer { node, .. } = end {
                *node = change(*node);
            }
        }
        if let NodeKind::Instance(instance) = &mut self.kind {
            instance.component = change(instance.component);
            for Override { path, prop } in &mut instance.overrides {
                path.iter_mut().for_each(|id| *id = change(*id));
                prop.change_links(&change);
            }
        }
    }
}

impl Instance {
    pub fn new(component: NodeId) -> Self {
        Self {
            component,
            overrides: vec![],
        }
    }

    /// Removes the override of this property.
    pub fn reset(&mut self, path: &[NodeId], prop: &Prop) {
        let is_same = |old: &Override| old.path == path && old.prop.is_same_kind(prop);
        self.overrides.retain(|old| !is_same(old));
    }

    /// Its component, and those that it uses in place of others.
    pub(crate) fn components(&self) -> impl Iterator<Item = NodeId> {
        let swapped = self
            .overrides
            .iter()
            .filter_map(|change| match change.prop {
                Prop::Swap(component) | Prop::Value(_, PropertyValue::Component(component)) => {
                    Some(component)
                }
                _ => None,
            });
        [self.component].into_iter().chain(swapped)
    }

    pub(crate) fn is_valid(&self) -> bool {
        self.overrides.iter().all(|change| {
            // An instance in here would be hidden from the search for loops.
            let is_instance = matches!(change.prop, Prop::Kind(NodeKind::Instance(_)));
            !is_instance && change.prop.check().is_ok()
        })
    }
}

impl Document {
    /// The layers that a layer shows: its children, and the component of an instance.
    pub(crate) fn contents(&self, id: NodeId) -> impl Iterator<Item = NodeId> {
        let node = self.nodes.get(&id);
        let children = node.into_iter().flat_map(|node| &node.children).copied();
        let instance = node.and_then(Node::instance);
        // The default of a property can be another component than the one in the layer.
        let default = self.linked(id, PropertyKind::Component);
        let default = default.and_then(|(_, property)| match property.default {
            PropertyValue::Component(component) => Some(component),
            _ => None,
        });
        let components = instance.into_iter().flat_map(Instance::components);
        children.chain(components).chain(default)
    }

    /// The components on all pages, in the order of the pages.
    pub fn components(&self) -> impl Iterator<Item = (PageId, NodeId)> {
        self.pages().iter().flat_map(|page| {
            let nodes = page
                .children
                .iter()
                .flat_map(|id| self.with_descendants(*id));
            let is_component =
                |id: &NodeId| self.node(*id).is_some_and(|node| node.component.is_some());
            nodes.filter(is_component).map(|id| (page.id, id))
        })
    }

    /// Gives an instance, or one inside of it, another component. A change stays if the new
    /// component has a layer with the same name and kind at the same place.
    pub fn swap_component(&self, node: &mut Node, path: &[NodeId], old: NodeId, new: NodeId) {
        if let NodeKind::Instance(instance) = &mut node.kind {
            instance.overrides.retain_mut(|change| {
                if change.path == path
                    && let Prop::Value(id, _) = &mut change.prop
                {
                    // The other component can have a property with the same name.
                    let new = self.same_property(old, *id, new);
                    *id = new.unwrap_or(*id);
                    return new.is_some();
                }
                let Some(inner) = change.path.get_mut(path.len()) else {
                    return true;
                };
                match self.counterpart(old, *inner, new) {
                    _ if !change.path.starts_with(path) => true,
                    Some(id) => {
                        change.path[path.len()] = id;
                        true
                    }
                    None => false,
                }
            });
        }
        node.change(path, Prop::Swap(new));
        if let NodeKind::Instance(instance) = &mut node.kind {
            self.use_values(instance);
        }
    }

    fn same_property(&self, old: NodeId, id: PropertyId, new: NodeId) -> Option<PropertyId> {
        let old = self.properties(old).iter().find(|old| old.id == id)?;
        let is_same = |new: &&Property| {
            new.id == id || new.name == old.name && new.default.kind() == old.default.kind()
        };
        self.properties(new).iter().find(is_same).map(|new| new.id)
    }

    /// The layer in `new` that has the same names and kinds around it as `layer` in `old`.
    fn counterpart(&self, old: NodeId, layer: NodeId, new: NodeId) -> Option<NodeId> {
        if layer == old {
            return Some(new);
        }
        let node = self.node(layer)?;
        let Parent::Node(parent) = node.parent else {
            return None;
        };
        let new_parent = self.counterpart(old, parent, new)?;
        let is_similar = |id: &&NodeId| {
            self.node(**id).is_some_and(|other| {
                other.name == node.name
                    && mem::discriminant(&other.kind) == mem::discriminant(&node.kind)
            })
        };
        let mut before = self.node(parent)?.children.iter();
        let before = before.by_ref().take_while(|id| **id != layer);
        let count = before.filter(is_similar).count();
        let candidates = self.node(new_parent)?.children.iter();
        candidates.filter(is_similar).nth(count).copied()
    }

    /// Whether `inner` appears somewhere inside of `outer`, also through instances.
    pub fn contains(&self, outer: NodeId, inner: NodeId) -> bool {
        let next = |id| self.contents(id).collect();
        self.reaches(outer, inner, next)
    }

    /// The components among these layers that something else still needs. Those that lie in
    /// another one of them are left out.
    pub fn needed_components(&self, dropped: &BTreeSet<NodeId>) -> Vec<NodeId> {
        let mut needed = vec![];
        let mut kept = BTreeSet::new();
        let mut open: Vec<_> = self.nodes.keys().copied().collect();
        open.retain(|id| !dropped.contains(id));
        while let Some(id) = open.pop() {
            let instance = self.node(id).and_then(Node::instance);
            for component in instance.into_iter().flat_map(Instance::components) {
                if !dropped.contains(&component) || kept.contains(&component) {
                    continue;
                }
                needed.push(component);
                // What a kept component shows is needed as well.
                let inner = self.with_descendants(component);
                open.extend(inner.into_iter().filter(|id| kept.insert(*id)));
            }
        }
        let is_top = |id: &NodeId| {
            let others = needed.iter().filter(|other| *other != id);
            !others
                .into_iter()
                .any(|other| self.with_descendants(*other).contains(id))
        };
        needed.iter().copied().filter(is_top).collect()
    }

    /// Forgets deleted components that no instance uses any more.
    pub fn remove_unused_components(&mut self) {
        let page = Parent::Page(PageId::REMOVED);
        let removed = self.children(page).unwrap_or_default().to_vec();
        let inside = removed.iter().flat_map(|id| self.with_descendants(*id));
        let needed = self.needed_components(&inside.collect());
        for id in removed {
            let inside = self.with_descendants(id);
            if !needed.iter().any(|needed| inside.contains(needed)) {
                self.nodes.retain(|id, _| !inside.contains(id));
                if let Some(children) = self.children_mut(page) {
                    children.retain(|child| *child != id);
                }
            }
        }
        self.pages
            .retain(|page| page.id != PageId::REMOVED || !page.children.is_empty());
    }

    /// Undoes the last operation if it has put a component into itself. `inner` is what
    /// was added to `outer`.
    pub(crate) fn refuse_loop(
        &mut self,
        outer: NodeId,
        inner: impl IntoIterator<Item = NodeId>,
        undo: Op,
    ) -> Result<Op, OpError> {
        if inner.into_iter().any(|inner| self.contains(inner, outer)) {
            self.apply(undo)?;
            return Err(OpError::ContainsItself);
        }
        Ok(undo)
    }

    /// Whether any component contains itself. Removes layers that nothing else shows,
    /// again and again. The layers of a loop always show each other, so they remain.
    pub(crate) fn has_loop(&self) -> bool {
        let mut shown: BTreeMap<_, usize> = self.nodes.keys().map(|id| (*id, 0)).collect();
        let all = self.nodes.keys().flat_map(|id| self.contents(*id));
        for id in all {
            // The component of an instance can be missing.
            if let Some(count) = shown.get_mut(&id) {
                *count += 1;
            }
        }
        let free = shown.iter().filter(|(_, count)| **count == 0);
        let mut free: Vec<_> = free.map(|(id, _)| *id).collect();
        let mut removed = 0;
        while let Some(id) = free.pop() {
            removed += 1;
            for inner in self.contents(id) {
                if let Some(count) = shown.get_mut(&inner) {
                    *count -= 1;
                    if *count == 0 {
                        free.push(inner);
                    }
                }
            }
        }
        removed < self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Page;
    use kurbo::Rect;

    fn frame(document: &mut Document, parent: Parent) -> NodeId {
        let node = Node::frame(parent, "Frame", Rect::new(0.0, 0.0, 10.0, 10.0));
        document.add_node(node).unwrap()
    }

    fn instance(parent: Parent, component: NodeId) -> Node {
        let kind = NodeKind::Instance(Instance::new(component));
        Node::new(parent, "Instance", Rect::ZERO, kind)
    }

    #[test]
    fn only_web_pages_are_links() {
        for link in [
            "https://example.com/a?b=c",
            " HTTPS://example.com ",
            "http://example.com",
        ] {
            assert_eq!(web_link(link), Some(link.trim()));
        }
        let refused = [
            "",
            "https://",
            "http://",
            "file:///C:/Windows/notepad.exe",
            "javascript:alert(1)",
            "https://example.com & calc",
            "C:\\notes",
            "äääää",
        ];
        for link in refused {
            assert_eq!(web_link(link), None, "{link}");
        }
    }

    #[test]
    fn a_component_cannot_contain_itself() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let [a, b, other] = [(); 3].map(|()| frame(&mut document, page));
        let inner = frame(&mut document, Parent::Node(a));
        assert_eq!(document.add_node(instance(Parent::Node(inner), a)), None);

        // Through another component.
        let in_b = document.add_node(instance(Parent::Node(b), a)).unwrap();
        let before = document.clone();
        assert_eq!(document.add_node(instance(Parent::Node(a), b)), None);
        let outside = document.add_node(instance(page, b)).unwrap();
        let into_a = Op::Move {
            node: outside,
            parent: Parent::Node(a),
            index: 0,
        };
        assert_eq!(document.apply(into_a), Err(OpError::ContainsItself));
        assert_eq!(document.node(a), before.node(a));

        // By changing the component of an instance, or of one inside of it.
        let allowed = document.add_node(instance(Parent::Node(a), other)).unwrap();
        let mut swapped = Instance::new(other);
        let path = vec![inner];
        let prop = Prop::Swap(b);
        swapped.overrides.push(Override { path, prop });
        for prop in [Prop::Swap(b), Prop::Kind(NodeKind::Instance(swapped))] {
            let set = Op::Set {
                node: allowed,
                prop,
            };
            assert_eq!(document.apply(set), Err(OpError::ContainsItself));
        }
        assert_eq!(document.validate(), Ok(()));

        // A damaged file.
        document.nodes.get_mut(&in_b).unwrap().kind = NodeKind::Instance(Instance::new(b));
        assert_eq!(document.validate(), Err(OpError::ContainsItself));
    }

    #[test]
    fn no_sequence_of_changes_creates_a_loop() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let frames = [(); 6].map(|()| frame(&mut document, page));
        let mut layers = vec![];
        // Not random, but different enough. Every run is the same.
        let mut number = 1_u64;
        let mut next = |count: usize| {
            number = number
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (number >> 33) as usize % count
        };
        let (mut done, mut refused) = (0, 0);
        for _ in 0..500 {
            let (outer, inner) = (frames[next(6)], frames[next(6)]);
            let parent = Parent::Node(outer);
            if layers.is_empty() || next(4) == 0 {
                layers.extend(document.add_node(instance(parent, inner)));
                continue;
            }
            let node = layers[next(layers.len())];
            let index = 0;
            let op = match next(4) {
                0 => Op::Move {
                    node,
                    parent,
                    index,
                },
                1 => Op::Move {
                    node: inner,
                    parent,
                    index,
                },
                2 => Op::Move {
                    node: inner,
                    parent: page,
                    index,
                },
                _ => Op::Set {
                    node,
                    prop: Prop::Swap(inner),
                },
            };
            let before = document.clone();
            match document.apply(op) {
                Ok(_) => done += 1,
                Err(_) => {
                    assert_eq!(document, before);
                    refused += 1;
                }
            }
            assert_eq!(document.validate(), Ok(()));
        }
        assert!(done > 50 && refused > 50, "{done} {refused}");
    }

    #[test]
    fn removed_components_stay_while_something_needs_them() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        // An instance of a, which contains one of b. Nothing uses c.
        let [a, b, c] = [(); 3].map(|()| frame(&mut document, page));
        document.add_node(instance(Parent::Node(a), b)).unwrap();
        let user = document.add_node(instance(page, a)).unwrap();
        let mut needed = document.needed_components(&BTreeSet::from([a, b, c]));
        needed.sort();
        assert_eq!(needed, [a, b]);

        let removed = Page::new(PageId::REMOVED, "Removed");
        let insert = |index| Op::InsertPage {
            page: removed.clone(),
            index,
        };
        assert_eq!(document.apply(insert(0)), Err(OpError::IndexTooLarge));
        document.apply(insert(1)).unwrap();
        for node in [a, b, c] {
            let parent = Parent::Page(PageId::REMOVED);
            let index = 0;
            let op = Op::Move {
                node,
                parent,
                index,
            };
            document.apply(op).unwrap();
        }
        assert_eq!(document.pages().len(), 1);
        document.remove_unused_components();
        assert_eq!(document.validate(), Ok(()));
        assert!(document.node(a).is_some() && document.node(b).is_some());
        assert!(document.node(c).is_none());
        document.apply(Op::Remove { node: user }).unwrap();
        document.remove_unused_components();
        assert!(document.nodes.is_empty());
        assert_eq!(document.pages.len(), 1);
    }

    #[test]
    fn a_missing_component_is_no_mistake() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let component = frame(&mut document, page);
        document.add_node(instance(page, component)).unwrap();
        document.apply(Op::Remove { node: component }).unwrap();
        assert_eq!(document.validate(), Ok(()));
    }
}
