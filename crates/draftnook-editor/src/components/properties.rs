//! Properties of components: creating them, and filling them in for an instance.

use std::collections::BTreeMap;

use draftnook_doc::{
    BindTarget, Component, Document, Instance, Node, NodeId, NodeKind, Op, Parent, Prop, Property,
    PropertyId, PropertyKind, PropertyValue,
};

use crate::Editor;
use crate::components::instances::forget_same;
use crate::editor::{common, free_name};

/// A property of the component that the selected instances show.
#[derive(Debug, PartialEq)]
pub struct PropertyChoice {
    pub property: Property,
    /// `None` if the instances have different ones.
    pub current: Option<PropertyValue>,
}

pub enum PropertyEdit {
    /// For the selected instances.
    SetValue(PropertyId, PropertyValue),
    SetDefault(PropertyId, PropertyValue),
    /// Whether this component is offered first.
    TogglePreferred(PropertyId, NodeId),
    Rename(PropertyId, String),
    /// About the component as a whole.
    Describe(String),
    /// Where to read more. See `web_link`.
    SetLink(String),
    /// All layers and instances keep their look.
    Delete(PropertyId),
    /// Connects the selected layers of a component to a property, or separates them.
    Link(PropertyKind, Option<PropertyId>),
    /// A new property that has the value of the selected layer.
    Create(PropertyKind),
}

impl Editor {
    /// The selected component or set, or the set around a selected variant.
    pub fn selected_owner(&self) -> Option<NodeId> {
        let [id] = self.selection[..] else {
            return None;
        };
        let owner = self.document.property_owner(id);
        let node = self.document.node(owner)?;
        let is_owner = node.component.is_some() || node.component_set.is_some();
        is_owner.then_some(owner)
    }

    pub fn property_name(&self, id: PropertyId) -> Option<&str> {
        let mut all = self.source.nodes().flat_map(|(_, node)| node.properties());
        let property = all.find(|property| property.id == id)?;
        Some(&property.name)
    }

    /// Empty if the instances belong to different components.
    pub fn property_choices(&self) -> Vec<PropertyChoice> {
        let instances = self.selection.iter().map(|id| self.document.instance(*id));
        let Some(instances) = instances.collect::<Option<Vec<_>>>() else {
            return vec![];
        };
        let mut owners = instances
            .iter()
            .map(|shown| self.source.property_owner(shown.component));
        let Some(first) = owners.next() else {
            return vec![];
        };
        if owners.any(|owner| owner != first) {
            return vec![];
        }
        let choices = self.source.properties(first).iter().map(|property| {
            let value =
                |shown: &&Instance| shown.value(property).unwrap_or(&property.default).clone();
            let mut values = instances.iter().map(value);
            let first = values.next();
            PropertyChoice {
                property: property.clone(),
                current: first.filter(|first| values.all(|value| value == *first)),
            }
        });
        choices.collect()
    }

    /// The component or set whose properties the selected layers can use.
    pub fn owner_around(&self) -> Option<NodeId> {
        common(self.selection.iter().map(|id| {
            if self.document.is_inside_instance(*id) {
                return None;
            }
            let mut parent = self.document.node(*id)?.parent;
            while let Parent::Node(id) = parent {
                let node = self.document.node(id)?;
                if node.component.is_some() {
                    return Some(self.document.property_owner(id));
                }
                parent = node.parent;
            }
            None
        }))
    }

    pub fn edit_properties(&mut self, edit: PropertyEdit) {
        match edit {
            PropertyEdit::SetValue(id, value) => self.set_property(id, &value),
            PropertyEdit::SetDefault(id, value) => {
                if let Some(owner) = self.selected_owner() {
                    self.commit(set_default(&self.source, owner, id, &value));
                }
            }
            PropertyEdit::TogglePreferred(id, component) => self.change_property(id, |property| {
                let preferred = &mut property.preferred;
                match preferred.iter().position(|other| *other == component) {
                    Some(index) => _ = preferred.remove(index),
                    None => preferred.push(component),
                }
            }),
            PropertyEdit::Rename(id, name) => {
                let name = name.trim().to_owned();
                if !name.is_empty() {
                    self.change_property(id, |property| property.name = name);
                }
            }
            PropertyEdit::Delete(id) => self.delete_property(id),
            PropertyEdit::Describe(text) => self.change_component(|component| {
                text.trim().clone_into(&mut component.description);
            }),
            PropertyEdit::SetLink(text) => self.change_component(|component| {
                text.trim().clone_into(&mut component.link);
            }),
            PropertyEdit::Link(kind, id) => {
                let owner = self.owner_around();
                let mut properties = owner
                    .map_or(&[][..], |id| self.source.properties(id))
                    .iter();
                let property = properties.find(|property| Some(property.id) == id);
                let default = property.map(|property| property.default.clone());
                let ops = self.link(kind, id, default.as_ref());
                self.commit(ops);
            }
            PropertyEdit::Create(kind) => self.create_property(kind, None),
        }
    }

