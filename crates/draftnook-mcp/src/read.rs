//! Answers about the design. Each one stays small, because an agent has to read it all.

use draftnook_doc::{
    BoardLayer, Document, Modes, NodeId, NodeKind, PageId, Parent, PropertyValue, Variable,
    VariableKind, VariableValue,
};
use serde_json::{Map, Value, json};

use crate::ids;
use crate::props::{Props, extras, short};
use crate::prototype;
use crate::queue::Design;
use crate::variables;

/// How many layers, components or variables one answer can have.
const PAGE: usize = 150;

pub(crate) fn pages(design: &Design) -> Value {
    let pages = design.editor.document().pages().iter();
    pages.map(|other| page(design, other.id)).collect()
}

pub(crate) fn page(design: &Design, id: PageId) -> Value {
    let document = design.editor.document();
    let Some(page) = document.page(id) else {
        return Value::Null;
    };
    let background = page.background;
    let mut answer = json!({
        "id": ids::page(id),
        "name": page.name,
        "layers": page.children.len(),
        "is_shown": id == design.editor.page(),
        "background": match background.variable {
            Some(variable) => ids::variable(variable),
            None => background.to_string(),
        },
    });
    if !page.flows.is_empty() {
        let flows = page.flows.iter();
        let flows =
            flows.map(|flow| json!({ "name": flow.name, "screen": ids::layer(flow.start) }));
        answer["flows"] = flows.collect();
    }
    if !page.modes.is_empty() {
        answer["modes"] = modes(document, &page.modes);
    }
    answer
}

/// The chosen mode of each collection, by name.
pub(crate) fn modes(document: &Document, modes: &Modes) -> Value {
    let named = document.collections().iter().filter_map(|collection| {
        let chosen = modes.get(&collection.id)?;
        let mode = collection.modes.iter().find(|mode| mode.id == *chosen)?;
        Some((collection.name.clone(), Value::from(mode.name.as_str())))
    });
    Value::Object(named.collect())
}

/// A layer that an agent has named.
pub(crate) fn find(design: &Design, id: &str) -> Result<NodeId, String> {
    let layer = ids::read_layer(id).filter(|id| !is_gone(design, *id));
    layer.ok_or_else(|| format!("There is no layer \"{}\". Use get_layers.", start(id)))
}

/// Instances keep a deleted component alive, but nobody can see it any more.
fn is_gone(design: &Design, id: NodeId) -> bool {
    let document = design.editor.document();
    let mut parents = document.with_parents(id);
    document.node(id).is_none() || parents.any(|id| design.editor.is_removed(id))
}

pub(crate) fn find_page(design: &Design, id: &str) -> Result<PageId, String> {
    let page = ids::read_page(id).filter(|id| design.editor.document().page(*id).is_some());
    page.ok_or_else(|| format!("There is no page \"{}\". Use list_pages.", start(id)))
}

/// A layer or a page that holds others. Without an ID, it is the page that is shown.
pub(crate) fn find_parent(design: &Design, id: Option<&str>) -> Result<Parent, String> {
    match id {
        None => Ok(Parent::Page(design.editor.page())),
        Some(id) if id.starts_with('p') => find_page(design, id).map(Parent::Page),
        Some(id) => find(design, id).map(Parent::Node),
    }
}

/// Errors repeat what the agent has sent, but not a whole book.
pub(crate) fn start(text: &str) -> String {
    text.chars().take(40).collect()
}

/// The layers in a page or in a layer, from back to front.
pub(crate) fn layers(
    design: &Design,
    id: Option<&str>,
    depth: u32,
    skip: usize,
    compact: bool,
) -> Result<Value, String> {
    let mut reader = Reader {
        compact,
        document: design.editor.document(),
        rest: PAGE,
    };
    let parent = find_parent(design, id)?;
    let mut answer = match parent {
        Parent::Node(id) => reader.layer(id, true),
        Parent::Page(page) => Map::from_iter([("id".to_owned(), ids::page(page).into())]),
    };
    reader.children(&mut answer, parent, depth, skip);
    Ok(Value::Object(answer))
}

pub(crate) fn selection(design: &Design) -> Value {
    let reader = Reader {
        compact: false,
        document: design.editor.document(),
        rest: 0,
    };
    let selected = design.editor.selection();
    let layers = selected
        .iter()
        .map(|id| Value::from(reader.layer(*id, false)));
    paged(layers.collect(), 0)
}

/// `None` if the font is installed.
/// shortcut: the app loads the fonts in its first seconds, and until then all but Inter seem
/// to be missing. Ask the loader if that ever confuses an agent.
pub(crate) fn font_warning(design: &Design, family: &str) -> Option<String> {
    let is_missing = !design.editor.fonts().has_family(family);
    is_missing.then(|| {
        format!(
            "The font \"{}\" is not installed. The text is shown in Inter.",
            start(family)
        )
    })
}

fn layer_warning(design: &Design, kind: &NodeKind) -> Option<String> {
    kind.texts()
        .iter()
        .find_map(|text| font_warning(design, &text.family))
}

