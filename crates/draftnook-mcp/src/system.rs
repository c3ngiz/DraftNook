//! Changes of the design system: components, variants and variables.

use std::collections::BTreeMap;

use draftnook_doc::{
    BindTarget, Collection, CollectionId, Component, Document, Mode, ModeId, Node, NodeId, Op,
    PageProp, Prop, PropertyKind, Sizing, Variable, VariableId, VariableKind, VariableValue,
    Variant, sizing_of,
};
use draftnook_editor::keep_groups_together;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::ids;
use crate::props::read_color;
use crate::queue::{Change, Design};
use crate::read::{find, find_page, outcome, page, start};
use crate::write::{check_count, check_instance, check_locks, commit};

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

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateComponents {
    pub components: Vec<CreateComponent>,
}

pub(crate) fn create_components(
    design: &mut Design,
    new: &[CreateComponent],
) -> Result<Value, String> {
    check_count(new.len())?;
    let mut layers = vec![];
    let mut ops = vec![];
    for (number, new) in new.iter().enumerate() {
        let op = component_op(design, new, &layers);
        let (id, op) = op.map_err(|error| numbered("Component", number, &error))?;
        layers.push(id);
        ops.push(op);
    }
    let text = match layers.len() {
        1 => "Created a component".to_owned(),
        count => format!("Created {count} components"),
    };
    commit(design, ops, text, &layers)?;
    Ok(outcome(design, &layers, 0))
}

fn numbered(what: &str, number: usize, error: &str) -> String {
    format!("Nothing was created. {what} {}: {error}", number + 1)
}

