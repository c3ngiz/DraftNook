//! Changes of the design. Each request is one undo step, or nothing at all.

use std::collections::BTreeMap;
use std::iter;

use draftnook_doc::kurbo::{Point, Rect, Vec2};
use draftnook_doc::{
    Color, Constraint, Document, DocumentKind, LineEnd, Node, NodeId, NodeKind, Op, OpError,
    Parent, Prop, Subtree, TextContent,
};
use draftnook_editor::{NEW_FILL, SECTION_FILL, name_of_text};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::ids;
use crate::instances::{self, Filling, NewValue};
use crate::props::{LayoutMode, Props, SizeMode, keep_angle, short_schema};
use crate::queue::{Change, Design};
use crate::read::{self, find, find_page, find_parent, outcome, start};

/// More in one request would block the app for a noticeable time.
const MAX_LAYERS: usize = 1000;
const DEFAULT_SIZE: f64 = 100.0;
const TEXT_COLOR: Color = Color::hex(0x1F1D1A);

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct NewLayer {
    kind: NewKind,
    /// Without `fill`, frames are transparent. A frame with a layout hugs its content
    /// where it has no size. Other shapes are 100 x 100.
    #[serde(default)]
    props: Props,
    /// Only for frames, groups and sections. From back to front, or in the order of the layout.
    #[serde(default)]
    children: Vec<NewLayer>,
    /// Only for instances, like `values` and `inside`: the ID of the component. All three
    /// work as in create_instance.
    component: Option<String>,
    #[serde(default)]
    values: BTreeMap<String, NewValue>,
    #[serde(default)]
    inside: Vec<Update>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum NewKind {
    Frame,
    Rectangle,
    Ellipse,
    /// Runs along its width. `rotation` gives it another direction.
    Line,
    Text,
    /// Triangles, hexagons and so on. Its first point is at the top.
    Polygon,
    Star,
    /// Shows a component, and has no `children`.
    Instance,
    /// Holds its children together. It has no look and no size of its own.
    Group,
    /// A named area of the canvas for several screens. Only directly on a page or in
    /// another section.
    Section,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct Update {
    pub id: String,
    #[schemars(schema_with = "short_schema")]
    pub props: Props,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct DuplicateLayers {
    /// Layers, or one page such as `p1`.
    ids: Vec<String>,
    /// The page or the layer that gets the copies. Without it, each copy goes right in front
    /// of its original.
    parent: Option<String>,
    /// How far the copies are to the right of their originals.
    #[serde(default)]
    x: f64,
    /// How far the copies are below their originals.
    #[serde(default)]
    y: f64,
}

pub(crate) fn create(
    design: &mut Design,
    parent: Option<&str>,
    index: Option<usize>,
    layers: &[NewLayer],
    depth: Option<u32>,
) -> Result<Value, String> {
    check_count(count(layers))?;
    let parent = find_holder(design, parent)?;
    let mut ops = vec![];
    let mut created = vec![];
    let mut fillings = vec![];
    let end = index_in(design, parent, index)?;
    for (number, layer) in layers.iter().enumerate() {
        let mut nodes = BTreeMap::new();
        let root = build(design, layer, parent, false, &mut nodes, &mut fillings)
            .map_err(|(name, error)| format!("Nothing was created. \"{name}\": {error}"))?;
        created.push(root);
        ops.push(Op::Insert {
            subtree: Subtree { root, nodes },
            parent,
            index: end + number,
        });
    }
    if !fillings.is_empty() {
        instances::fill(design, &mut ops, &fillings)?;
    }
    settle_sizes(design, &mut ops)?;
    let text = format!("Created {}", layers_text(count(layers)));
    commit(design, ops, text, &created)?;
    Ok(outcome(design, &created, depth.unwrap_or(u32::MAX)))
}

/// The place of a pinned layer and the angle of a gradient belong to the saved size. A layer
/// that hugs or fills only gets its real size in the document. So this size is found out in
/// a draft without pins, and saved.
fn settle_sizes(design: &Design, ops: &mut [Op]) -> Result<(), String> {
    let needs_size = |op: &Op| match op {
        Op::Insert { subtree, .. } => subtree.nodes.values().any(|node| {
            let has_gradient = node.fills.iter().any(|fill| fill.gradient().is_some());
            has_gradient || node.constraints != <[Constraint; 2]>::default()
        }),
        _ => false,
    };
    if !ops.iter().any(needs_size) {
        return Ok(());
    }
    let mut unpinned = ops.to_vec();
    for op in &mut unpinned {
        if let Op::Insert { subtree, .. } = op {
            for node in subtree.nodes.values_mut() {
                node.constraints = Default::default();
            }
        }
    }
    let mut draft = design.editor.draft();
    draft.try_commit(unpinned).map_err(refused)?;
    for op in ops {
        if let Op::Insert { subtree, .. } = op {
            for (id, node) in &mut subtree.nodes {
                let Some(shown) = draft.document().node(*id) else {
                    continue;
                };
                for fill in &mut node.fills {
                    keep_angle(fill, node.size, shown.size);
                }
                if node.is_frame() {
                    node.size = shown.size;
                }
            }
        }
    }
    Ok(())
}

fn count(layers: &[NewLayer]) -> usize {
    layers.iter().map(|layer| 1 + count(&layer.children)).sum()
}

pub(crate) fn check_count(count: usize) -> Result<(), String> {
    match count {
        0 => Err("The list of layers is empty.".to_owned()),
        1..=MAX_LAYERS => Ok(()),
        _ => Err(format!(
            "{count} layers are too many. The limit is {MAX_LAYERS}."
        )),
    }
}

/// Adds the layer and its children to `nodes`. An error comes with the name of the layer.
/// `is_arranged` is whether it goes into a new layer with a layout.
fn build<'a>(
    design: &mut Design,
    new: &'a NewLayer,
    parent: Parent,
    is_arranged: bool,
    nodes: &mut BTreeMap<NodeId, Node>,
    fillings: &mut Vec<Filling<'a>>,
) -> Result<NodeId, (String, String)> {
    let Some(mut node) = plain(new.kind, parent) else {
        let name = start(new.props.name.as_deref().unwrap_or("Instance"));
        let instance = build_instance(design, new, parent, is_arranged, &name);
        let (subtree, filling) = instance.map_err(|error| (name, error))?;
        nodes.extend(subtree.nodes);
        fillings.push(filling);
        return Ok(subtree.root);
    };
    let name = new.props.name.as_deref().unwrap_or(&node.name);
    let name = start(name);
    let props = with_defaults(new);
    let changes = props.changes(design.editor.document(), &node, &node);
    for (_, prop) in changes.map_err(|error| (name.clone(), error))? {
        node = node.with(prop);
    }
    if new.component.is_some() || !new.values.is_empty() || !new.inside.is_empty() {
        let reason = "component, values and inside: only for the kind instance".to_owned();
        return Err((name, reason));
    }
    if !new.children.is_empty() && !can_hold(&node) {
        let reason = "children: only frames, groups and sections can have some".to_owned();
        return Err((name, reason));
    }
    // The app removes empty groups.
    if new.children.is_empty() && node.kind == NodeKind::Group {
        return Err((name, "children: a group needs at least one".to_owned()));
    }
    let id = design.editor.reserve_id();
    let (inside, has_layout) = (Parent::Node(id), node.layout.is_some());
    for child in &new.children {
        let child = build(design, child, inside, has_layout, nodes, fillings)?;
        node.children.push(child);
    }
    nodes.insert(id, node);
    Ok(id)
}

/// The instance without its changes, and what `instances::fill` needs to add them.
fn build_instance<'a>(
    design: &mut Design,
    new: &'a NewLayer,
    parent: Parent,
    is_arranged: bool,
    name: &str,
) -> Result<(Subtree, Filling<'a>), String> {
    if !new.children.is_empty() {
        return Err("children: an instance shows those of its component. Use inside.".to_owned());
    }
    let component = new.component.as_deref();
    let component = component.ok_or("component: an instance needs the ID of one")?;
    let (component, mut subtree) = instances::copy(design, component, &new.values)?;
    if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
        node.parent = parent;
        node.transform.position = Point::ZERO;
    }
    if !is_arranged {
        design.editor.keep_shown_size(&mut subtree, parent);
    }
    let filling = Filling {
        name: format!("\"{name}\""),
        root: subtree.root,
        component,
        props: &new.props,
        values: &new.values,
        inside: &new.inside,
    };
    Ok((subtree, filling))
}

