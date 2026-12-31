//! Instances of components, and which variant they show.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::Point;
use draftnook_doc::{Document, NodeId, Op, Prop, PropertyKind, Subtree};
use draftnook_editor::Editor;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::Value;

use crate::commit::{check_count, check_once, commit, find_holder, index_in, layers_text, refused};
use crate::ids;
use crate::props::{Props, short_schema};
use crate::queue::Design;
use crate::read::{find, outcome, outcome_ids, start};
use crate::write::{Update, prop_ops};

/// How many levels of an instance an answer shows. An agent knows the component already.
const DEPTH: u32 = 1;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct NewInstance {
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
    /// Changes of the instance itself, such as its name or width.
    #[serde(default)]
    #[schemars(schema_with = "short_schema")]
    props: Props,
    /// Another variant than `component`, such as `{"State": "Hover"}`, and values for its
    /// properties, such as `{"Label": "Save", "Show icon": true, "Icon": "34"}`.
    #[serde(default)]
    values: BTreeMap<String, NewValue>,
    /// Changes of layers inside, such as the text of a label. The IDs are those of the
    /// layers in the component, or in an instance that it contains, such as an icon. If there
    /// are several of these, name the instance as well: `12/34`.
    #[serde(default)]
    inside: Vec<Update>,
    /// How many levels of layers inside are in the answer. The default is 1. On /mcp/agent, the
    /// answer without it only has IDs.
    depth: Option<u32>,
}

/// A text, or the ID of a component if the property is an instance.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a text, true or false")]
#[schemars(crate = "schemars")]
pub(crate) enum NewValue {
    Visible(bool),
    Text(String),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateInstances {
    pub instances: Vec<NewInstance>,
}

/// With `ids_only`, there are boxes only if one of them has a `depth`.
pub(crate) fn create(
    design: &mut Design,
    instances: &[NewInstance],
    ids_only: bool,
) -> Result<Value, String> {
    check_count(instances.len())?;
    let mut inserts = vec![];
    let mut fillings = vec![];
    for (number, new) in instances.iter().enumerate() {
        let name = format!("Instance {}", number + 1);
        let (component, root, op) =
            insert(design, new, &inserts).map_err(|error| not_created(&name, &error))?;
        fillings.push(Filling {
            name,
            root,
            component,
            props: &new.props,
            values: &new.values,
            inside: &new.inside,
        });
        inserts.push(op);
    }
    fill(design, &mut inserts, &fillings)?;
    let layers: Vec<_> = fillings.iter().map(|new| new.root).collect();
    let text = match layers.len() {
        1 => "Added an instance".to_owned(),
        count => format!("Added {} from components", layers_text(count)),
    };
    commit(design, inserts, text, &layers)?;
    if ids_only && instances.iter().all(|new| new.depth.is_none()) {
        return Ok(outcome_ids(design, &layers, 0));
    }
    let answers = instances.iter().zip(&layers);
    let answers = answers.map(|(new, id)| {
        let depth = new.depth.unwrap_or(DEPTH);
        outcome(design, &[*id], depth)[0].take()
    });
    Ok(answers.collect())
}

/// What makes a new instance different from its component.
pub(crate) struct Filling<'a> {
    /// For errors.
    pub name: String,
    pub root: NodeId,
    pub component: NodeId,
    pub props: &'a Props,
    pub values: &'a BTreeMap<String, NewValue>,
    pub inside: &'a [Update],
}

/// Changes the instances in `inserts`, which are still like their components.
pub(crate) fn fill(design: &Design, inserts: &mut [Op], new: &[Filling]) -> Result<(), String> {
    // The layers inside only exist in a document that contains the instance. So the changes
    // happen in a draft, and the finished instances are one undo step.
    let mut draft = design.editor.draft();
    draft.try_commit(inserts.to_vec()).map_err(refused)?;
    for new in new {
        let filled = fill_in(design, &mut draft, new.root, new.component, new.values);
        filled.map_err(|error| not_created(&new.name, &error))?;
    }
    let trial = Design::new(&mut draft, design.name);
    let mut changes = vec![];
    for new in new {
        let ops = change_ops(&trial, new);
        changes.extend(ops.map_err(|error| not_created(&new.name, &error))?);
    }
    draft.try_commit(changes).map_err(refused)?;
    for op in inserts {
        let Op::Insert { subtree, .. } = op else {
            continue;
        };
        for new in new {
            if let Some(node) = subtree.nodes.get_mut(&new.root)
                && let Some(filled) = draft.source().node(new.root)
            {
                *node = filled.clone();
            }
        }
    }
    Ok(())
}

