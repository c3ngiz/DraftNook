//! Named values, like `surface/card`, that layers can use instead of their own.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use serde::{Deserialize, Serialize};

use crate::{Color, Document, Node, NodeId, NodeKind, OpError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CollectionId(pub(crate) u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ModeId(pub(crate) u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VariableId(pub(crate) u64);

/// Variables that share their modes, for example all colors of an app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: CollectionId,
    pub name: String,
    /// At least one. The first one counts wherever nothing else was chosen.
    pub modes: Vec<Mode>,
    pub variables: Vec<Variable>,
}

/// Like Light and Dark: another value for each variable of a collection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mode {
    pub id: ModeId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub id: VariableId,
    /// Unique in its collection. `/` creates groups.
    pub name: String,
    pub kind: VariableKind,
    /// One for each mode.
    pub values: BTreeMap<ModeId, VariableValue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VariableKind {
    Color,
    Number,
    Text,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VariableValue {
    Color(Color),
    Number(f64),
    Text(String),
    Boolean(bool),
    /// The value of another variable of the same kind.
    Alias(VariableId),
}

/// The chosen mode of each collection. A collection that is missing uses its first one.
pub type Modes = BTreeMap<CollectionId, ModeId>;

impl VariableKind {
    pub fn default_value(self) -> VariableValue {
        match self {
            Self::Color => VariableValue::Color(Color::hex(0x7E7A73)),
            Self::Number => VariableValue::Number(0.0),
            Self::Text => VariableValue::Text(String::new()),
            Self::Boolean => VariableValue::Boolean(true),
        }
    }
}

impl VariableValue {
    /// `None` for an alias, which has the kind of its target.
    pub fn kind(&self) -> Option<VariableKind> {
        match self {
            Self::Color(_) => Some(VariableKind::Color),
            Self::Number(_) => Some(VariableKind::Number),
            Self::Text(_) => Some(VariableKind::Text),
            Self::Boolean(_) => Some(VariableKind::Boolean),
            Self::Alias(_) => None,
        }
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Color(color) => color.is_finite() && color.variable.is_none(),
            Self::Number(number) => crate::node::is_length(number.abs()),
            Self::Text(_) | Self::Boolean(_) | Self::Alias(_) => true,
        }
    }
}

impl Collection {
    /// The value of a variable in one mode, which can be an alias.
    fn value<'a>(&self, variable: &'a Variable, modes: &Modes) -> Option<&'a VariableValue> {
        let chosen = modes.get(&self.id);
        let chosen = chosen.and_then(|mode| variable.values.get(mode));
        chosen.or_else(|| variable.values.get(&self.modes.first()?.id))
    }
}

/// Finds variables fast, for calculating many values in a row.
pub(crate) struct Variables<'a>(BTreeMap<VariableId, (&'a Collection, &'a Variable)>);

impl<'a> Variables<'a> {
    pub fn new(collections: &'a [Collection]) -> Self {
        let all = collections.iter().flat_map(|collection| {
            let variables = collection.variables.iter();
            variables.map(move |variable| (variable.id, (collection, variable)))
        });
        Self(all.collect())
    }

    /// Follows aliases until there is a real value.
    pub fn resolve(&self, mut id: VariableId, modes: &Modes) -> Option<&'a VariableValue> {
        // More steps than variables would be a loop, which `check` does not allow.
        for _ in 0..=self.0.len() {
            let (collection, variable) = self.0.get(&id)?;
            match collection.value(variable, modes)? {
                VariableValue::Alias(next) => id = *next,
                value => return Some(value),
            }
        }
        None
    }
}

impl Document {
    /// Gives every layer the current values of its variables.
    pub(crate) fn apply_variables(&mut self) {
        let collections = mem::take(&mut self.collections);
        let variables = Variables::new(&collections);
        let modes = Modes::new();
        for node in self.nodes.values_mut() {
            for (target, id) in node.bindings.clone() {
                let value = variables.resolve(id, &modes);
                if let Some(prop) = value.and_then(|value| target.prop(node, value)) {
                    prop.swap(node);
                }
            }
        }
        let nodes = self.nodes.values_mut().flat_map(Node::colors_mut);
        let pages = self.pages.iter_mut().map(|page| &mut page.background);
        for color in nodes.chain(pages) {
            if let Some(id) = color.variable
                && let Some(VariableValue::Color(value)) = variables.resolve(id, &modes)
            {
                *color = Color {
                    variable: color.variable,
                    ..*value
                };
            }
        }
        self.collections = collections;
    }