/// `None` for an instance, which looks like its component.
fn plain(kind: NewKind, parent: Parent) -> Option<Node> {
    let rect = Rect::new(0.0, 0.0, DEFAULT_SIZE, DEFAULT_SIZE);
    let line = Rect::new(0.0, 0.0, DEFAULT_SIZE, 0.0);
    let node = match kind {
        NewKind::Instance => return None,
        NewKind::Frame => Node {
            fills: vec![],
            ..Node::frame(parent, "Frame", rect)
        },
        NewKind::Rectangle => Node::rectangle(parent, "Rectangle", rect, NEW_FILL),
        NewKind::Ellipse => Node::shape(parent, "Ellipse", rect, NEW_FILL, NodeKind::FULL_ELLIPSE),
        NewKind::Line => Node {
            strokes: vec![draftnook_editor::NEW_STROKE],
            ..Node::new(
                parent,
                "Line",
                line,
                NodeKind::Line {
                    start: LineEnd::Plain,
                    end: LineEnd::Plain,
                },
            )
        },
        NewKind::Text => plain_text(parent),
        NewKind::Polygon => {
            let kind = NodeKind::Polygon { points: 3 };
            Node::shape(parent, "Polygon", rect, NEW_FILL, kind)
        }
        // The same star that the app draws.
        NewKind::Star => {
            let kind = NodeKind::Star {
                points: 5,
                inner_ratio: 0.4,
            };
            Node::shape(parent, "Star", rect, NEW_FILL, kind)
        }
        NewKind::Group => Node::new(parent, "Group", Rect::ZERO, NodeKind::Group),
        NewKind::Section => Node::shape(parent, "Section", rect, SECTION_FILL, NodeKind::Section),
    };
    Some(node)
}

