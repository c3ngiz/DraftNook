//! Changes of components: their variants and properties.

use std::collections::BTreeMap;

use draftnook_doc::{Component, NodeId, Op, Prop, PropertyKind, Variant};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::commit::{check_count, check_locks, check_name, commit, is_name};
use crate::ids;
use crate::queue::Design;
use crate::read::{find, outcome, outcome_ids, start};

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
    ids_only: bool,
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
    if ids_only {
        return Ok(outcome_ids(design, &layers, 0));
    }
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
    check_name(&new.name)?;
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
    design.record(text, vec![set]);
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
    design.record(text, layers);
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
    check_name(name)?;
    let id = find(design, &new.layer)?;
    let document = design.editor.document();
    let mut parents = document.with_parents(id).skip(1);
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