/// Visit each new layer before its children, without measuring groups or building boxes.
pub(crate) fn outcome_ids(design: &Design, layers: &[NodeId], depth: u32) -> Value {
    let mut ids = Vec::new();
    let mut warnings = Map::new();
    let mut stack: Vec<_> = layers.iter().rev().map(|&id| (id, depth)).collect();
    while let Some((id, depth)) = stack.pop() {
        let Some(node) = design.editor.document().node(id) else {
            continue;
        };
        let key = ids::layer(id);
        if let Some(warning) = layer_warning(design, &node.kind) {
            warnings.insert(key.clone(), Value::String(warning));
        }
        ids.push(key);
        if depth > 0 {
            stack.extend(node.children.iter().rev().map(|&child| (child, depth - 1)));
        }
    }
    let mut answer = json!({ "ids": ids });
    if !warnings.is_empty() {
        answer["warnings"] = Value::Object(warnings);
    }
    answer
}

/// The result of a change: the IDs, and the sizes that follow from it. `depth` is how many
/// levels of layers inside are shown.
pub(crate) fn outcome(design: &Design, layers: &[NodeId], depth: u32) -> Value {
    fn describe(design: &Design, id: NodeId, depth: u32) -> Value {
        let document = design.editor.document();
        let Some(node) = document.measured(id) else {
            return Value::Null;
        };
        let (at, size) = (node.transform.position, node.size);
        let area = [at.x, at.y, size.width, size.height].map(short);
        let mut answer = json!({
            "id": ids::layer(id),
            "name": node.name,
            "box": area,
        });
        if let Some(warning) = layer_warning(design, &node.kind) {
            answer["warning"] = warning.into();
        }
        if depth > 0 && !node.children.is_empty() {
            let children = node.children.iter();
            let children = children.map(|child| describe(design, *child, depth - 1));
            answer["children"] = children.collect();
        } else if !node.children.is_empty() {
            answer["child_count"] = node.children.len().into();
        }
        answer
    }
    let layers = layers.iter().map(|id| match is_gone(design, *id) {
        true => json!({ "id": ids::layer(*id), "is_deleted": true }),
        false => describe(design, *id, depth),
    });
    layers.collect()
}

struct Reader<'a> {
    compact: bool,
    document: &'a Document,
    /// How many layers still fit into the answer.
    rest: usize,
}

impl Reader<'_> {
    fn layer(&self, id: NodeId, is_complete: bool) -> Map<String, Value> {
        let mut answer = Map::new();
        // Groups follow their content.
        let Some(node) = self.document.measured(id) else {
            return answer;
        };
        answer.insert("id".into(), ids::layer(id).into());
        answer.insert("kind".into(), kind_of(self.document, id).into());
        if let Some(instance) = self.document.instance(id) {
            let component = ids::layer(instance.component);
            answer.insert("component".into(), component.into());
            let properties = self.document.properties(instance.component).iter();
            let values: Map<_, _> = properties
                .map(|property| {
                    let value = instance.value(property).unwrap_or(&property.default);
                    (property.name.clone(), property_value(value, is_complete))
                })
                .collect();
            if !values.is_empty() {
                answer.insert("values".into(), values.into());
            }
        }
        let mut props = Props::of(&node, is_complete);
        if self.compact {
            let is_instance = self.document.instance(id).is_some();
            let (rest, size) = props.without_defaults(&node, is_instance);
            props = rest;
            if let Some(size) = size {
                answer.insert("size".into(), json!(size));
            }
        }
        let props = serde_json::to_value(props);
        answer.insert("props".into(), props.unwrap_or_default());
        let bindings = variables::bindings(self.document, &node);
        if !bindings.is_empty() {
            answer.insert("bindings".into(), bindings.into());
        }
        if !node.modes.is_empty() {
            answer.insert("modes".into(), modes(self.document, &node.modes));
        }
        let mut extras = extras(&node);
        match prototype::describe(self.document, &node.interactions) {
            Ok(all) if all.is_empty() => {}
            Ok(all) => {
                let all = serde_json::to_value(all).unwrap_or_default();
                answer.insert("interactions".into(), all);
            }
            Err(missing) => extras.push(format!("interactions with {}", missing.join(", "))),
        }
        if !extras.is_empty() {
            answer.insert("also".into(), extras.into());
        }
        answer
    }

    fn children(
        &mut self,
        answer: &mut Map<String, Value>,
        parent: Parent,
        depth: u32,
        skip: usize,
    ) {
        let all = self.document.children(parent).unwrap_or_default();
        if all.is_empty() {
            return;
        }
        if depth == 0 {
            answer.insert("child_count".into(), all.len().into());
            return;
        }
        let mut children = vec![];
        for id in all.iter().skip(skip) {
            if self.rest == 0 {
                break;
            }
            self.rest -= 1;
            let mut child = self.layer(*id, false);
            self.children(&mut child, Parent::Node(*id), depth - 1, 0);
            children.push(Value::Object(child));
        }
        let end = skip.saturating_add(children.len());
        if end < all.len() {
            let next = format!(
                "This is not all: {end} of {} children. Call get_layers with this ID and skip {end}.",
                all.len()
            );
            answer.insert("next".into(), next.into());
        }
        answer.insert("children".into(), children.into());
    }
}