pub(crate) fn plain_text(parent: Parent) -> Node {
    let kind = NodeKind::Text(TextContent::new("Text"));
    Node::shape(parent, "Text", Rect::ZERO, TEXT_COLOR, kind)
}

/// Nobody says that a button is as large as its label, but everybody expects it.
fn with_defaults(new: &NewLayer) -> Props {
    let mut props = new.props.clone();
    if props
        .layout
        .is_some_and(|layout| layout != LayoutMode::None)
    {
        if props.width.is_none() {
            props.width_mode = props.width_mode.or(Some(SizeMode::Hug));
        }
        if props.height.is_none() {
            props.height_mode = props.height_mode.or(Some(SizeMode::Hug));
        }
    }
    // The list of layers is easier to read with what a text says.
    if props.name.is_none() {
        props.name = props.text.as_deref().and_then(name_of_text);
    }
    props
}

/// With `skips_failed`, one wrong update does not stop the others.
pub(crate) fn update(
    design: &mut Design,
    updates: &[Update],
    skips_failed: bool,
) -> Result<Value, String> {
    check_count(updates.len())?;
    let mut ops = vec![];
    let mut changed = vec![];
    let mut failed = vec![];
    for update in updates {
        match update_ops(design, update, &changed) {
            Ok((id, new)) => {
                ops.extend(new);
                changed.push(id);
            }
            Err(error) if skips_failed => failed.push((&update.id, error)),
            Err(error) => return Err(format!("Nothing was changed. {error}")),
        }
    }
    if let ([], [(_, error), ..]) = (&changed[..], &failed[..]) {
        let count = failed.len();
        return Err(format!(
            "Nothing was changed. All {count} failed. The first: {error}"
        ));
    }
    let text = format!("Changed {}", layers_text(changed.len()));
    commit(design, ops, text, &changed)?;
    let changed = outcome(design, &changed, 0);
    if !skips_failed {
        return Ok(changed);
    }
    let failed = failed.iter();
    let failed = failed.map(|(id, error)| json!({ "id": start(id), "error": error }));
    Ok(json!({ "changed": changed, "failed": failed.collect::<Value>() }))
}