    fn set_property(&mut self, id: PropertyId, value: &PropertyValue) {
        self.change_instances(|document, node, origin| {
            let prop = Prop::Value(id, value.clone());
            let old = document.value_in(node, &origin.path, id);
            if let (PropertyValue::Component(new), Some(PropertyValue::Component(old))) =
                (value, old)
                && let Some(shown) = &origin.shows
            {
                // The changes inside of the exchanged instance have to move along.
                for layer in document.layers_with(shown.component, id) {
                    let mut path = origin.path.clone();
                    path.push(layer);
                    document.swap_component(node, &path, old, *new);
                }
            }
            node.change(&origin.path, prop.clone());
            forget_same(document, node, &origin.path, &prop);
        });
    }

    fn change_property(&mut self, id: PropertyId, change: impl FnOnce(&mut Property)) {
        self.change_component(|component| {
            let mut properties = component.properties.iter_mut();
            properties.find(|property| property.id == id).map(change);
        });
    }

    fn change_component(&mut self, change: impl FnOnce(&mut Component)) {
        let op = self
            .selected_owner()
            .and_then(|owner| change_component(self.source.node(owner)?, owner, change));
        self.commit(op.into_iter().collect());
    }

    /// Lets a property of the component around each layer decide about it, for an agent.
    /// Creates the properties that do not exist with this name and kind. If one of them is
    /// not possible, this returns false and changes nothing.
    pub fn link_for_agent(&mut self, links: &[(NodeId, PropertyKind, &str)]) -> bool {
        self.as_agent(&[], |editor| {
            // Each link can need the property of an earlier one. Trying them out without a
            // layout is fast, and so all of them are one change.
            let before = editor.source.clone();
            let mut all = vec![];
            let mut is_possible = true;
            for (layer, kind, name) in links {
                editor.selection = vec![*layer];
                let ops = editor.link_ops(*kind, name);
                let mut applied = ops.iter().map(|op| editor.source.apply(op.clone()));
                is_possible &= applied.all(|result| result.is_ok());
                all.extend(ops);
            }
            let tried = std::mem::replace(&mut editor.source, before);
            let is_linked = |document: &Document| {
                links.iter().all(|(layer, kind, _)| {
                    let node = document.node(*layer);
                    node.is_some_and(|node| node.links.contains_key(kind))
                })
            };
            if !is_possible || !is_linked(&tried) {
                return false;
            }
            editor.source.reserve_ids_of(&tried);
            editor.commit_links(all);
            is_linked(&editor.source)
        })
    }

    /// Uses the property with this name, or creates it.
    fn link_ops(&mut self, kind: PropertyKind, name: &str) -> Vec<Op> {
        let owner = self.owner_around();
        let properties = owner.map_or(&[][..], |id| self.source.properties(id));
        let old = properties
            .iter()
            .find(|property| property.name == name && property.default.kind() == kind);
        match old {
            Some(old) => self.link(kind, Some(old.id), Some(&old.default)),
            None => self.new_property_ops(kind, Some(name)),
        }
    }

    fn commit_links(&mut self, ops: Vec<Op>) {
        let before = self.position();
        self.commit(ops);
        if self.position() != before {
            // Only now it is known what the changes of instances mean.
            let ops = self.changes_as_values();
            self.change(ops, true);
        }
    }

    fn create_property(&mut self, kind: PropertyKind, name: Option<&str>) {
        let ops = self.new_property_ops(kind, name);
        self.commit_links(ops);
    }

