//! Changes of the design system: components, variants and variables.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::Point;
use draftnook_doc::{
    BindTarget, Collection, Component, Mode, Op, PageProp, Prop, Sizing, Variable, VariableId,
    VariableKind, VariableValue, sizing_of,
};
use draftnook_editor::keep_groups_together;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ids;
use crate::props::read_color;
use crate::queue::Design;
use crate::read::{find, find_page, outcome, page, start};
use crate::write::{check_instance, commit, find_holder, index_in};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateComponent {
    /// A frame.
    id: String,
    /// When and how to use it.
    #[serde(default)]
    description: String,
}

pub(crate) fn create_component(
    design: &mut Design,
    new: &CreateComponent,
) -> Result<Value, String> {
    let id = find(design, &new.id)?;
    let document = design.editor.document();
    let is_plain = document.node(id).is_some_and(|node| {
        node.is_frame() && node.component.is_none() && node.component_set.is_none()
    });
    if !is_plain || document.origin(id).is_some() {
        return Err("id: only a frame can become a component, and only once".to_owned());
    }
    let component = Component {
        description: new.description.clone(),
        ..Component::default()
    };
    let prop = Prop::Component(Some(component));
    let ops = vec![Op::Set { node: id, prop }];
    commit(design, ops, "Created a component".to_owned(), &[id])?;
    Ok(outcome(design, &[id], false))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateInstance {
    /// The ID of the component. See list_components.
    component: String,
    /// The page or the layer that gets it. Without it, this is the page that is shown.
    parent: Option<String>,
    /// After how many children of `parent` it goes. Without it, it comes last.
    index: Option<usize>,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
}

pub(crate) fn create_instance(design: &mut Design, new: &CreateInstance) -> Result<Value, String> {
    let component = find(design, &new.component)?;
    let node = design.editor.document().node(component);
    if node.is_none_or(|node| node.component.is_none()) {
        return Err("component: this layer is none. Use list_components.".to_owned());
    }
    let parent = find_holder(design, new.parent.as_deref())?;
    let index = index_in(design, parent, new.index)?;
    let copy = design.editor.copy_of(component);
    let mut subtree = copy.ok_or("component: it cannot be shown")?;
    let root = subtree.root;
    if let Some(node) = subtree.nodes.get_mut(&root) {
        node.transform.position = Point::new(new.x, new.y);
    }
    design.editor.keep_shown_size(&mut subtree, parent);
    let op = Op::Insert {
        subtree,
        parent,
        index,
    };
    commit(design, vec![op], "Added an instance".to_owned(), &[root])?;
    Ok(outcome(design, &[root], true))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetVariant {
    /// An instance.
    id: String,
    /// The new values, such as `{"State": "Hover"}`. The others stay, if there is a variant
    /// like that.
    values: BTreeMap<String, String>,
}

pub(crate) fn set_variant(design: &mut Design, new: &SetVariant) -> Result<Value, String> {
    let id = find(design, &new.id)?;
    let document = design.editor.document();
    let instance = document
        .instance(id)
        .ok_or("id: this layer is no instance")?;
    let mut component = instance.component;
    for (name, value) in &new.values {
        let next = document.variant_with(component, name, value);
        component = next.ok_or_else(|| {
            let set = document.set_of(component);
            let options = set.map_or(vec![], |set| document.variant_options(set));
            let options: BTreeMap<_, _> = options.into_iter().collect();
            let wanted = format!("{}={}", start(name), start(value));
            format!("values: there is no variant with {wanted}, but these: {options:?}")
        })?;
    }
    let ops = design.editor.swap_ops(&[id], component);
    commit(design, ops, "Chose a variant".to_owned(), &[id])?;
    Ok(outcome(design, &[id], true))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetVariables {
    /// The name of the collection.
    collection: String,
    /// Modes that the collection needs, such as Light and Dark. Missing ones are created.
    #[serde(default)]
    modes: Vec<String>,
    #[serde(default)]
    variables: Vec<NewVariable>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
struct NewVariable {
    /// `/` creates groups: `surface/card`.
    name: String,
    /// Only needed for new ones.
    kind: Option<NewVariableKind>,
    /// The value for each mode, by the name of the mode. A new variable uses the first one
    /// for all modes that are missing here.
    values: BTreeMap<String, NewValue>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum NewVariableKind {
    Color,
    Number,
    Text,
    Boolean,
}

/// A color is a text like `#RRGGBB`.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(crate = "schemars")]
enum NewValue {
    Boolean(bool),
    Number(f64),
    Text(String),
    /// The value of another variable of the same kind, by its ID.
    Alias {
        alias: String,
    },
}

pub(crate) fn set_variables(design: &mut Design, new: &SetVariables) -> Result<Value, String> {
    let mut all = design.editor.document().collections().to_vec();
    let name = new.collection.trim();
    if !is_name(name) {
        return Err("collection: needs 1 to 200 letters".to_owned());
    }
    let position = all.iter().position(|other| other.name == name);
    let position = position.unwrap_or_else(|| {
        all.push(Collection {
            id: design.editor.reserve_collection_id(),
            name: name.to_owned(),
            modes: vec![],
            variables: vec![],
        });
        all.len() - 1
    });
    let collection = &mut all[position];
    let mut wanted = new.modes.clone();
    if wanted.is_empty() && collection.modes.is_empty() {
        wanted.push("Mode 1".to_owned());
    }
    for name in wanted {
        add_mode(design, collection, &name)?;
    }
    let mut changed = vec![];
    for variable in &new.variables {
        let id = set_variable(design, collection, variable).map_err(|error| {
            format!(
                "Nothing was changed. \"{}\": {error}",
                start(&variable.name)
            )
        })?;
        changed.push(json!({ "id": ids::variable(id), "name": variable.name }));
    }
    keep_groups_together(&mut collection.variables);
    let text = format!("Changed the variables of {}", start(name));
    commit(design, vec![Op::SetCollections(all)], text, &[])?;
    Ok(changed.into())
}

pub(crate) fn is_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 200
}

/// A new mode starts with the values of the last one.
fn add_mode(design: &mut Design, collection: &mut Collection, name: &str) -> Result<(), String> {
    if !is_name(name) {
        return Err("modes: each name needs 1 to 200 letters".to_owned());
    }
    if collection.modes.iter().any(|mode| mode.name == name) {
        return Ok(());
    }
    let id = design.editor.reserve_mode_id();
    let last = collection.modes.last().map(|mode| mode.id);
    for variable in &mut collection.variables {
        let value = last.and_then(|last| variable.values.get(&last)).cloned();
        let value = value.unwrap_or(variable.kind.default_value());
        variable.values.insert(id, value);
    }
    let name = name.to_owned();
    collection.modes.push(Mode { id, name });
    Ok(())
}

fn set_variable(
    design: &mut Design,
    collection: &mut Collection,
    new: &NewVariable,
) -> Result<VariableId, String> {
    if !is_name(&new.name) {
        return Err("name: needs 1 to 200 letters".to_owned());
    }
    let old = collection
        .variables
        .iter()
        .position(|old| old.name == new.name);
    let kind = match (old, new.kind) {
        (Some(old), _) => collection.variables[old].kind,
        (None, Some(NewVariableKind::Color)) => VariableKind::Color,
        (None, Some(NewVariableKind::Number)) => VariableKind::Number,
        (None, Some(NewVariableKind::Text)) => VariableKind::Text,
        (None, Some(NewVariableKind::Boolean)) => VariableKind::Boolean,
        (None, None) => return Err("kind: a new variable needs one".to_owned()),
    };
    let mut values = BTreeMap::new();
    for (name, value) in &new.values {
        let mode = collection.modes.iter().find(|mode| mode.name == *name);
        let mode = mode.ok_or_else(|| {
            let names: Vec<_> = collection.modes.iter().map(|mode| &mode.name).collect();
            format!(
                "values: there is no mode \"{}\", but {names:?}",
                start(name)
            )
        })?;
        values.insert(mode.id, read_value(design, kind, value)?);
    }
    if let Some(old) = old {
        let old = &mut collection.variables[old];
        old.values.append(&mut values);
        return Ok(old.id);
    }
    let first = collection
        .modes
        .iter()
        .find_map(|mode| values.get(&mode.id));
    let first = first.cloned().unwrap_or(kind.default_value());
    for mode in &collection.modes {
        values.entry(mode.id).or_insert_with(|| first.clone());
    }
    let id = design.editor.reserve_variable_id();
    collection.variables.push(Variable {
        id,
        name: new.name.clone(),
        kind,
        values,
    });
    Ok(id)
}

fn read_value(
    design: &Design,
    kind: VariableKind,
    value: &NewValue,
) -> Result<VariableValue, String> {
    let document = design.editor.document();
    let value = match (kind, value) {
        (_, NewValue::Alias { alias }) => {
            let id = ids::read_variable(alias).filter(|id| document.variable(*id).is_some());
            VariableValue::Alias(id.ok_or("alias: this variable does not exist")?)
        }
        (VariableKind::Color, NewValue::Text(text)) => {
            let color = read_color(document, "values", text)?;
            VariableValue::Color(color.ok_or("values: a color cannot be none")?)
        }
        (VariableKind::Number, NewValue::Number(number)) => VariableValue::Number(*number),
        (VariableKind::Text, NewValue::Text(text)) => VariableValue::Text(text.clone()),
        (VariableKind::Boolean, NewValue::Boolean(boolean)) => VariableValue::Boolean(*boolean),
        _ => return Err("values: they do not fit the kind of the variable".to_owned()),
    };
    Ok(value)
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct BindVariable {
    /// The layer.
    id: String,
    property: BoundProperty,
    /// The ID of the variable. Without it, the layer keeps its current value and no longer
    /// follows any.
    variable: Option<String>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum BoundProperty {
    Width,
    Height,
    Gap,
    /// On all sides.
    Padding,
    PaddingTop,
    PaddingRight,
    PaddingBottom,
    PaddingLeft,
    Radius,
    StrokeWidth,
    /// The variable is in percent.
    Opacity,
    FontSize,
    Text,
    Visible,
}

impl BoundProperty {
    fn targets(self) -> Vec<BindTarget> {
        let target = match self {
            Self::Padding => return BindTarget::PADDING.to_vec(),
            Self::Radius => return BindTarget::RADII.to_vec(),
            Self::Width => BindTarget::Width,
            Self::Height => BindTarget::Height,
            Self::Gap => BindTarget::Gap,
            Self::PaddingTop => BindTarget::PaddingTop,
            Self::PaddingRight => BindTarget::PaddingRight,
            Self::PaddingBottom => BindTarget::PaddingBottom,
            Self::PaddingLeft => BindTarget::PaddingLeft,
            Self::StrokeWidth => BindTarget::StrokeWidth,
            Self::Opacity => BindTarget::Opacity,
            Self::FontSize => BindTarget::FontSize,
            Self::Text => BindTarget::Content,
            Self::Visible => BindTarget::Visible,
        };
        vec![target]
    }
}

pub(crate) fn bind_variable(design: &mut Design, new: &BindVariable) -> Result<Value, String> {
    let id = find(design, &new.id)?;
    let document = design.editor.document();
    let variable = match new.variable.as_deref() {
        None => None,
        Some(text) => {
            let found = ids::read_variable(text).and_then(|id| document.variable(id));
            let missing = || format!("variable: {} does not exist", start(text));
            Some(found.ok_or_else(missing)?)
        }
    };
    let node = document.node(id).ok_or("id: the layer is gone")?;
    let [width, height] = sizing_of(node).map(|sizing| sizing != Sizing::Fixed);
    let mut ops = vec![];
    let mut current = node.clone();
    for target in new.property.targets() {
        let value = target
            .value(node)
            .ok_or("property: this layer does not have it")?;
        let follows_content = match target {
            BindTarget::Width => width,
            BindTarget::Height => height,
            _ => false,
        };
        if variable.is_some() && follows_content {
            return Err("property: set width_mode or height_mode to fixed first".to_owned());
        }
        if variable.is_some_and(|variable| variable.kind != target.kind()) {
            return Err("variable: its kind does not fit the property".to_owned());
        }
        // The value that is visible now stays.
        if variable.is_none()
            && let Some(prop) = target.prop(&current, &value)
        {
            current = current.with(prop.clone());
            ops.push(Op::Set { node: id, prop });
        }
        let prop = Prop::Binding(target, variable.map(|variable| variable.id));
        ops.push(Op::Set { node: id, prop });
    }
    for op in &ops {
        if let Op::Set { prop, .. } = op {
            check_instance(design, id, "property", prop)?;
        }
    }
    let text = match variable {
        Some(_) => "Connected a variable",
        None => "Separated a variable",
    };
    commit(design, ops, text.to_owned(), &[id])?;
    Ok(outcome(design, &[id], false))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetMode {
    /// A frame, an instance or a page.
    id: String,
    /// The name of a collection. See list_variables.
    collection: String,
    /// The name of the mode, such as Dark. Without it, a frame follows what is around it,
    /// and a page uses the first mode.
    mode: Option<String>,
}

pub(crate) fn set_mode(design: &mut Design, new: &SetMode) -> Result<Value, String> {
    let collections = design.editor.document().collections();
    let collection = collections.iter().find(|all| all.name == new.collection);
    let collection = collection.ok_or_else(|| {
        let names: Vec<_> = collections.iter().map(|all| &all.name).collect();
        let wanted = start(&new.collection);
        format!("collection: there is no \"{wanted}\", but these: {names:?}")
    })?;
    let mode = match &new.mode {
        None => None,
        Some(name) => {
            let found = collection.modes.iter().find(|mode| mode.name == *name);
            let missing = || {
                let names: Vec<_> = collection.modes.iter().map(|mode| &mode.name).collect();
                format!(
                    "mode: there is no \"{}\", but these: {names:?}",
                    start(name)
                )
            };
            Some(found.ok_or_else(missing)?.id)
        }
    };
    let collection = collection.id;
    let text = "Chose a mode".to_owned();
    if new.id.starts_with('p') {
        let id = find_page(design, &new.id)?;
        let prop = PageProp::Mode(collection, mode);
        commit(design, vec![Op::SetPage { page: id, prop }], text, &[])?;
        return Ok(page(design, id));
    }
    let id = find(design, &new.id)?;
    if !design
        .editor
        .document()
        .node(id)
        .is_some_and(|node| node.is_frame())
    {
        return Err("id: only frames, instances and pages can have a mode".to_owned());
    }
    let prop = Prop::Mode(collection, mode);
    commit(design, vec![Op::Set { node: id, prop }], text, &[id])?;
    Ok(outcome(design, &[id], false))
}
