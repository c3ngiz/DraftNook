//! What all tools need that change the design: checks before a change, and the change itself.

use std::iter;

use draftnook_doc::{Document, DocumentKind, Node, NodeId, NodeKind, Op, OpError, Parent, Prop};

use crate::ids;
use crate::queue::Design;
use crate::read::{find_parent, start};

/// More in one request would block the app for a noticeable time.
const MAX_LAYERS: usize = 1000;

/// Why most changes inside an instance are refused.
pub(crate) const STRUCTURE: &str = "Nothing was changed. The structure of an instance comes from its \
    component. Change the component, or hide the layer with visible: false.";

pub(crate) fn check_count(count: usize) -> Result<(), String> {
    match count {
        0 => Err("The list of layers is empty.".to_owned()),
        1..=MAX_LAYERS => Ok(()),
        _ => Err(format!(
            "{count} layers are too many. The limit is {MAX_LAYERS}."
        )),
    }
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

/// The slides of a deck are frames on its only page.
pub(crate) fn check_has_pages(design: &Design) -> Result<(), String> {
    match design.editor.document().kind() {
        DocumentKind::Deck => Err("A deck has only one page. Its slides are frames.".to_owned()),
        DocumentKind::Design | DocumentKind::Board => Ok(()),
    }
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

pub(crate) fn can_hold(node: &Node) -> bool {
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
        design.record(text, layers.to_vec());
    }
    Ok(())
}

/// "3 layers"
pub(crate) fn layers_text(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} layer{plural}")
}

pub(crate) fn refused(error: OpError) -> String {
    format!("Nothing was changed, because {error}.")
}

pub(crate) fn is_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 200
}

pub(crate) fn check_name(name: &str) -> Result<(), String> {
    match is_name(name) {
        true => Ok(()),
        false => Err("name: needs 1 to 200 letters".to_owned()),
    }
}