/// `earlier` are the ones before it in the same request.
fn component_op(
    design: &Design,
    new: &CreateComponent,
    earlier: &[NodeId],
) -> Result<(NodeId, Op), String> {
    let id = find(design, &new.id)?;
    let document = design.editor.document();
    let is_plain = document.node(id).is_some_and(|node| {
        node.is_frame() && node.component.is_none() && node.component_set.is_none()
    });
    if !is_plain || document.origin(id).is_some() || earlier.contains(&id) {
        return Err("id: only a frame can become a component, and only once".to_owned());
    }
    let component = Component {
        description: new.description.clone(),
        ..Component::default()
    };
    let prop = Prop::Component(Some(component));
    Ok((id, Op::Set { node: id, prop }))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateVariants {
    /// The name of the set, such as Toggle.
    name: String,
    /// At least two. The first one is the default.
    variants: Vec<NewVariant>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
struct NewVariant {
    /// A component. All of them must be next to each other in the same page or frame.
    id: String,
    /// What makes it different, such as `{"State": "On"}`. All variants need the same
    /// properties, but no two the same values.
    values: BTreeMap<String, String>,
}

pub(crate) fn create_variants(design: &mut Design, new: &CreateVariants) -> Result<Value, String> {
    if !is_name(&new.name) {
        return Err("name: needs 1 to 200 letters".to_owned());
    }
    if new.variants.len() < 2 {
        return Err("variants: a set needs at least two".to_owned());
    }
    check_count(new.variants.len())?;
    let document = design.editor.document();
    let mut variants: Vec<(NodeId, Variant)> = vec![];
    let mut place = None;
    for variant in &new.variants {
        let id = find(design, &variant.id)?;
        let error = |text: &str| Err(format!("variants: {} {text}", ids::layer(id)));
        let node = document.node(id).ok_or("id: the layer is gone")?;
        if node.component.is_none() || document.origin(id).is_some() {
            return error("is not a component. Use create_component first");
        }
        if document.set_of(id).is_some() {
            return error("is already a variant");
        }
        if *place.get_or_insert(node.parent) != node.parent {
            return error("is not in the same page or frame as the first one");
        }
        // They become a part of its name, where these characters separate them.
        let is_usable =
            |text: &String| is_name(text) && text.trim() == text && !text.contains(['=', ',']);
        let mut texts = variant
            .values
            .iter()
            .flat_map(|(name, value)| [name, value]);
        if variant.values.is_empty() || !texts.all(is_usable) {
            return error("needs values, without = or , or spaces around them");
        }
        let values: Variant = variant.values.clone().into_iter().collect();
        for (other, others) in &variants {
            if *other == id {
                return error("is listed twice");
            }
            if !others
                .iter()
                .map(|(name, _)| name)
                .eq(variant.values.keys())
            {
                return error("has other properties than the first one");
            }
            if *others == values {
                return error("has the same values as another one");
            }
        }
        variants.push((id, values));
    }
    check_locks(document, variants.iter().map(|(id, _)| *id))?;
    let set = design
        .editor
        .combine_for_agent(new.name.trim(), &variants)
        .ok_or("Nothing was changed. These components cannot become a set here.")?;
    let text = format!("Created the variants of {}", start(&new.name));
    let layers = vec![set];
    design.changes.push(Change { text, layers });
    Ok(outcome(design, &[set], 1))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateProperty {
    /// A layer inside of a component. Several layers can use the same property: call this for
    /// each of them, with the same name.
    layer: String,
    kind: NewPropertyKind,
    /// Such as "Label", "Show icon" or "Icon".
    name: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateProperties {
    pub properties: Vec<CreateProperty>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum NewPropertyKind {
    /// What a text layer says.
    Text,
    /// Whether the layer is shown.
    Visible,
    /// Which component an instance shows, for example another icon.
    Component,
}

/// All of them, or none, as one undo step.
pub(crate) fn create_properties(
    design: &mut Design,
    new: &[CreateProperty],
) -> Result<Value, String> {
    check_count(new.len())?;
    let mut links: Vec<Link> = vec![];
    for (number, new) in new.iter().enumerate() {
        let link = property_link(design, new, &links);
        links.push(link.map_err(|error| numbered("Property", number, &error))?);
    }
    check_locks(
        design.editor.document(),
        links.iter().map(|link| link.layer),
    )?;
    let wanted: Vec<_> = links
        .iter()
        .map(|link| (link.layer, link.kind, link.name))
        .collect();
    if !design.editor.link_for_agent(&wanted) {
        return Err("Nothing was changed. These layers cannot use a property.".to_owned());
    }
    let text = match &links[..] {
        [link] => format!("Created the property {}", start(link.name)),
        links => format!("Created {} properties", links.len()),
    };
    let layers = links.iter().map(|link| link.layer).collect();
    design.changes.push(Change { text, layers });
    let made = links
        .iter()
        .map(|link| json!({ "name": link.name, "component": ids::layer(link.component) }));
    Ok(made.collect())
}

struct Link<'a> {
    layer: NodeId,
    kind: PropertyKind,
    name: &'a str,
    component: NodeId,
}

/// `earlier` are the ones before it in the same request.
fn property_link<'a>(
    design: &Design,
    new: &'a CreateProperty,
    earlier: &[Link],
) -> Result<Link<'a>, String> {
    let name = new.name.trim();
    if !is_name(name) {
        return Err("name: needs 1 to 200 letters".to_owned());
    }
    let id = find(design, &new.layer)?;
    let document = design.editor.document();
    let around = |id: &NodeId| document.node(*id)?.parent.node();
    let mut parents = std::iter::successors(around(&id), around);
    let component = parents.find(|id| {
        let node = document.node(*id);
        node.is_some_and(|node| node.component.is_some())
    });
    // In an instance, the layers belong to another component.
    let origin = document.origin(id);
    let is_part = origin.is_some_and(|origin| origin.instance != id || !origin.path.is_empty());
    let component = component.filter(|_| !is_part);
    let component = component.ok_or("layer: must be inside of a component")?;
    if let Some(set) = document.set_of(component)
        && document
            .variant_options(set)
            .iter()
            .any(|(other, _)| other == name)
    {
        return Err("name: the variants already use it".to_owned());
    }
    let kind = match new.kind {
        NewPropertyKind::Text => PropertyKind::Text,
        NewPropertyKind::Visible => PropertyKind::Visible,
        NewPropertyKind::Component => PropertyKind::Component,
    };
    if document.shown_value(id, kind).is_none() {
        return Err("kind: text needs a text layer, and component needs an instance".to_owned());
    }
    let is_taken = |property: &draftnook_doc::Property| {
        property.name == name && property.default.kind() != kind
    };
    // Variants share their properties.
    let owner = |component| document.set_of(component).unwrap_or(component);
    let is_taken_earlier = |link: &Link| {
        link.name == name && link.kind != kind && owner(link.component) == owner(component)
    };
    if document.properties(component).iter().any(is_taken) || earlier.iter().any(is_taken_earlier) {
        return Err("name: a property of another kind has it".to_owned());
    }
    let is_same = |link: &Link| link.layer == id && link.kind == kind;
    if earlier.iter().any(is_same) {
        return Err("layer: is listed twice with this kind".to_owned());
    }
    Ok(Link {
        layer: id,
        kind,
        name,
        component,
    })
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetVariables {
    /// The name of the collection.
    collection: String,
    /// Modes that the collection needs, such as Light and Dark. Missing ones are created.
    /// Without any, a new collection has a single one with the name `Mode 1`.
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

#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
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
    /// On all corners.
    Radius,
    TopLeftRadius,
    TopRightRadius,
    BottomRightRadius,
    BottomLeftRadius,
    StrokeWidth,
    /// The variable is in percent.
    Opacity,
    FontSize,
    Text,
    Visible,
}

impl BoundProperty {
    /// Those for several sides come before the single sides.
    const ALL: [Self; 18] = [
        Self::Width,
        Self::Height,
        Self::Gap,
        Self::Padding,
        Self::PaddingTop,
        Self::PaddingRight,
        Self::PaddingBottom,
        Self::PaddingLeft,
        Self::Radius,
        Self::TopLeftRadius,
        Self::TopRightRadius,
        Self::BottomRightRadius,
        Self::BottomLeftRadius,
        Self::StrokeWidth,
        Self::Opacity,
        Self::FontSize,
        Self::Text,
        Self::Visible,
    ];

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
            Self::TopLeftRadius => BindTarget::TopLeftRadius,
            Self::TopRightRadius => BindTarget::TopRightRadius,
            Self::BottomRightRadius => BindTarget::BottomRightRadius,
            Self::BottomLeftRadius => BindTarget::BottomLeftRadius,
            Self::StrokeWidth => BindTarget::StrokeWidth,
            Self::Opacity => BindTarget::Opacity,
            Self::FontSize => BindTarget::FontSize,
            Self::Text => BindTarget::Content,
            Self::Visible => BindTarget::Visible,
        };
        vec![target]
    }
}

/// The variables that a layer follows, by the names that `bind_variable` understands.
pub(crate) fn bindings(document: &Document, node: &Node) -> Map<String, Value> {
    let mut rest = node.bindings.clone();
    rest.retain(|_, id| document.variable(*id).is_some());
    let mut answer = Map::new();
    for property in BoundProperty::ALL {
        let targets = property.targets();
        let Some(id) = rest.get(&targets[0]).copied() else {
            continue;
        };
        if targets.iter().all(|target| rest.get(target) == Some(&id)) {
            targets.iter().for_each(|target| _ = rest.remove(target));
            let name = json!(property).as_str().unwrap_or_default().to_owned();
            answer.insert(name, ids::variable(id).into());
        }
    }
    answer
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
    Ok(outcome(design, &[id], 0))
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

pub(crate) fn find_collection<'a>(
    document: &'a Document,
    name: &str,
) -> Result<&'a Collection, String> {
    let collections = document.collections();
    let found = collections.iter().find(|all| all.name == name);
    found.ok_or_else(|| {
        let names: Vec<_> = collections.iter().map(|all| &all.name).collect();
        let wanted = start(name);
        format!("collection: there is no \"{wanted}\", but these: {names:?}")
    })
}

/// Agents only know the names of both.
pub(crate) fn find_mode(
    document: &Document,
    collection: &str,
    mode: &str,
) -> Result<(CollectionId, ModeId), String> {
    let collection = find_collection(document, collection)?;
    let found = collection.modes.iter().find(|other| other.name == mode);
    let found = found.ok_or_else(|| {
        let names: Vec<_> = collection.modes.iter().map(|mode| &mode.name).collect();
        let wanted = start(mode);
        format!("mode: there is no \"{wanted}\", but these: {names:?}")
    })?;
    Ok((collection.id, found.id))
}

pub(crate) fn set_mode(design: &mut Design, new: &SetMode) -> Result<Value, String> {
    let document = design.editor.document();
    let (collection, mode) = match &new.mode {
        None => (find_collection(document, &new.collection)?.id, None),
        Some(mode) => {
            let (collection, mode) = find_mode(document, &new.collection, mode)?;
            (collection, Some(mode))
        }
    };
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
    Ok(outcome(design, &[id], 0))
}