/// The document that is shown contains the layers of instances. So an instance looks like a
/// frame there.
pub(crate) fn kind_of(document: &Document, id: NodeId) -> &'static str {
    match document.node(id) {
        _ if document.instance(id).is_some() => "instance",
        Some(node) if node.component_set.is_some() => "component_set",
        Some(node) if node.component.is_some() => "component",
        Some(node) => kind(&node.kind),
        None => "none",
    }
}

fn kind(kind: &NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame { .. } => "frame",
        NodeKind::Group => "group",
        NodeKind::Boolean { .. } => "boolean_group",
        NodeKind::Section => "section",
        NodeKind::Rectangle => "rectangle",
        NodeKind::Line { .. } => "line",
        NodeKind::Polygon { .. } => "polygon",
        NodeKind::Star { .. } => "star",
        NodeKind::Ellipse { .. } => "ellipse",
        NodeKind::Path(_) => "path",
        NodeKind::Text(_) => "text",
        NodeKind::Instance(_) => "instance",
        NodeKind::Board(BoardLayer::Sticky { .. }) => "sticky",
        NodeKind::Board(BoardLayer::Shape { .. }) => "diagram_shape",
        NodeKind::Board(BoardLayer::Connector(_)) => "connector",
        NodeKind::Board(BoardLayer::Table(_)) => "table",
        NodeKind::Board(BoardLayer::Code(_)) => "code",
    }
}

/// The part of a long list that fits into one answer.
pub(crate) fn paged(items: Vec<Value>, skip: usize) -> Value {
    let count = items.len();
    let items: Vec<_> = items.into_iter().skip(skip).take(PAGE).collect();
    let end = skip.saturating_add(items.len());
    let mut answer = json!({ "items": items });
    if end < count {
        answer["next"] = format!("This is not all: {end} of {count}. Skip {end}.").into();
    }
    answer
}

pub(crate) fn components(design: &Design, skip: usize) -> Value {
    let document = design.editor.document();
    let components = document.components().filter_map(|(page, id)| {
        let node = document
            .node(id)
            .filter(|_| !design.editor.is_removed(id))?;
        let owner = document.property_owner(id);
        let of_owner = document.node(owner).and_then(|node| node.as_component());
        let properties = document.properties(id).iter().map(|property| {
            let kind = match property.default {
                PropertyValue::Visible(_) => "visible",
                PropertyValue::Text(_) => "text",
                PropertyValue::Component(_) => "component",
            };
            let default = property_value(&property.default, false);
            json!({ "name": property.name, "kind": kind, "default": default })
        });
        let mut answer = json!({
            "id": ids::layer(id),
            "name": node.name,
            "page": ids::page(page),
            "properties": properties.collect::<Value>(),
        });
        if let Some(component) = of_owner.filter(|component| !component.description.is_empty()) {
            answer["description"] = component.description.as_str().into();
        }
        if let Some(set) = document.set_of(id).and_then(|set| document.node(set)) {
            answer["variant_of"] = set.name.as_str().into();
        }
        Some(answer)
    });
    paged(components.collect(), skip)
}

fn property_value(value: &PropertyValue, is_complete: bool) -> Value {
    match value {
        PropertyValue::Visible(visible) => (*visible).into(),
        PropertyValue::Text(text) if is_complete => text.as_str().into(),
        PropertyValue::Text(text) => start(text).into(),
        PropertyValue::Component(id) => ids::layer(*id).into(),
    }
}

pub(crate) fn variables(design: &Design, skip: usize) -> Value {
    let collections = design.editor.document().collections();
    let variables = collections.iter().flat_map(|collection| {
        let values = |variable: &Variable| -> Map<String, Value> {
            let modes = collection.modes.iter().filter_map(|mode| {
                let value = variable.values.get(&mode.id)?;
                Some((mode.name.clone(), value_text(value)))
            });
            modes.collect()
        };
        collection.variables.iter().map(move |variable| {
            json!({
                "id": ids::variable(variable.id),
                "collection": collection.name,
                "name": variable.name,
                "kind": variable_kind(variable.kind),
                "values": values(variable),
            })
        })
    });
    paged(variables.collect(), skip)
}

pub(crate) fn variable_kind(kind: VariableKind) -> &'static str {
    match kind {
        VariableKind::Color => "color",
        VariableKind::Number => "number",
        VariableKind::Text => "text",
        VariableKind::Boolean => "boolean",
    }
}

fn value_text(value: &VariableValue) -> Value {
    match value {
        VariableValue::Color(color) => color.to_string().into(),
        VariableValue::Number(number) => (*number).into(),
        VariableValue::Text(text) => text.as_str().into(),
        VariableValue::Boolean(boolean) => (*boolean).into(),
        VariableValue::Alias(id) => json!({ "alias": ids::variable(*id) }),
    }
}