fn not_created(name: &str, error: &str) -> String {
    format!("Nothing was created. {name}: {error}")
}

/// The component or its variant with these values, and an instance of it without changes.
pub(crate) fn copy(
    design: &mut Design,
    component: &str,
    values: &BTreeMap<String, NewValue>,
) -> Result<(NodeId, Subtree), String> {
    let component = find(design, component)?;
    let document = design.editor.document();
    let node = document.node(component);
    if node.is_none_or(|node| node.component.is_none()) {
        return Err("component: this layer is none. Use list_components.".to_owned());
    }
    let component = variant(document, component, values)?;
    let copy = design.editor.copy_of(component);
    Ok((component, copy.ok_or("component: it cannot be shown")?))
}

/// The component, the new instance, and the operation that adds it without changes.
/// `earlier` are the ones before it in the same request.
fn insert(
    design: &mut Design,
    new: &NewInstance,
    earlier: &[Op],
) -> Result<(NodeId, NodeId, Op), String> {
    let (component, mut subtree) = copy(design, &new.component, &new.values)?;
    let holder = find_holder(design, new.parent.as_deref())?;
    let earlier = earlier
        .iter()
        .filter(|op| matches!(op, Op::Insert { parent, .. } if *parent == holder));
    let index = match new.index {
        None => index_in(design, holder, None)? + earlier.count(),
        index => index_in(design, holder, index)?,
    };
    if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
        node.transform.position = Point::new(new.x, new.y);
    }
    design.editor.keep_shown_size(&mut subtree, holder);
    let root = subtree.root;
    let op = Op::Insert {
        subtree,
        parent: holder,
        index,
    };
    Ok((component, root, op))
}

fn change_ops(design: &Design, new: &Filling) -> Result<Vec<Op>, String> {
    let mut ops = prop_ops(design, new.root, new.props)?;
    let mut changed = vec![];
    for Update { id, props } in new.inside {
        let shown = layer_inside(design, new, id)?;
        check_once(shown, id, &changed).map_err(|error| format!("inside: {error}"))?;
        changed.push(shown);
        let new = prop_ops(design, shown, props);
        ops.extend(new.map_err(|error| format!("inside: layer {}: {error}", start(id)))?);
    }
    Ok(ops)
}

