//! IDs that are the same in every file, so that a library and the files that use it agree
//! about what is what.
//!
//! In a file, IDs count up from zero. The same number means something else in the next
//! file. So a library mixes the numbers with its own ID before others see them.

use std::collections::BTreeMap;
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::mem;

use serde::{Deserialize, Serialize};

use crate::variables::expression::replace_names;
use crate::{
    Action, CollectionId, Color, Document, Effect, Fill, Interaction, ItemId, Modes, Node, NodeId,
    NodeKind, Paint, Parent, Prop, Property, PropertyValue, Style, StyleId, StyleValue,
    VariableValue,
};

/// Identifies a file that is a library. It stays the same when the file gets a new name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FileId(u64);

/// The highest bit marks layers that an instance shows, and the next one items of a library.
const LIBRARY: u64 = 1 << 62;

impl FileId {
    /// 64 bits are enough for the libraries of one person. The standard library gets its
    /// random numbers from the system.
    pub fn random() -> Self {
        Self(RandomState::new().hash_one("library"))
    }

    /// The ID of an item in the published file.
    pub fn item(self, id: ItemId) -> ItemId {
        ItemId(self.shared(id.0))
    }

    /// The ID of something in this library, for all files. An item that the library has
    /// from another one keeps its ID, so both ways lead to the same item.
    fn shared(self, id: u64) -> u64 {
        match is_shared(id) {
            true => id,
            false => (mixed(self.0, id) >> 2) | LIBRARY,
        }
    }
}

/// The name of its published file.
impl fmt::Display for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

/// Whether it belongs to an item of a library.
pub(crate) fn is_shared(id: u64) -> bool {
    id >> 62 == 1
}

impl NodeId {
    /// Whether it was copied from a library.
    pub fn is_shared(self) -> bool {
        is_shared(self.0)
    }
}

impl StyleId {
    pub fn is_shared(self) -> bool {
        is_shared(self.0)
    }
}

impl CollectionId {
    pub fn is_shared(self) -> bool {
        is_shared(self.0)
    }
}

