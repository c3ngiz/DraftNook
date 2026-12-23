//! Properties of a component: settings with a name, which every instance can fill in.
//!
//! A layer inside the component is linked to a property, for example the text of a label to
//! "Label". Its own text is then only a rest from before. The component shows the default
//! value, and an instance its own one.

use std::collections::BTreeMap;
use std::mem;

use serde::{Deserialize, Serialize};

use crate::{Document, Instance, Node, NodeId, NodeKind, Override, Parent, Prop};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PropertyId(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Property {
    pub id: PropertyId,
    /// Only for people. Everything else uses the ID, so that a new name changes nothing.
    pub name: String,
    pub default: PropertyValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PropertyValue {
    Visible(bool),
    Text(String),
}

/// What a property changes in a layer. A layer has at most one property for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PropertyKind {
    Visible,
    Text,
}

impl PropertyValue {
    pub fn kind(&self) -> PropertyKind {
        match self {
            Self::Visible(_) => PropertyKind::Visible,
            Self::Text(_) => PropertyKind::Text,
        }
    }

    /// The value in a change of a layer, if a property could hold it.
    pub fn from_prop(prop: &Prop) -> Option<Self> {
        match prop {
            Prop::Visible(visible) => Some(Self::Visible(*visible)),
            Prop::Text(text) => Some(Self::Text(text.clone())),
            _ => None,
        }
    }

    /// The change that gives a layer this value.
    pub fn into_prop(self) -> Prop {
        match self {
            Self::Visible(visible) => Prop::Visible(visible),
            Self::Text(text) => Prop::Text(text),
        }
    }
}

impl PropertyKind {
    /// What a layer shows, if it has something of this kind.
    pub fn value_of(self, node: &Node) -> Option<PropertyValue> {
        match (self, &node.kind) {
            (Self::Visible, _) => Some(PropertyValue::Visible(node.visible)),
            (Self::Text, NodeKind::Text(content)) => {
                Some(PropertyValue::Text(content.text.clone()))
            }
            (Self::Text, _) => None,
        }
    }
}

impl Instance {
    /// `None` if it uses the default.
    pub fn value(&self, property: &Property) -> Option<&PropertyValue> {
        self.overrides.iter().find_map(|change| match &change.prop {
            Prop::Value(id, value) if *id == property.id && change.path.is_empty() => {
                Some(value).filter(|value| value.kind() == property.default.kind())
            }
            _ => None,
        })
    }
}

impl Node {
    /// Gives properties other IDs, wherever this layer uses or defines them.
    pub fn change_property_ids(&mut self, new: &BTreeMap<PropertyId, PropertyId>) {
        let change = |id: &mut PropertyId| *id = new.get(id).copied().unwrap_or(*id);
        let components = self.component.iter_mut().chain(&mut self.component_set);
        let properties = components.flat_map(|component| &mut component.properties);
        properties.for_each(|property| change(&mut property.id));
        self.links.values_mut().for_each(change);
        if let NodeKind::Instance(instance) = &mut self.kind {
            for Override { prop, .. } in &mut instance.overrides {
                if let Prop::Value(id, _) = prop {
                    change(id);
                }
            }
        }
    }
}

impl Document {
    pub fn reserve_property_id(&mut self) -> PropertyId {
        PropertyId(self.take_id())
    }

    /// All variants of a set have the same properties, which are stored in the set.
    pub fn property_owner(&self, component: NodeId) -> NodeId {
        self.set_of(component).unwrap_or(component)
    }

    pub fn properties(&self, component: NodeId) -> &[Property] {
        let owner = self.node(self.property_owner(component));
        owner.map_or(&[], Node::properties)
    }

    /// The property that decides about a layer, and the component or set it belongs to.
    /// `None` also if the layer was moved out of there.
    pub fn linked(&self, layer: NodeId, kind: PropertyKind) -> Option<(NodeId, &Property)> {
        let id = self.node(layer)?.links.get(&kind)?;
        let mut parent = self.node(layer)?.parent;
        while let Parent::Node(owner) = parent {
            let node = self.node(owner)?;
            let mut properties = node.properties().iter();
            let is_it =
                |property: &&Property| property.id == *id && property.default.kind() == kind;
            if let Some(property) = properties.find(is_it) {
                return Some((owner, property));
            }
            parent = node.parent;
        }
        None
    }

    /// The layers of a component that a property decides about.
    pub fn layers_with(&self, component: NodeId, property: PropertyId) -> Vec<NodeId> {
        let mut layers = self.with_descendants(component);
        let is_linked = |node: &Node| node.links.values().any(|id| *id == property);
        layers.retain(|id| self.node(*id).is_some_and(is_linked));
        layers
    }

    /// An instance never has a value for a property and another change of the same thing.
    /// So a change of a linked layer becomes a value of the instance around it.
    pub fn as_value(&self, path: &[NodeId], prop: Prop) -> (Vec<NodeId>, Prop) {
        let value = PropertyValue::from_prop(&prop);
        if let Some((layer, outer)) = path.split_last()
            && let Some(value) = value
            && let Some((_, property)) = self.linked(*layer, value.kind())
        {
            return (outer.to_vec(), Prop::Value(property.id, value));
        }
        (path.to_vec(), prop)
    }

    /// Does the same for all changes, after an instance or a component is different now.
    pub fn use_values(&self, instance: &mut Instance) {
        for change in mem::take(&mut instance.overrides) {
            let (path, prop) = self.as_value(&change.path, change.prop);
            let is_same = |old: &Override| old.path == path && old.prop.is_same_kind(&prop);
            if !instance.overrides.iter().any(is_same) {
                instance.overrides.push(Override { path, prop });
            }
        }
    }

    /// The values of all linked layers of a component, for this instance of it. Without
    /// an instance, these are the defaults.
    pub(crate) fn linked_values(
        &self,
        layer: NodeId,
        instance: Option<&Instance>,
    ) -> impl Iterator<Item = Prop> {
        let kinds = self
            .node(layer)
            .into_iter()
            .flat_map(|node| node.links.keys());
        kinds.filter_map(move |kind| {
            let (_, property) = self.linked(layer, *kind)?;
            let value = instance.and_then(|instance| instance.value(property));
            Some(value.unwrap_or(&property.default).clone().into_prop())
        })
    }
}

impl Node {
    /// Those that this layer defines as a component or as a set.
    pub fn properties(&self) -> &[Property] {
        let component = self.component_set.as_ref().or(self.component.as_ref());
        component.map_or(&[], |component| &component.properties)
    }
}