    /// Without a name, it is called like the layer.
    fn new_property_ops(&mut self, kind: PropertyKind, name: Option<&str>) -> Vec<Op> {
        let Some((layer, owner)) = self.selection.first().copied().zip(self.owner_around()) else {
            return vec![];
        };
        let Some(default) = self.document.shown_value(layer, kind) else {
            return vec![];
        };
        let Some(layer) = self.document.node(layer) else {
            return vec![];
        };
        let name = match (name, kind) {
            (Some(name), _) => name.to_owned(),
            (None, PropertyKind::Visible) => format!("Show {}", layer.name),
            (None, PropertyKind::Text | PropertyKind::Component) => layer.name.clone(),
        };
        let id = self.source.reserve_property_id();
        let Some(node) = self.source.node(owner) else {
            return vec![];
        };
        let new = change_properties(node, owner, |properties| {
            let is_free = |name: &str| properties.iter().all(|property| property.name != name);
            let name = free_name(&name, is_free);
            properties.push(Property {
                id,
                name,
                default: default.clone(),
                preferred: vec![],
            });
        });
        let mut ops: Vec<_> = new.into_iter().collect();
        ops.extend(self.link(kind, Some(id), Some(&default)));
        ops
    }

    /// With `value`, the layers show that from now on.
    fn link(
        &self,
        kind: PropertyKind,
        id: Option<PropertyId>,
        value: Option<&PropertyValue>,
    ) -> Vec<Op> {
        // A layer cannot follow a variable as well.
        let target = match kind {
            PropertyKind::Visible => Some(BindTarget::Visible),
            PropertyKind::Text => Some(BindTarget::Content),
            PropertyKind::Component => None,
        };
        let mut ops = vec![];
        for layer in &self.selection {
            let set = |prop| Op::Set { node: *layer, prop };
            ops.push(set(Prop::Link(kind, id)));
            if let Some(target) = target.filter(|_| id.is_some()) {
                ops.push(set(Prop::Binding(target, None)));
            }
            ops.extend(value.and_then(|value| give_value(&self.source, *layer, value)));
        }
        ops
    }

    /// Changes of instances from before a layer was linked become values.
    fn changes_as_values(&self) -> Vec<Op> {
        self.changed_nodes(|node| {
            if let NodeKind::Instance(instance) = &mut node.kind {
                self.source.use_values(instance);
            }
        })
    }

    /// The operations for all layers that are different after the change.
    fn changed_nodes(&self, change: impl Fn(&mut Node)) -> Vec<Op> {
        let ops = self.source.nodes().flat_map(|(id, old)| {
            let mut new = old.clone();
            change(&mut new);
            let set = |prop| Op::Set { node: id, prop };
            let links = PropertyKind::ALL.into_iter();
            let links = links.filter(|kind| old.links.get(kind) != new.links.get(kind));
            let links = links.map(|kind| Prop::Link(kind, new.links.get(&kind).copied()));
            let mut ops: Vec<_> = links.map(set).collect();
            if old.kind != new.kind {
                ops.push(set(Prop::Kind(new.kind)));
            }
            ops
        });
        ops.collect()
    }

    fn delete_property(&mut self, id: PropertyId) {
        let Some(owner) = self.selected_owner() else {
            return;
        };
        let Some(node) = self.source.node(owner) else {
            return;
        };
        let new = change_properties(node, owner, |properties| {
            properties.retain(|property| property.id != id);
        });
        let mut ops: Vec<_> = new.into_iter().collect();
        // The layers have the default as their own value already.
        for layer in self.source.layers_with(owner, id) {
            let kinds = self
                .source
                .node(layer)
                .into_iter()
                .flat_map(|node| &node.links);
            let kinds = kinds.filter(|(_, link)| **link == id);
            ops.extend(kinds.map(|(kind, _)| Op::Set {
                node: layer,
                prop: Prop::Link(*kind, None),
            }));
        }
        // The value of an instance becomes a change of each layer.
        for (instance, node) in self.source.nodes() {
            let mut new = node.clone();
            for change in node
                .instance()
                .into_iter()
                .flat_map(|shown| &shown.overrides)
            {
                let Prop::Value(_, value) = &change.prop else {
                    continue;
                };
                if !change.prop.is_same_kind(&Prop::Value(id, value.clone())) {
                    continue;
                }
                new.reset(&change.path, &change.prop);
                let shown = self.document.id_inside(instance, &change.path);
                let Some(shown) = self.document.instance(shown) else {
                    continue;
                };
                for layer in self.source.layers_with(shown.component, id) {
                    let mut path = change.path.clone();
                    path.push(layer);
                    new.change(&path, value.clone().into_prop());
                }
            }
            if new != *node {
                let prop = Prop::Kind(new.kind);
                ops.push(Op::Set {
                    node: instance,
                    prop,
                });
            }
        }
        self.commit(ops);
    }

