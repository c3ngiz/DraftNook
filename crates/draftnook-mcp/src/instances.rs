//! Instances of components, and which variant they show.

use std::collections::BTreeMap;

use draftnook_doc::kurbo::Point;
use draftnook_doc::{Document, NodeId, Op, Prop, PropertyKind, Subtree};
use draftnook_editor::Editor;
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::Value;

use crate::props::{Props, short_schema};
use crate::queue::Design;
use crate::read::{find, outcome, start};
use crate::write::{
    Update, check_count, check_once, commit, find_holder, index_in, layers_text, prop_ops, refused,
};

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
    /// layers in the component.
    #[serde(default)]
    inside: Vec<Update>,
    /// How many levels of layers inside are in the answer. The default is 1.
    depth: Option<u32>,
}

/// A text, or the ID of a component if the property is an instance.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected a text, true or false")]
#[schemars(crate = "schemars")]
enum NewValue {
    Visible(bool),
    Text(String),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct CreateInstances {
    pub instances: Vec<NewInstance>,
}

pub(crate) fn create(design: &mut Design, instances: &[NewInstance]) -> Result<Value, String> {
    check_count(instances.len())?;
    let mut inserts = vec![];
    let mut created = vec![];
    for (number, new) in instances.iter().enumerate() {
        let (component, op) =
            insert(design, new, &inserts).map_err(|error| named(number, error))?;
        if let Op::Insert { subtree, .. } = &op {
            created.push((subtree.root, component));
        }
        inserts.push(op);
    }
    // The layers inside only exist in a document that contains the instance. So the changes
    // happen in a draft, and the finished instances are one undo step.
    let mut draft = design.editor.draft();
    draft.try_commit(inserts.clone()).map_err(refused)?;
    for (number, (new, (root, component))) in instances.iter().zip(&created).enumerate() {
        let filled = fill_in(design, &mut draft, *root, *component, &new.values);
        filled.map_err(|error| named(number, error))?;
    }
    let trial = Design::new(&mut draft, design.name);
    let mut changes = vec![];
    for (number, (new, (root, component))) in instances.iter().zip(&created).enumerate() {
        let ops = change_ops(&trial, new, *root, *component);
        changes.extend(ops.map_err(|error| named(number, error))?);
    }
    draft.try_commit(changes).map_err(refused)?;
    for op in &mut inserts {
        if let Op::Insert { subtree, .. } = op
            && let Some(node) = draft.source().node(subtree.root)
        {
            *subtree = Subtree::single(subtree.root, node.clone());
        }
    }
    let layers: Vec<_> = created.iter().map(|(root, _)| *root).collect();
    let text = match layers.len() {
        1 => "Added an instance".to_owned(),
        count => format!("Added {} from components", layers_text(count)),
    };
    commit(design, inserts, text, &layers)?;
    let answers = instances.iter().zip(&layers);
    let answers = answers.map(|(new, id)| {
        let depth = new.depth.unwrap_or(DEPTH);
        outcome(design, &[*id], depth)[0].take()
    });
    Ok(answers.collect())
}

fn named(number: usize, error: String) -> String {
    format!("Nothing was created. Instance {}: {error}", number + 1)
}

/// The component, and the operation that adds an instance without changes. `earlier` are
/// the ones before it in the same request.
fn insert(design: &mut Design, new: &NewInstance, earlier: &[Op]) -> Result<(NodeId, Op), String> {
    let component = find(design, &new.component)?;
    let document = design.editor.document();
    let node = document.node(component);
    if node.is_none_or(|node| node.component.is_none()) {
        return Err("component: this layer is none. Use list_components.".to_owned());
    }
    let component = variant(document, component, &new.values)?;
    let holder = find_holder(design, new.parent.as_deref())?;
    let earlier = earlier
        .iter()
        .filter(|op| matches!(op, Op::Insert { parent, .. } if *parent == holder));
    let index = match new.index {
        None => index_in(design, holder, None)? + earlier.count(),
        index => index_in(design, holder, index)?,
    };
    let copy = design.editor.copy_of(component);
    let mut subtree = copy.ok_or("component: it cannot be shown")?;
    if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
        node.transform.position = Point::new(new.x, new.y);
    }
    design.editor.keep_shown_size(&mut subtree, holder);
    let op = Op::Insert {
        subtree,
        parent: holder,
        index,
    };
    Ok((component, op))
}

fn change_ops(
    design: &Design,
    new: &NewInstance,
    root: NodeId,
    component: NodeId,
) -> Result<Vec<Op>, String> {
    let mut ops = prop_ops(design, root, &new.props)?;
    let document = design.editor.document();
    let mut changed = vec![];
    for Update { id, props } in &new.inside {
        let layer = find(design, id)?;
        let is_inside = layer != component && document.with_descendants(component).contains(&layer);
        if !is_inside {
            let name = document.component_name(component).unwrap_or_default();
            return Err(format!(
                "inside: layer {} is not in the component \"{}\"",
                start(id),
                start(name)
            ));
        }
        // The component can contain an instance, and the layer can be a part of that.
        let path = match document.origin(layer) {
            Some(origin) => [&[origin.instance], &origin.path[..]].concat(),
            None => vec![layer],
        };
        let shown = document.id_inside(root, &path);
        check_once(shown, id, &changed).map_err(|error| format!("inside: {error}"))?;
        changed.push(shown);
        let new = prop_ops(design, shown, props);
        ops.extend(new.map_err(|error| format!("inside: layer {}: {error}", start(id)))?);
    }
    Ok(ops)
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