/// `earlier` are the layers that the same request already changes.
fn update_ops(
    design: &Design,
    update: &Update,
    earlier: &[NodeId],
) -> Result<(NodeId, Vec<Op>), String> {
    let id = find(design, &update.id)?;
    check_once(id, &update.id, earlier)?;
    let ops = prop_ops(design, id, &update.props).map_err(|error| {
        let node = design.editor.document().node(id);
        let name = node.map_or(String::new(), |node| start(&node.name));
        format!("Layer {} \"{name}\": {error}", start(&update.id))
    })?;
    Ok((id, ops))
}

/// Properties such as `x` and `y` are stored together. So a second update, which starts from
/// the same document, would take back a part of the first one.
pub(crate) fn check_once(id: NodeId, name: &str, earlier: &[NodeId]) -> Result<(), String> {
    match earlier.contains(&id) {
        true => Err(format!(
            "Layer {} is listed twice. Put all its properties into one update.",
            start(name)
        )),
        false => Ok(()),
    }
}

/// What gives a layer these properties.
pub(crate) fn prop_ops(design: &Design, id: NodeId, props: &Props) -> Result<Vec<Op>, String> {
    let document = design.editor.document();
    let node = document.node(id).ok_or("The layer is gone.")?;
    let shown = document.measured(id).ok_or("The layer is gone.")?;
    let changes = props.changes(document, node, &shown)?.into_iter();
    let ops = changes.map(|(field, prop)| {
        check_instance(design, id, field, &prop)?;
        Ok(Op::Set { node: id, prop })
    });
    ops.collect()
}

pub(crate) fn move_layers(
    design: &mut Design,
    ids: &[String],
    parent: &str,
    index: Option<usize>,
) -> Result<Value, String> {
    let layers = find_all(design, ids)?;
    let parent = find_holder(design, Some(parent))?;
    let index = index_in(design, parent, index)?;
    let document = design.editor.document();
    if layers.iter().any(|id| document.is_inside_instance(*id)) {
        return Err(STRUCTURE.to_owned());
    }
    let is_around = |id: &NodeId| match parent {
        Parent::Node(parent) => document.with_descendants(*id).contains(&parent),
        Parent::Page(_) => false,
    };
    if layers.iter().any(is_around) {
        return Err(refused(OpError::MoveIntoItself));
    }
    let ops = design.editor.move_ops(&layers, parent, index, Vec2::ZERO);
    let text = format!("Moved {}", layers_text(layers.len()));
    commit(design, ops, text, &layers)?;
    Ok(outcome(design, &layers, 0))
}

/// Copies layers, or one page.
pub(crate) fn duplicate(design: &mut Design, new: &DuplicateLayers) -> Result<Value, String> {
    if let [id] = &new.ids[..]
        && id.starts_with('p')
    {
        return duplicate_page(design, id, new);
    }
    let layers = find_all(design, &new.ids)?;
    let document = design.editor.document();
    let target = match new.parent.as_deref() {
        None if layers.iter().any(|id| document.is_inside_instance(*id)) => {
            return Err(STRUCTURE.to_owned());
        }
        None => None,
        parent => {
            let parent = find_holder(design, parent)?;
            Some((parent, index_in(design, parent, None)?))
        }
    };
    let distance = Vec2::new(new.x, new.y);
    if !distance.is_finite() {
        return Err("x and y: must be numbers".to_owned());
    }
    let (ops, ids) = design.editor.duplicate_ops(&layers, target, distance);
    check_inserted(&ops)?;
    let copies: Vec<_> = ids.iter().map(|(_, copy)| *copy).collect();
    let text = format!("Duplicated {}", layers_text(copies.len()));
    commit(design, ops, text, &copies)?;
    let mut answer = outcome(design, &copies, 0);
    let document = design.editor.document();
    for (copy, (from, id)) in answer.as_array_mut().into_iter().flatten().zip(ids) {
        copy["from"] = ids::layer(from).into();
        copy["inside"] = copied_inside(document, Parent::Node(from), Parent::Node(id));
    }
    Ok(answer)
}