    /// The operations that move the properties of these components to a set. Properties
    /// with the same name and kind become one.
    pub(crate) fn merged_properties(&self, components: &[NodeId]) -> (Vec<Property>, Vec<Op>) {
        let mut merged: Vec<Property> = vec![];
        let mut new_ids = BTreeMap::new();
        let mut ops = vec![];
        for component in components {
            let Some(node) = self.source.node(*component) else {
                continue;
            };
            for property in node.properties() {
                let is_same = |other: &&Property| {
                    other.name == property.name && other.default.kind() == property.default.kind()
                };
                match merged.iter().find(is_same) {
                    Some(other) => _ = new_ids.insert(property.id, other.id),
                    None => merged.push(property.clone()),
                }
            }
            ops.extend(change_properties(node, *component, Vec::clear));
        }
        if !new_ids.is_empty() {
            ops.extend(self.changed_nodes(|node| node.change_property_ids(&new_ids)));
        }
        (merged, ops)
    }
}

/// Changes the default of a property. The linked layers get it as their own value too, so
/// they keep their look without the property.
pub(crate) fn set_default(
    document: &Document,
    owner: NodeId,
    id: PropertyId,
    value: &PropertyValue,
) -> Vec<Op> {
    let change = document.node(owner).and_then(|node| {
        change_properties(node, owner, |properties| {
            let property = properties.iter_mut().find(|property| property.id == id);
            if let Some(property) = property {
                property.default = value.clone();
            }
        })
    });
    let layers = document.layers_with(owner, id).into_iter();
    let layers = layers.filter_map(|layer| give_value(document, layer, value));
    change.into_iter().chain(layers).collect()
}

fn give_value(document: &Document, layer: NodeId, value: &PropertyValue) -> Option<Op> {
    let old = document.node(layer)?;
    let mut new = old.clone();
    document.give_value(&mut new, value.clone());
    let prop = match value {
        _ if new == *old => return None,
        PropertyValue::Visible(visible) => Prop::Visible(*visible),
        // Only the words: all of the content would end the connection to a text style.
        PropertyValue::Text(text) => Prop::Text(text.clone()),
        PropertyValue::Component(_) => Prop::Kind(new.kind),
    };
    Some(Op::Set { node: layer, prop })
}

/// `None` if nothing is different.
fn change_properties(
    node: &Node,
    id: NodeId,
    change: impl FnOnce(&mut Vec<Property>),
) -> Option<Op> {
    change_component(node, id, |component| change(&mut component.properties))
}