    /// Texts whose size or content can depend on a variable. Those of instances only exist
    /// in a resolved document.
    pub fn bound_texts(&self) -> Vec<NodeId> {
        let texts = self.nodes.iter().filter(|(_, node)| {
            matches!(node.kind, NodeKind::Text(_)) && !node.bindings.is_empty()
        });
        texts.map(|(id, _)| *id).collect()
    }

    pub fn collections(&self) -> &[Collection] {
        &self.collections
    }

    pub fn variable(&self, id: VariableId) -> Option<&Variable> {
        let mut variables = self.collections.iter().flat_map(|all| &all.variables);
        variables.find(|variable| variable.id == id)
    }

    /// The value of a variable where these modes are chosen.
    pub fn variable_value(&self, id: VariableId, modes: &Modes) -> Option<&VariableValue> {
        Variables::new(&self.collections).resolve(id, modes)
    }

    /// Whether `variable` can point to `target` without a loop, in any mode.
    pub fn can_alias(&self, variable: VariableId, target: VariableId) -> bool {
        let kind = |id| self.variable(id).map(|variable| variable.kind);
        let mut found = BTreeSet::from([target]);
        let mut open = vec![target];
        while let Some(id) = open.pop() {
            let values = self.variable(id).into_iter();
            for value in values.flat_map(|variable| variable.values.values()) {
                if let VariableValue::Alias(next) = value
                    && found.insert(*next)
                {
                    open.push(*next);
                }
            }
        }
        kind(target).is_some() && kind(variable) == kind(target) && !found.contains(&variable)
    }

    pub fn reserve_collection_id(&mut self) -> CollectionId {
        CollectionId(self.take_id())
    }

    pub fn reserve_mode_id(&mut self) -> ModeId {
        ModeId(self.take_id())
    }

    pub fn reserve_variable_id(&mut self) -> VariableId {
        VariableId(self.take_id())
    }

    pub(crate) fn check_collections(&self, collections: &[Collection]) -> Result<(), OpError> {
        let mut ids = BTreeSet::new();
        let mut is_new = |id: u64| self.is_reserved_number(id) && ids.insert(id);
        for collection in collections {
            if !is_new(collection.id.0) {
                return Err(OpError::InvalidId);
            }
            if collection.modes.is_empty() {
                return Err(OpError::InvalidVariable);
            }
            if !collection.modes.iter().all(|mode| is_new(mode.id.0)) {
                return Err(OpError::InvalidId);
            }
            let mut names = BTreeSet::new();
            for variable in &collection.variables {
                if !is_new(variable.id.0) {
                    return Err(OpError::InvalidId);
                }
                if variable.name.is_empty() || !names.insert(&variable.name) {
                    return Err(OpError::NameTaken);
                }
                let mut modes = collection.modes.iter();
                let is_complete = variable.values.len() == collection.modes.len()
                    && modes.all(|mode| variable.values.contains_key(&mode.id));
                let mut values = variable.values.values();
                let is_valid = values.all(|value| {
                    value.is_valid() && value.kind().is_none_or(|kind| kind == variable.kind)
                });
                if !is_complete || !is_valid {
                    return Err(OpError::InvalidVariable);
                }
            }
        }
        check_aliases(collections)
    }
}