fn duplicate_page(design: &mut Design, page: &str, new: &DuplicateLayers) -> Result<Value, String> {
    if new.parent.is_some() || new.x != 0.0 || new.y != 0.0 {
        return Err("parent, x and y: only for layers, not for a page".to_owned());
    }
    check_has_pages(design)?;
    let from = find_page(design, page)?;
    let copy = design.editor.duplicate_page_ops(from);
    let (id, ops) = copy.ok_or("ids: the page is gone")?;
    check_inserted(&ops)?;
    commit(design, ops, "Duplicated a page".to_owned(), &[])?;
    let mut answer = read::page(design, id);
    answer["from"] = page.into();
    let document = design.editor.document();
    answer["inside"] = copied_inside(document, Parent::Page(from), Parent::Page(id));
    Ok(json!([answer]))
}

fn check_inserted(ops: &[Op]) -> Result<(), String> {
    let inserted = ops.iter().map(|op| match op {
        Op::Insert { subtree, .. } => subtree.nodes.len(),
        _ => 0,
    });
    match inserted.sum() {
        // An empty page is fine.
        0 => Ok(()),
        count => check_count(count),
    }
}

/// The old and the new ID of each layer inside, so that an agent can go on with a copy
/// without reading it. What instances show is left out, because it belongs to them.
fn copied_inside(document: &Document, from: Parent, copy: Parent) -> Value {
    let mut ids = Map::new();
    let mut waiting = vec![(from, copy)];
    while let Some((from, copy)) = waiting.pop() {
        if copy.node().is_some_and(|id| document.origin(id).is_some()) {
            continue;
        }
        let [from, copy] = [from, copy].map(|parent| document.children(parent).unwrap_or_default());
        for (from, copy) in from.iter().zip(copy) {
            ids.insert(ids::layer(*from), ids::layer(*copy).into());
            waiting.push((Parent::Node(*from), Parent::Node(*copy)));
        }
    }
    Value::Object(ids)
}

/// The slides of a deck are frames on its only page.
pub(crate) fn check_has_pages(design: &Design) -> Result<(), String> {
    match design.editor.document().kind() {
        DocumentKind::Deck => Err("A deck has only one page. Its slides are frames.".to_owned()),
        DocumentKind::Design | DocumentKind::Board => Ok(()),
    }
}

pub(crate) fn delete(design: &mut Design, ids: &[String]) -> Result<Value, String> {
    let layers = find_all(design, ids)?;
    let document = design.editor.document();
    if layers.iter().any(|id| document.is_inside_instance(*id)) {
        return Err(STRUCTURE.to_owned());
    }
    // A layer goes together with the one around it.
    let is_inside = |inner: &NodeId, outer: &NodeId| {
        inner != outer && document.with_descendants(*outer).contains(inner)
    };
    let is_top = |id: &&NodeId| !layers.iter().any(|outer| is_inside(id, outer));
    let ops = layers.iter().filter(is_top);
    let ops = ops.map(|id| Op::Remove { node: *id }).collect();
    let text = format!("Deleted {}", layers_text(layers.len()));
    commit(design, ops, text, &layers)?;
    Ok(outcome(design, &layers, 0))
}

/// An instance would silently drop what its component decides about.
pub(crate) fn check_instance(
    design: &Design,
    id: NodeId,
    field: &str,
    prop: &Prop,
) -> Result<(), String> {
    let document = design.editor.document();
    let is_same = |node: &Node| node.with(prop.clone()) == *node;
    if document.node(id).is_none_or(is_same) {
        return Ok(());
    }
    match design.editor.decided_by(id, prop) {
        None => Ok(()),
        Some(component) => Err(format!(
            "{field}: comes from the component \"{}\" ({}). Change it there.",
            start(document.component_name(component).unwrap_or_default()),
            ids::layer(component)
        )),
    }
}