fn change_component(node: &Node, id: NodeId, change: impl FnOnce(&mut Component)) -> Option<Op> {
    let old = node.as_component()?;
    let mut new = old.clone();
    change(&mut new);
    if new == *old {
        return None;
    }
    let prop = match node.component_set {
        Some(_) => Prop::ComponentSet(Some(new)),
        None => Prop::Component(Some(new)),
    };
    Some(Op::Set { node: id, prop })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, VariantEdit};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Fill, TextContent};

    /// A component with an icon and a label, and an instance of it.
    struct Example {
        editor: Editor,
        button: NodeId,
        layers: [NodeId; 2],
        instance: NodeId,
    }

    fn example() -> Example {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 80.0, 30.0);
        let mut button = Node::frame(page, "Button/Small", rect);
        button.component = Some(Component::default());
        let button = document.add_node(button).unwrap();
        let text = NodeKind::Text(TextContent::new("Button"));
        let layers = [("Icon", NodeKind::Rectangle), ("Label", text)].map(|(name, kind)| {
            let node = Node::new(Parent::Node(button), name, rect, kind);
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        editor.select(button);
        editor.run(Command::Duplicate);
        let instance = editor.selection[0];
        Example {
            editor,
            button,
            layers,
            instance,
        }
    }

    impl Example {
        fn create(&mut self, layer: usize, kind: PropertyKind) -> PropertyId {
            self.editor.select(self.layers[layer]);
            self.editor.edit_properties(PropertyEdit::Create(kind));
            self.editor
                .source
                .properties(self.button)
                .last()
                .unwrap()
                .id
        }

        fn edit(&mut self, node: NodeId, edit: PropertyEdit) {
            self.editor.select(node);
            self.editor.edit_properties(edit);
        }

        /// Whether the icon is visible, and the label.
        fn shown(&self, id: NodeId) -> (bool, String) {
            let document = &self.editor.document;
            let children = &document.node(id).unwrap().children;
            let label = self.editor.text(children[1]).unwrap().text.clone();
            (document.node(children[0]).unwrap().visible, label)
        }

        fn overrides(&self) -> usize {
            let node = self.editor.source.node(self.instance).unwrap();
            node.instance().unwrap().overrides.len()
        }
    }

    fn text(text: &str) -> PropertyValue {
        PropertyValue::Text(text.to_owned())
    }

    #[test]
    fn a_new_name_keeps_the_values() {
        let mut all = example();
        let (button, instance) = (all.button, all.instance);
        let icon = all.create(0, PropertyKind::Visible);
        let label = all.create(1, PropertyKind::Text);
        all.edit(
            instance,
            PropertyEdit::SetValue(icon, PropertyValue::Visible(false)),
        );
        all.edit(instance, PropertyEdit::SetValue(label, text("Send")));
        all.edit(button, PropertyEdit::Rename(label, "Title".to_owned()));
        assert_eq!(all.shown(instance), (false, "Send".to_owned()));
        assert_eq!(all.shown(button), (true, "Button".to_owned()));

        // A value that is the same as the default is not one.
        all.edit(instance, PropertyEdit::SetValue(label, text("Button")));
        assert_eq!(all.overrides(), 1);
        all.edit(button, PropertyEdit::SetDefault(label, text("OK")));
        assert_eq!(all.shown(instance).1, "OK");
        assert_eq!(all.shown(button).1, "OK");
    }

    #[test]
    fn typing_on_the_canvas_changes_the_property() {
        let mut all = example();
        // This change is older than the property.
        let old = all.editor.document.node(all.instance).unwrap().children[1];
        let set = |node, new: &str| Op::Set {
            node,
            prop: Prop::Text(new.to_owned()),
        };
        all.editor.commit(vec![set(old, "Old")]);
        let label = all.create(1, PropertyKind::Text);
        all.editor.select(all.instance);
        assert_eq!(all.editor.property_choices()[0].current, Some(text("Old")));
        all.editor.commit(vec![set(old, "New")]);
        assert_eq!(all.editor.property_choices()[0].current, Some(text("New")));
        assert_eq!(all.overrides(), 1);

        // In the component itself, it is the default.
        all.editor.commit(vec![set(all.layers[1], "Start")]);
        assert_eq!(
            all.editor.source.properties(all.button)[0].default,
            text("Start")
        );
        all.edit(all.button, PropertyEdit::Delete(label));
        assert_eq!(all.shown(all.instance).1, "New");
        assert_eq!(all.shown(all.button).1, "Start");
        assert!(all.editor.source.properties(all.button).is_empty());
    }

    #[test]
    fn an_instance_inside_of_another_component_has_values() {
        let mut all = example();
        let label = all.create(1, PropertyKind::Text);
        all.editor.select(all.instance);
        all.editor.run(Command::CreateComponent);
        let card = all.editor.selection[0];
        all.editor.run(Command::Duplicate);
        let outer = all.editor.selection[0];
        let inner = |all: &Example| all.editor.document.node(outer).unwrap().children[0];
        all.edit(all.instance, PropertyEdit::SetValue(label, text("Card")));
        let button = inner(&all);
        assert_eq!(all.shown(button).1, "Card");
        all.edit(button, PropertyEdit::SetValue(label, text("Mine")));
        assert_eq!(all.shown(inner(&all)).1, "Mine");
        assert_eq!(
            all.shown(all.editor.document.node(card).unwrap().children[0])
                .1,
            "Card"
        );
        // Back to what the card says.
        all.edit(button, PropertyEdit::SetValue(label, text("Card")));
        assert!(all.editor.changes(outer).is_empty());
    }

    #[test]
    fn a_description_belongs_to_the_component() {
        let mut all = example();
        all.create(1, PropertyKind::Text);
        all.edit(
            all.button,
            PropertyEdit::Describe(" For actions ".to_owned()),
        );
        let node = all.editor.source.node(all.button).unwrap();
        assert_eq!(node.as_component().unwrap().description, "For actions");
        assert_eq!(node.properties().len(), 1);
        // An instance has none of its own.
        all.edit(all.instance, PropertyEdit::Describe("Other".to_owned()));
        let node = all.editor.source.node(all.instance).unwrap();
        assert_eq!(node.as_component(), None);
    }

    #[test]
    fn an_icon_can_be_exchanged() {
        let mut all = example();
        let page = Parent::Page(all.editor.page());
        let icons = ["Plus", "Minus"].map(|name| {
            let mut icon = Node::frame(page, name, Rect::new(0.0, 0.0, 16.0, 16.0));
            icon.component = Some(Component::default());
            let icon = all.editor.source.add_node(icon).unwrap();
            let rect = Rect::new(0.0, 0.0, 9.0, 9.0);
            let line = Node::rectangle(Parent::Node(icon), "Line", rect, Color::hex(0));
            all.editor.source.add_node(line).unwrap();
            icon
        });
        let [plus, minus] = icons;
        let kind = NodeKind::Instance(Instance::new(plus));
        let icon = Node::new(Parent::Node(all.button), "Icon", Rect::ZERO, kind);
        let icon = all.editor.source.add_node(icon).unwrap();
        all.editor.refresh();
        all.layers[0] = icon;
        let id = all.create(0, PropertyKind::Component);
        let place = |all: &Example| all.editor.document.node(all.instance).unwrap().children[2];
        let shown = |all: &Example| {
            let component = all.editor.document.instance(place(all)).unwrap().component;
            let line = all.editor.document.node(place(all)).unwrap().children[0];
            let fill = all.editor.document.node(line).unwrap().fills[0].clone();
            (component, fill.color().unwrap())
        };
        let red = Color::hex(0xFF0000);
        let line = all.editor.document.node(place(&all)).unwrap().children[0];
        let prop = Prop::Fills(vec![Fill::solid(red)]);
        all.editor.commit(vec![Op::Set { node: line, prop }]);
        assert_eq!(shown(&all), (plus, red));

        // The red line comes along, no matter how the icon is exchanged.
        let instance = all.instance;
        all.edit(
            instance,
            PropertyEdit::SetValue(id, PropertyValue::Component(minus)),
        );
        assert_eq!(shown(&all), (minus, red));
        all.editor.select(place(&all));
        all.editor.swap_component(plus);
        assert_eq!(shown(&all), (plus, red));
        assert_eq!(all.overrides(), 1);
        all.edit(
            all.button,
            PropertyEdit::SetDefault(id, PropertyValue::Component(minus)),
        );
        assert_eq!(shown(&all).0, minus);

        // The button must not show itself.
        let button = PropertyValue::Component(all.button);
        all.edit(all.button, PropertyEdit::TogglePreferred(id, minus));
        let property = all.editor.source.properties(all.button)[0].clone();
        assert_eq!(all.editor.property_options(&property, None), [minus, plus]);
        all.edit(all.button, PropertyEdit::SetDefault(id, button.clone()));
        assert_eq!(all.editor.source.properties(all.button), [property]);
        let inside = Node::new(
            Parent::Node(plus),
            "Button",
            Rect::ZERO,
            NodeKind::Instance(Instance::new(all.button)),
        );
        all.editor.source.add_node(inside).unwrap();
        let bad = PropertyValue::Component(plus);
        all.edit(all.button, PropertyEdit::SetDefault(id, bad));
        assert_eq!(all.editor.source.validate(), Ok(()));
        assert_eq!(shown(&all).0, minus);
    }

    #[test]
    fn variants_share_their_properties() {
        let mut all = example();
        let first = all.create(1, PropertyKind::Text);
        all.edit(all.instance, PropertyEdit::SetValue(first, text("Send")));
        // Another component with its own property of the same name.
        let mut other = all.editor.source.subtree(all.button).unwrap();
        other = all.editor.source.renumber(&other).unwrap();
        other.nodes.get_mut(&other.root).unwrap().name = "Button/Large".to_owned();
        let large = other.root;
        let page = Parent::Page(all.editor.page());
        all.editor.commit(vec![Op::Insert {
            subtree: other,
            parent: page,
            index: 0,
        }]);
        let second = all.editor.source.properties(large)[0].id;
        assert_ne!(first, second);
        all.editor.select(all.button);
        all.editor.toggle(large);
        all.editor.run(Command::CombineVariants);
        let properties = all.editor.source.properties(large);
        assert_eq!(properties.len(), 1);
        assert_eq!(properties, all.editor.source.properties(all.button));

        all.editor.select(all.instance);
        let value = ("Property 1".to_owned(), "Large".to_owned());
        all.editor
            .edit_variants(VariantEdit::Choose(value.0, value.1));
        assert_eq!(all.shown(all.instance).1, "Send");
        let instance = all.editor.source.node(all.instance).unwrap().instance();
        assert_eq!(instance.unwrap().component, large);
        all.editor.run(Command::DetachInstance);
        assert_eq!(all.shown(all.instance).1, "Send");
    }
}