/// Every alias must lead to a variable of the same kind, and never back to itself.
fn check_aliases(collections: &[Collection]) -> Result<(), OpError> {
    let all = collections.iter().flat_map(|all| &all.variables);
    let all: BTreeMap<_, _> = all.map(|variable| (variable.id, variable)).collect();
    let targets = |variable: &Variable| {
        let values = variable.values.values();
        let targets = values.filter_map(|value| match value {
            VariableValue::Alias(target) => Some(*target),
            _ => None,
        });
        targets.collect::<Vec<_>>()
    };
    let mut pointed: BTreeMap<_, usize> = all.keys().map(|id| (*id, 0)).collect();
    for variable in all.values() {
        for target in targets(variable) {
            if all.get(&target).map(|target| target.kind) != Some(variable.kind) {
                return Err(OpError::InvalidVariable);
            }
            *pointed.entry(target).or_default() += 1;
        }
    }
    // Removes variables that nothing points to, again and again. Only loops remain.
    let free = pointed.iter().filter(|(_, count)| **count == 0);
    let mut free: Vec<_> = free.map(|(id, _)| *id).collect();
    let mut removed = 0;
    while let Some(id) = free.pop() {
        removed += 1;
        for target in targets(all[&id]) {
            let count = pointed.entry(target).or_default();
            *count -= 1;
            if *count == 0 {
                free.push(target);
            }
        }
    }
    match removed == all.len() {
        true => Ok(()),
        false => Err(OpError::ContainsItself),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Op;

    /// Light and Dark, with a variable for each list of values.
    fn collection(
        document: &mut Document,
        variables: &[(&str, VariableKind, [VariableValue; 2])],
    ) -> Collection {
        let [light, dark] = ["Light", "Dark"].map(|name| Mode {
            id: document.reserve_mode_id(),
            name: name.to_owned(),
        });
        let modes = [light.id, dark.id];
        let variables = variables.iter().map(|(name, kind, values)| Variable {
            id: document.reserve_variable_id(),
            name: (*name).to_owned(),
            kind: *kind,
            values: modes.into_iter().zip(values.clone()).collect(),
        });
        let variables = variables.collect();
        Collection {
            id: document.reserve_collection_id(),
            name: "Colors".to_owned(),
            modes: vec![light, dark],
            variables,
        }
    }

    fn color(hex: u32) -> VariableValue {
        VariableValue::Color(Color::hex(hex))
    }

    #[test]
    fn aliases_lead_to_the_value_of_the_mode() {
        let mut document = Document::new();
        let kind = VariableKind::Color;
        let primitives = [
            ("white", kind, [color(0xFFFFFF), color(0xFFFFFF)]),
            ("black", kind, [color(0), color(0)]),
        ];
        let primitives = collection(&mut document, &primitives);
        let [white, black] = [0, 1].map(|index| primitives.variables[index].id);
        let alias = VariableValue::Alias;
        let semantic = [("surface/card", kind, [alias(white), alias(black)])];
        let semantic = collection(&mut document, &semantic);
        let card = semantic.variables[0].id;
        let widgets = [("button", kind, [alias(card), alias(card)])];
        let widgets = collection(&mut document, &widgets);
        let button = widgets.variables[0].id;
        let dark = Modes::from([(semantic.id, semantic.modes[1].id)]);
        let op = Op::SetCollections(vec![primitives, semantic, widgets]);
        let undo = document.apply(op).unwrap();

        for (modes, expected) in [(Modes::new(), 0xFFFFFF), (dark, 0)] {
            let value = document.variable_value(button, &modes);
            assert_eq!(value, Some(&color(expected)));
        }
        assert!(!document.can_alias(white, button));
        assert!(document.can_alias(button, black));
        document.apply(undo).unwrap();
        assert!(document.collections().is_empty());
    }

    #[test]
    fn impossible_variables_are_refused() {
        let mut document = Document::new();
        let kind = VariableKind::Color;
        let values = || [color(0), color(0)];
        let good = collection(
            &mut document,
            &[
                ("a", kind, values()),
                ("b", kind, values()),
                (
                    "size",
                    VariableKind::Number,
                    [8.0, 8.0].map(VariableValue::Number),
                ),
            ],
        );
        let [a, b, size] = [0, 1, 2].map(|index| good.variables[index].id);
        let dark = good.modes[1].id;
        type Break = Box<dyn Fn(&mut Collection)>;
        let set = |index: usize, value: VariableValue| -> Break {
            Box::new(move |all| _ = all.variables[index].values.insert(dark, value.clone()))
        };
        let cases: Vec<(Break, OpError)> = vec![
            (set(0, VariableValue::Alias(a)), OpError::ContainsItself),
            (set(0, VariableValue::Alias(size)), OpError::InvalidVariable),
            (set(0, VariableValue::Number(1.0)), OpError::InvalidVariable),
            (
                set(2, VariableValue::Number(f64::NAN)),
                OpError::InvalidVariable,
            ),
            (
                Box::new(|all| all.variables[1].name = "a".to_owned()),
                OpError::NameTaken,
            ),
            (
                Box::new(|all| _ = all.modes.pop()),
                OpError::InvalidVariable,
            ),
            (
                Box::new(|all| all.variables[1].id = all.variables[0].id),
                OpError::InvalidId,
            ),
        ];
        for (index, (change, error)) in cases.iter().enumerate() {
            let mut broken = good.clone();
            change(&mut broken);
            let result = document.apply(Op::SetCollections(vec![broken]));
            assert_eq!(result, Err(*error), "case {index}");
        }
        // A loop through two of them, in different modes.
        let mut broken = good.clone();
        let light = good.modes[0].id;
        broken.variables[0]
            .values
            .insert(light, VariableValue::Alias(b));
        broken.variables[1]
            .values
            .insert(dark, VariableValue::Alias(a));
        let result = document.apply(Op::SetCollections(vec![broken]));
        assert_eq!(result, Err(OpError::ContainsItself));
        assert!(document.apply(Op::SetCollections(vec![good])).is_ok());
    }
}
