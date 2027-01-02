//! Which layer a click means: the outer group, or the layer right under the pointer.

use draftnook_doc::{Constraint, Document, NodeId, NodeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickMode {
    Click,
    /// One level deeper than what is selected.
    DoubleClick,
    /// The layer in front, however deep it is.
    Deepest,
}

/// Icons already saved by place_icon have a transparent frame and a single
/// path that scales on both axes. Recognize them even after renaming.
pub(crate) fn is_icon(document: &Document, id: NodeId) -> bool {
    let Some(frame) = document.node(id) else {
        return false;
    };
    let &[child] = frame.children.as_slice() else {
        return false;
    };
    frame.is_frame()
        && frame.fills.is_empty()
        && document.node(child).is_some_and(|node| {
            matches!(node.kind, NodeKind::Path(_)) && node.constraints == [Constraint::Scale; 2]
        })
}

/// Decides which layer a click selects. `path` holds all layers under the pointer that
/// contain each other, from the outermost to the deepest.
pub(crate) fn pick(
    document: &Document,
    path: &[NodeId],
    mode: PickMode,
    selection: &[NodeId],
) -> Option<NodeId> {
    let last = path.len().checked_sub(1)?;
    let selected = path.iter().rposition(|id| selection.contains(id));
    let index = match mode {
        PickMode::Deepest => last,
        PickMode::DoubleClick => selected.map_or(0, |index| last.min(index + 1)),
        PickMode::Click => {
            // A section only surrounds the screens, so it counts like the page.
            let is_section = |id: &NodeId| {
                document
                    .node(*id)
                    .is_some_and(|n| n.kind == NodeKind::Section)
            };
            let first = path.iter().position(|id| !is_section(id)).unwrap_or(last);
            let top = document.node(path[first])?;
            // An instance is one thing, not a screen with layers.
            let is_frame = matches!(top.kind, NodeKind::Frame { .. } | NodeKind::Section)
                && document.instance(path[first]).is_none()
                && !is_icon(document, path[first]);
            if is_frame && last == first && !top.children.is_empty() && selected.is_none() {
                // The background of a screen. Its name above it selects the screen.
                return None;
            }
            let open = open_layers(document, selection);
            // Next to a selected layer, its neighbors are on the same level.
            let neighbor = (first + 1..=last)
                .rev()
                .find(|i| open.contains(&path[i - 1]));
            neighbor.unwrap_or(if is_frame { last.min(first + 1) } else { first })
        }
    };
    Some(path[index])
}

/// Every layer that contains a selected one.
fn open_layers(document: &Document, selection: &[NodeId]) -> Vec<NodeId> {
    let parents = |id: &NodeId| document.with_parents(*id).skip(1);
    selection.iter().flat_map(parents).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Node, Parent};

    #[test]
    fn follows_the_table_of_examples() {
        use PickMode::{Click, Deepest, DoubleClick};
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut add = |parent, name| {
            let node = Node::frame(parent, name, Rect::new(0.0, 0.0, 10.0, 10.0));
            document.add_node(node).unwrap()
        };
        let screen = add(page, "screen");
        let empty = add(page, "empty");
        let card = add(Parent::Node(screen), "card");
        let other_card = add(Parent::Node(screen), "other card");
        let button = add(Parent::Node(card), "button");
        let other_button = add(Parent::Node(card), "other button");
        let label = add(Parent::Node(button), "label");

        let node = Node::new(page, "section", Rect::ZERO, NodeKind::Section);
        let section = document.add_node(node).unwrap();
        let mut inside = Node::frame(Parent::Node(section), "inside", Rect::ZERO);
        let inner_screen = document.add_node(inside.clone()).unwrap();
        inside.parent = Parent::Node(inner_screen);
        let inner_card = document.add_node(inside).unwrap();

        let deep = [screen, card, button, label];
        for (path, mode, selection, expected) in [
            (&deep[..], Click, None, Some(card)),
            (&deep, Click, Some(other_card), Some(card)),
            (&deep, Click, Some(other_button), Some(button)),
            (&deep, Click, Some(label), Some(label)),
            (&deep, Click, Some(empty), Some(card)),
            (&deep, Deepest, None, Some(label)),
            (&deep, DoubleClick, Some(card), Some(button)),
            (&deep, DoubleClick, Some(button), Some(label)),
            (&deep, DoubleClick, Some(label), Some(label)),
            (&[screen, other_card], Click, Some(label), Some(other_card)),
            (&[screen], Click, None, None),
            (&[screen], Click, Some(card), None),
            (&[screen], Click, Some(screen), Some(screen)),
            (&[empty], Click, None, Some(empty)),
            (&[], Click, Some(card), None),
            (&[section], Click, None, None),
            (&[section, inner_screen], Click, None, None),
            (
                &[section, inner_screen, inner_card],
                Click,
                None,
                Some(inner_card),
            ),
            (
                &[section, inner_screen, inner_card],
                Click,
                Some(screen),
                Some(inner_card),
            ),
        ] {
            let selection = Vec::from_iter(selection);
            let picked = pick(&document, path, mode, &selection);
            assert_eq!(picked, expected, "{path:?} {mode:?} {selection:?}");
        }
    }
}
