//! Properties of components: creating them, and filling them in for an instance.

use std::collections::BTreeMap;

use draftnook_doc::{
    BindTarget, Instance, Node, NodeId, NodeKind, Op, Parent, Prop, Property, PropertyId,
    PropertyKind, PropertyValue,
};

use crate::Editor;
use crate::instances::forget_same;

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
    Rename(PropertyId, String),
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
        let mut owners = self.selection.iter().map(|id| {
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
        });
        let first = owners.next()??;
        owners.all(|owner| owner == Some(first)).then_some(first)
    }

    pub fn edit_properties(&mut self, edit: PropertyEdit) {
        match edit {
            PropertyEdit::SetValue(id, value) => {
                let prop = Prop::Value(id, value);
                self.change_instances(|document, node, origin| {
                    node.change(&origin.path, prop.clone());
                    forget_same(document, node, &origin.path, &prop);
                });
            }
            PropertyEdit::SetDefault(id, value) => self.change_property(id, |property| {
                property.default = value;
            }),
            PropertyEdit::Rename(id, name) => {
                let name = name.trim().to_owned();
                if !name.is_empty() {
                    self.change_property(id, |property| property.name = name);
                }
            }
            PropertyEdit::Delete(id) => self.delete_property(id),
            PropertyEdit::Link(kind, id) => {
                let ops = self.link(kind, id);
                self.commit(ops);
            }
            PropertyEdit::Create(kind) => self.create_property(kind),
        }
    }

    fn change_property(&mut self, id: PropertyId, change: impl FnOnce(&mut Property)) {
        let owner = self.selected_owner();
        let Some((owner, node)) = owner.and_then(|id| Some((id, self.source.node(id)?))) else {
            return;
        };
        let op = change_properties(node, owner, |properties| {
            properties
                .iter_mut()
                .find(|property| property.id == id)
                .map(change);
        });
        self.commit(op.into_iter().collect());
    }

    fn create_property(&mut self, kind: PropertyKind) {
        let layer = self
            .selection
            .first()
            .and_then(|id| self.document.node(*id));
        let Some((layer, owner)) = layer.zip(self.owner_around()) else {
            return;
        };
        let Some(default) = kind.value_of(layer) else {
            return;
        };
        let name = match kind {
            PropertyKind::Visible => format!("Show {}", layer.name),
            PropertyKind::Text => layer.name.clone(),
        };
        let id = self.source.reserve_property_id();
        let Some(node) = self.source.node(owner) else {
            return;
        };
        let new = change_properties(node, owner, |properties| {
            let is_free = |name: &String| properties.iter().all(|property| property.name != *name);
            let mut names = (2..).map(|number| format!("{name} {number}"));
            let name = match is_free(&name) {
                true => name,
                false => names.find(is_free).unwrap_or_default(),
            };
            properties.push(Property { id, name, default });
        });
        let mut ops: Vec<_> = new.into_iter().collect();
        ops.extend(self.link(kind, Some(id)));
        self.commit(ops);
        // Only now it is known what the changes of instances mean.
        let ops = self.changes_as_values();
        self.change(ops, true);
    }

    fn link(&self, kind: PropertyKind, id: Option<PropertyId>) -> Vec<Op> {
        let mut ops = vec![];
        for layer in &self.selection {
            let set = |prop| Op::Set { node: *layer, prop };
            let shown = self
                .document
                .node(*layer)
                .and_then(|node| kind.value_of(node));
            if id.is_none() {
                // Without the property, it keeps its look.
                ops.push(set(Prop::Link(kind, None)));
                ops.extend(shown.map(|value| set(value.into_prop())));
                continue;
            }
            // A layer cannot follow a variable as well.
            let target = match kind {
                PropertyKind::Visible => BindTarget::Visible,
                PropertyKind::Text => BindTarget::Content,
            };
            ops.push(set(Prop::Binding(target, None)));
            ops.push(set(Prop::Link(kind, id)));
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
            let links = [PropertyKind::Visible, PropertyKind::Text].into_iter();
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
        for layer in self.source.layers_with(owner, id) {
            let Some(shown) = self.document.node(layer) else {
                continue;
            };
            let kinds = shown.links.iter().filter(|(_, link)| **link == id);
            for (kind, _) in kinds {
                let set = |prop| Op::Set { node: layer, prop };
                ops.push(set(Prop::Link(*kind, None)));
                ops.extend(kind.value_of(shown).map(|value| set(value.into_prop())));
            }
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

/// `None` if nothing is different.
pub(crate) fn change_properties(
    node: &Node,
    id: NodeId,
    change: impl FnOnce(&mut Vec<Property>),
) -> Option<Op> {
    let mut properties = node.properties().to_vec();
    change(&mut properties);
    if properties == node.properties() {
        return None;
    }
    let is_set = node.component_set.is_some();
    let old = if is_set {
        &node.component_set
    } else {
        &node.component
    };
    let mut new = old.clone()?;
    new.properties = properties;
    let new = Some(new);
    let prop = if is_set {
        Prop::ComponentSet(new)
    } else {
        Prop::Component(new)
    };
    Some(Op::Set { node: id, prop })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, VariantEdit};
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Component, Document, TextContent};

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