const STRUCTURE: &str = "Nothing was changed. The structure of an instance comes from its \
    component. Change the component, or hide the layer with visible: false.";

/// Each layer once, in the order of the request.
fn find_all(design: &Design, ids: &[String]) -> Result<Vec<NodeId>, String> {
    check_count(ids.len())?;
    let mut layers = vec![];
    for id in ids {
        let id = find(design, id)?;
        if !layers.contains(&id) {
            layers.push(id);
        }
    }
    Ok(layers)
}

fn can_hold(node: &Node) -> bool {
    node.is_frame() || node.kind.is_group() || node.kind == NodeKind::Section
}

/// A page or a layer that can get new children.
pub(crate) fn find_holder(design: &Design, id: Option<&str>) -> Result<Parent, String> {
    let parent = find_parent(design, id)?;
    let document = design.editor.document();
    if let Parent::Node(id) = parent {
        if document.origin(id).is_some() {
            return Err(STRUCTURE.to_owned());
        }
        if !document.node(id).is_some_and(can_hold) {
            return Err("parent: only frames, groups and sections can hold layers".to_owned());
        }
    }
    Ok(parent)
}

pub(crate) fn index_in(
    design: &Design,
    parent: Parent,
    index: Option<usize>,
) -> Result<usize, String> {
    let children = design.editor.document().children(parent);
    let count = children.unwrap_or_default().len();
    match index {
        Some(index) if index > count => Err(format!("index: the parent only has {count} children")),
        index => Ok(index.unwrap_or(count)),
    }
}

/// A lock is how the user says that something is finished.
pub(crate) fn check_locks(
    document: &Document,
    layers: impl IntoIterator<Item = NodeId>,
) -> Result<(), String> {
    let around = |id: &NodeId| document.node(*id)?.parent.node();
    for id in layers {
        let locked = iter::successors(Some(id), around)
            .find_map(|id| Some((id, document.node(id).filter(|node| node.locked)?)));
        if let Some((id, node)) = locked {
            return Err(format!(
                "Nothing was changed. Layer {} \"{}\" is locked. If the user wants this change, \
                 unlock it with locked: false.",
                ids::layer(id),
                start(&node.name)
            ));
        }
    }
    Ok(())
}

/// The same door as for every change with the mouse.
/// `text` is for the user, who sees what agents do. If everything is like this already,
/// the request has succeeded, and there is no undo step.
pub(crate) fn commit(
    design: &mut Design,
    ops: Vec<Op>,
    text: String,
    layers: &[NodeId],
) -> Result<(), String> {
    let unlocked: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Set {
                node,
                prop: Prop::Locked(false),
            } => Some(*node),
            _ => None,
        })
        .collect();
    let targets = ops.iter().flat_map(|op| match op {
        Op::Set { node, .. } | Op::Remove { node } => [Some(*node), None],
        Op::Move { node, parent, .. } => [Some(*node), parent.node()],
        Op::Insert { parent, .. } => [parent.node(), None],
        _ => [None, None],
    });
    let document = design.editor.document();
    let targets = targets.flatten().filter(|id| !unlocked.contains(id));
    check_locks(document, targets)?;
    // The user can have left a text without finishing it. That is a step of its own.
    design.editor.finish_typing();
    if design.editor.commit_for_agent(ops).map_err(refused)? {
        let layers = layers.to_vec();
        design.changes.push(Change { text, layers });
    }
    Ok(())
}

pub(crate) fn undo(design: &mut Design) -> Result<Value, String> {
    if !design.editor.undo_for_agent() {
        return Err("Nothing was undone. The last change is not from an agent, \
                    and only the user can take back their own."
            .to_owned());
    }
    design.changes.push(Change {
        text: "Took back a change".to_owned(),
        layers: vec![],
    });
    Ok(json!({ "undone": true }))
}

/// "3 layers"
pub(crate) fn layers_text(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} layer{plural}")
}

pub(crate) fn refused(error: OpError) -> String {
    format!("Nothing was changed, because {error}.")
}