/// Mixes both numbers, so that different pairs practically never have the same result.
pub(crate) fn mixed(first: u64, second: u64) -> u64 {
    let mix = |value: u64| {
        let value = (value ^ (value >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        (value ^ (value >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9)
    };
    let mixed = mix(mix(first.wrapping_add(1)) ^ second);
    mixed ^ (mixed >> 32)
}

/// What an ID stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdKind {
    /// Needed to show the layer: a component, or the source of a pattern.
    Layer,
    /// Part of a layer, or the goal of an interaction. It can be missing.
    Other,
    Variable,
    Style,
    /// Of a collection or mode. A variable never comes without them.
    Collection,
}

/// Called for every ID. It can look at it or change it.
pub(crate) type Visit<'a> = dyn FnMut(IdKind, &mut u64) + 'a;

fn color(color: &mut Color, visit: &mut Visit) {
    if let Some(id) = &mut color.variable {
        visit(IdKind::Variable, &mut id.0);
    }
}

fn fill(fill: &mut Fill, visit: &mut Visit) {
    match &mut fill.paint {
        Paint::Solid(solid) => color(solid, visit),
        Paint::Gradient(gradient) => {
            let stops = gradient.stops.iter_mut();
            stops.for_each(|stop| color(&mut stop.color, visit));
        }
        Paint::Pattern { source, .. } => visit(IdKind::Layer, &mut source.0),
        Paint::Image { .. } => {}
    }
}

fn effect(effect: &mut Effect, visit: &mut Visit) {
    if let Some(shadow) = effect.kind.color_mut() {
        color(shadow, visit);
    }
}

fn modes(modes: &mut Modes, visit: &mut Visit) {
    let changed = mem::take(modes)
        .into_iter()
        .map(|(mut collection, mut mode)| {
            visit(IdKind::Collection, &mut collection.0);
            visit(IdKind::Collection, &mut mode.0);
            (collection, mode)
        });
    *modes = changed.collect();
}

fn value(value: &mut PropertyValue, visit: &mut Visit) {
    if let PropertyValue::Component(id) = value {
        visit(IdKind::Layer, &mut id.0);
    }
}

fn property(property: &mut Property, visit: &mut Visit) {
    visit(IdKind::Other, &mut property.id.0);
    value(&mut property.default, visit);
    let preferred = property.preferred.iter_mut();
    preferred.for_each(|id| visit(IdKind::Other, &mut id.0));
}

fn formula(formula: &mut String, visit: &mut Visit) {
    *formula = replace_names(formula, |name| {
        let mut id = name.strip_prefix('#')?.parse().ok()?;
        visit(IdKind::Variable, &mut id);
        Some(format!("{{#{id}}}"))
    });
}

fn interaction(interaction: &mut Interaction, visit: &mut Visit) {
    for action in &mut interaction.actions {
        action.change_all(&mut |action| match action {
            Action::SetVariable { variable, to } => {
                if let Some(id) = variable {
                    visit(IdKind::Variable, &mut id.0);
                }
                formula(to, visit);
            }
            Action::SetMode {
                mode: Some((collection, mode)),
            } => {
                visit(IdKind::Collection, &mut collection.0);
                visit(IdKind::Collection, &mut mode.0);
            }
            Action::If { branches, .. } => {
                let conditions = branches.iter_mut().map(|branch| &mut branch.condition);
                conditions.for_each(|condition| formula(condition, visit));
            }
            action => {
                if let Some(Some(target)) = action.target_mut() {
                    visit(IdKind::Other, &mut target.0);
                }
            }
        });
    }
}

impl Prop {
    pub(crate) fn visit_ids(&mut self, visit: &mut Visit) {
        match self {
            Self::Fills(fills) => fills.iter_mut().for_each(|new| fill(new, visit)),
            Self::Strokes(strokes) => {
                let fills = strokes.iter_mut().map(|stroke| &mut stroke.fill);
                fills.for_each(|new| fill(new, visit));
            }
            Self::Effects(effects) => effects.iter_mut().for_each(|new| effect(new, visit)),
            Self::Interactions(all) => all.iter_mut().for_each(|new| interaction(new, visit)),
            Self::Kind(kind) => visit_kind(kind, visit),
            Self::Swap(component) => visit(IdKind::Layer, &mut component.0),
            Self::Component(Some(component)) | Self::ComponentSet(Some(component)) => {
                let properties = component.properties.iter_mut();
                properties.for_each(|new| property(new, visit));
            }
            Self::Link(_, Some(id)) => visit(IdKind::Other, &mut id.0),
            Self::Value(id, new) => {
                visit(IdKind::Other, &mut id.0);
                value(new, visit);
            }
            Self::Binding(_, Some(id)) => visit(IdKind::Variable, &mut id.0),
            Self::Style(_, Some(id)) => visit(IdKind::Style, &mut id.0),
            Self::Mode(collection, mode) => {
                visit(IdKind::Collection, &mut collection.0);
                if let Some(mode) = mode {
                    visit(IdKind::Collection, &mut mode.0);
                }
            }
            _ => {}
        }
    }
}

fn visit_kind(kind: &mut NodeKind, visit: &mut Visit) {
    if let NodeKind::Instance(instance) = kind {
        visit(IdKind::Layer, &mut instance.component.0);
        for change in &mut instance.overrides {
            let path = change.path.iter_mut();
            path.for_each(|id| visit(IdKind::Other, &mut id.0));
            change.prop.visit_ids(visit);
        }
    }
}

impl Node {
    /// Connectors are left out, because they only exist on boards.
    pub(crate) fn visit_ids(&mut self, visit: &mut Visit) {
        if let Parent::Node(parent) = &mut self.parent {
            visit(IdKind::Other, &mut parent.0);
        }
        let children = self.children.iter_mut();
        children.for_each(|id| visit(IdKind::Other, &mut id.0));
        self.paints_mut().for_each(|new| fill(new, visit));
        self.effects.iter_mut().for_each(|new| effect(new, visit));
        let interactions = self.interactions.iter_mut();
        interactions.for_each(|new| interaction(new, visit));
        visit_kind(&mut self.kind, visit);
        let components = self.component.iter_mut().chain(&mut self.component_set);
        let properties = components.flat_map(|component| &mut component.properties);
        properties.for_each(|new| property(new, visit));
        let links = self.links.values_mut();
        links.for_each(|id| visit(IdKind::Other, &mut id.0));
        let bindings = self.bindings.values_mut();
        bindings.for_each(|id| visit(IdKind::Variable, &mut id.0));
        let styles = self.styles.values_mut();
        styles.for_each(|id| visit(IdKind::Style, &mut id.0));
        modes(&mut self.modes, visit);
    }
}

impl Style {
    pub(crate) fn visit_ids(&mut self, visit: &mut Visit) {
        visit(IdKind::Style, &mut self.id.0);
        match &mut self.value {
            StyleValue::Fills(fills) => fills.iter_mut().for_each(|new| fill(new, visit)),
            StyleValue::Effects(effects) => effects.iter_mut().for_each(|new| effect(new, visit)),
            StyleValue::Text(_) | StyleValue::Guides(_) => {}
        }
    }
}

impl crate::Collection {
    pub(crate) fn visit_ids(&mut self, visit: &mut Visit) {
        visit(IdKind::Collection, &mut self.id.0);
        for mode in &mut self.modes {
            visit(IdKind::Collection, &mut mode.id.0);
        }
        for variable in &mut self.variables {
            visit(IdKind::Variable, &mut variable.id.0);
            let values = mem::take(&mut variable.values).into_iter();
            let changed = values.map(|(mut mode, mut value)| {
                visit(IdKind::Collection, &mut mode.0);
                if let VariableValue::Alias(target) = &mut value {
                    visit(IdKind::Variable, &mut target.0);
                }
                (mode, value)
            });
            variable.values = changed.collect();
        }
    }
}

impl Document {
    /// The ID for publishing. This is not a change that can be undone, because then the
    /// next publishing would create a second library.
    pub fn file_id(&mut self) -> FileId {
        *self.file_id.get_or_insert_with(FileId::random)
    }

    /// `None` for a file that was never published.
    pub fn published_id(&self) -> Option<FileId> {
        self.file_id
    }

    /// Makes a copied file a library of its own.
    pub fn renew_file_id(&mut self) {
        self.file_id = Some(FileId::random());
    }

    /// The same document with IDs that are the same in every file.
    pub fn with_shared_ids(&self, file: FileId) -> Self {
        let mut document = self.clone();
        let visit = &mut |_: IdKind, id: &mut u64| *id = file.shared(*id);
        for page in &mut document.pages {
            color(&mut page.background, visit);
            modes(&mut page.modes, visit);
            for id in &mut page.children {
                visit(IdKind::Other, &mut id.0);
            }
            for flow in &mut page.flows {
                visit(IdKind::Other, &mut flow.start.0);
            }
        }
        let nodes = mem::take(&mut document.nodes).into_iter();
        let nodes = nodes.map(|(mut id, mut node)| {
            visit(IdKind::Other, &mut id.0);
            node.visit_ids(visit);
            (id, node)
        });
        document.nodes = nodes.collect::<BTreeMap<_, _>>();
        for style in &mut document.styles {
            style.visit_ids(visit);
        }
        for collection in &mut document.collections {
            collection.visit_ids(visit);
        }
        document
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Branch, Trigger, VariableId};
    use kurbo::Rect;

    #[test]
    fn a_library_changes_every_id_only_once() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut node = Node::rectangle(page, "Card", Rect::ZERO, Color::hex(0));
        node.interactions = vec![Interaction {
            trigger: Trigger::Click,
            actions: vec![Action::If {
                branches: vec![Branch {
                    condition: "{#7} > 2".to_owned(),
                    actions: vec![Action::SetVariable {
                        variable: Some(VariableId(7)),
                        to: "{#7} + 1".to_owned(),
                    }],
                }],
                otherwise: vec![],
            }],
        }];
        let node = document.add_node(node).unwrap();
        let file = FileId::random();
        let shared = document.with_shared_ids(file);
        assert_eq!(shared.validate(), Ok(()));
        // A library that uses this one passes the IDs on.
        assert_eq!(shared.with_shared_ids(FileId::random()), shared);

        let variable = VariableId(file.shared(7));
        let node = shared.node(NodeId(file.shared(node.0))).unwrap();
        let Action::If { branches, .. } = &node.interactions[0].actions[0] else {
            panic!("{:?}", node.interactions);
        };
        assert_eq!(branches[0].condition, format!("{{#{}}} > 2", variable.0));
        let expected = Action::SetVariable {
            variable: Some(variable),
            to: format!("{{#{}}} + 1", variable.0),
        };
        assert_eq!(branches[0].actions, [expected]);
    }
}