/// The layer of an instance that shows a layer of its component. This one can also be in an
/// instance inside of the component. `id` can name the instances around it: `12/34`.
fn layer_inside(design: &Design, new: &Filling, id: &str) -> Result<NodeId, String> {
    let document = design.editor.document();
    let mut wanted = vec![];
    for part in id.split('/') {
        let layer = find(design, part).map_err(|error| format!("inside: {error}"))?;
        // It can be named by the ID that it has inside of the component.
        match document.origin(layer) {
            Some(origin) => {
                wanted.push(origin.instance);
                wanted.extend(&origin.path);
            }
            None => wanted.push(layer),
        }
    }
    let layers = document.with_descendants(new.root);
    let found: Vec<_> = layers
        .into_iter()
        .filter_map(|layer| Some((layer, &document.origin(layer)?.path)))
        .filter(|(_, path)| path.ends_with(&wanted))
        .collect();
    match &found[..] {
        [(layer, _)] => Ok(*layer),
        [] => {
            let name = document.component_name(new.component).unwrap_or_default();
            Err(format!(
                "inside: layer {} is not in the component \"{}\"",
                start(id),
                start(name)
            ))
        }
        [(_, first), ..] => {
            let path: Vec<_> = first.iter().map(|id| ids::layer(*id)).collect();
            Err(format!(
                "inside: layer {} is there {} times. Name the instance around it as well, \
                 such as {}.",
                start(id),
                found.len(),
                path.join("/")
            ))
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetVariant {
    /// An instance.
    id: String,
    /// The new values of variants and properties, such as `{"State": "Hover", "Label": "Save"}`.
    /// The others stay, if there is a variant like that.
    values: BTreeMap<String, NewValue>,
    /// How many levels of layers inside are in the answer. The default is 1.
    depth: Option<u32>,
}

pub(crate) fn set_variant(design: &mut Design, new: &SetVariant) -> Result<Value, String> {
    let id = find(design, &new.id)?;
    let document = design.editor.document();
    let instance = document
        .instance(id)
        .ok_or("id: this layer is no instance")?;
    let component = variant(document, instance.component, &new.values)?;
    let top = document.origin(id).map_or(id, |origin| origin.instance);
    // The layers of the new variant only exist in a document that shows it.
    let mut draft = design.editor.draft();
    let swap = design.editor.swap_ops(&[id], component);
    draft.try_commit(swap).map_err(refused)?;
    fill_in(design, &mut draft, id, component, &new.values)?;
    let changed = draft.source().node(top).ok_or("id: the layer is gone")?;
    let op = Op::Set {
        node: top,
        prop: Prop::Kind(changed.kind.clone()),
    };
    commit(design, vec![op], "Changed an instance".to_owned(), &[id])?;
    Ok(outcome(design, &[id], new.depth.unwrap_or(DEPTH)))
}

/// Chooses the variant. Values of properties are left out here.
fn variant(
    document: &Document,
    mut component: NodeId,
    values: &BTreeMap<String, NewValue>,
) -> Result<NodeId, String> {
    let properties = document.properties(component);
    let values = values
        .iter()
        .filter(|(name, _)| properties.iter().all(|property| property.name != **name));
    for (name, value) in values {
        let value = match value {
            NewValue::Text(text) => text.clone(),
            NewValue::Visible(visible) => visible.to_string(),
        };
        let next = document.variant_with(component, name, &value);
        component = next.ok_or_else(|| {
            let set = document.set_of(component);
            let options = set.map_or(vec![], |set| document.variant_options(set));
            let options: BTreeMap<_, _> = options.into_iter().collect();
            let names: Vec<_> = properties.iter().map(|property| &property.name).collect();
            let wanted = format!("{}={}", start(name), start(&value));
            format!(
                "values: there is no variant with {wanted}, but these: {options:?}. \
                 The properties are {names:?}."
            )
        })?;
    }
    Ok(component)
}

/// Fills in the properties of an instance in a draft. Changing a layer that belongs to a
/// property is enough, because the document stores this as the value of the property.
fn fill_in(
    design: &Design,
    draft: &mut Editor,
    root: NodeId,
    component: NodeId,
    values: &BTreeMap<String, NewValue>,
) -> Result<(), String> {
    let properties = draft.document().properties(component).to_vec();
    for (name, value) in values {
        let Some(property) = properties.iter().find(|property| property.name == *name) else {
            continue;
        };
        let document = draft.document();
        // In the resolved document, an instance looks like a frame and has no links.
        let layers = draft.source().layers_with(component, property.id);
        let Some(layer) = layers.first() else {
            let name = start(name);
            return Err(format!("values: this variant has no layer for \"{name}\""));
        };
        let shown = document.id_inside(root, &[*layer]);
        let set = |prop| vec![Op::Set { node: shown, prop }];
        let ops = match (property.default.kind(), value) {
            (PropertyKind::Visible, NewValue::Visible(visible)) => set(Prop::Visible(*visible)),
            (PropertyKind::Text, NewValue::Text(text)) => {
                let prop = Prop::Text(text.clone());
                prop.check().map_err(|error| format!("values: {error}"))?;
                set(prop)
            }
            (PropertyKind::Component, NewValue::Text(id)) => {
                let new = find(design, id)?;
                let node = document.node(new);
                if node.is_none_or(|node| node.component.is_none()) {
                    return Err(format!("values: {} is no component", start(id)));
                }
                draft.swap_ops(&[shown], new)
            }
            (PropertyKind::Visible, _) => {
                return Err(format!("values: \"{}\" must be true or false", start(name)));
            }
            _ => return Err(format!("values: \"{}\" must be a text", start(name))),
        };
        draft.try_commit(ops).map_err(refused)?;
    }
    Ok(())
}
