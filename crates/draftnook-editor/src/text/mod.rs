//! Keeps the size of text layers in step with their text.

pub mod replace;
pub mod typing;

use std::collections::{BTreeMap, BTreeSet};

use draftnook_doc::{
    Document, Node, NodeId, NodeKind, Op, OpError, Parent, Prop, Sizing, TextContent, TextSizing,
};
use draftnook_scene::{board_size, fitted};
use draftnook_text::Fonts;

use crate::Editor;
use crate::components::libraries::with_shared;
use crate::layout::auto_layout::keep_places;
use crate::layout::group::remove_empty;

impl Editor {
    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// Fonts of the document that are not installed, with the names of the layers.
    pub fn missing_fonts(&self) -> BTreeMap<String, Vec<String>> {
        let mut missing: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let layers = self.text_layers().into_iter();
        for node in layers.filter_map(|id| self.document.node(id)) {
            let used: BTreeSet<_> = node.kind.texts().iter().map(|text| &text.family).collect();
            for family in used {
                if !self.fonts.has_family(family) {
                    let layers = missing.entry(family.clone()).or_default();
                    layers.push(node.name.clone());
                }
            }
        }
        missing
    }

    /// Uses other fonts on all pages, as one undo step. Maps old names to new ones.
    pub fn replace_fonts(&mut self, replacements: &BTreeMap<String, String>) {
        let mut ops = vec![];
        for node in self.text_layers() {
            let Some(old) = self.document.node(node).map(|node| &node.kind) else {
                continue;
            };
            let mut kind = old.clone();
            for content in kind.texts_mut() {
                if let Some(family) = replacements.get(&content.family) {
                    content.family.clone_from(family);
                }
            }
            if kind != *old {
                let prop = Prop::Kind(kind);
                ops.push(Op::Set { node, prop });
            }
        }
        self.commit(ops);
    }

    /// All layers with text on all pages. Those of components come before their copies in
    /// instances, which follow them.
    fn text_layers(&self) -> Vec<NodeId> {
        let top = self.document.pages().iter().flat_map(|page| &page.children);
        let all = top.flat_map(|id| self.document.with_descendants(*id));
        let has_text = |id: &NodeId| {
            let node = self.document.node(*id);
            node.is_some_and(|node| !node.kind.texts().is_empty())
        };
        let mut all: Vec<_> = all.filter(has_text).collect();
        all.sort_by_key(|id| self.document.is_inside_instance(*id));
        all
    }

    /// Call this when more fonts were loaded. The document stays as it is.
    pub fn fonts_changed(&mut self) {
        self.lay_out_libraries();
        self.refresh();
    }

    /// The document after these operations, and the operations with everything added that
    /// follows from them: a longer text, for example, needs a larger layer.
    pub(crate) fn settle(&self, new: Vec<Op>) -> Result<(Document, Vec<Op>), OpError> {
        self.check_shared(&new)?;
        self.settle_after(self.copies_for(&new), new)
    }

    /// `copies` belong to libraries and come first. Nothing else may change copied items.
    pub(crate) fn settle_after(
        &self,
        copies: Vec<Op>,
        new: Vec<Op>,
    ) -> Result<(Document, Vec<Op>), OpError> {
        let mut wanted = keep_places(&self.document, &new);
        wanted.extend(self.follow_frames(&new));
        wanted.extend(new);
        let mut ops = vec![];
        let mut document = self.source.clone();
        for op in copies {
            document.apply(op.clone())?;
            ops.push(op);
        }
        let mut touched = BTreeSet::new();
        let mut resized = BTreeSet::new();
        let mut parents = BTreeSet::new();
        // Looking for this again for each of thousands of deleted layers would take seconds.
        let mut used = None;
        let wanted = wanted.into_iter().flat_map(|op| self.without_bindings(op));
        for op in wanted {
            let op = with_shared(&document, op);
            let steps = match op {
                Op::Remove { node } if !self.document.is_inside_instance(node) => {
                    let used = used.get_or_insert_with(|| document.used_components());
                    let mut dropped = document.with_descendants(node).into_iter();
                    match dropped.any(|id| used.contains(&id)) {
                        true => self.to_source(&document, op),
                        false => vec![op],
                    }
                }
                op => self.to_source(&document, op),
            };
            // A removal only takes instances away, but other steps can add some.
            if steps.iter().any(|op| !matches!(op, Op::Remove { .. })) {
                used = None;
            }
            ops.extend(steps.iter().cloned());
            for op in &steps {
                if let Op::Remove { node } | Op::Move { node, .. } = op
                    && let Some(Parent::Node(parent)) = document.node(*node).map(|node| node.parent)
                {
                    parents.insert(parent);
                }
                document.apply(op.clone())?;
                match op {
                    Op::Set { node, prop } => match prop {
                        Prop::Size(_) => {
                            touched.insert(*node);
                            resized.insert(*node);
                        }
                        Prop::Kind(_) => _ = touched.insert(*node),
                        _ => {}
                    },
                    Op::Insert { subtree, .. } => touched.extend(subtree.ids()),
                    _ => {}
                }
            }
        }
        for id in touched {
            let Some(node) = document.node(id) else {
                continue;
            };
            let old = self.document.node(id).filter(|_| resized.contains(&id));
            let mut props = fit(&self.fonts, old, node);
            props.extend(old.and_then(|old| fixed(old, node)));
            for prop in props {
                let op = Op::Set { node: id, prop };
                document.apply(op.clone())?;
                ops.push(op);
            }
        }
        self.release_connectors(&mut document, &mut ops)?;
        self.fit_bound_texts(&mut document, &mut ops)?;
        remove_empty(&mut document, parents, &mut ops)?;
        ops.extend(document.tidy_slides()?);
        Ok((document, ops))
    }

    /// The text of a layer, or `None` if it is of another kind.
    pub fn text(&self, id: NodeId) -> Option<&TextContent> {
        match &self.document.node(id)?.kind {
            NodeKind::Text(content) => Some(content),
            _ => None,
        }
    }
}

/// A layer that someone gave another size no longer follows its content or its frame in
/// this direction.
fn fixed(old: &Node, node: &Node) -> Option<Prop> {
    let [mut horizontal, mut vertical] = node.sizing;
    if old.size.width != node.size.width {
        horizontal = Sizing::Fixed;
    }
    if old.size.height != node.size.height {
        vertical = Sizing::Fixed;
    }
    let sizing = [horizontal, vertical];
    (sizing != node.sizing).then_some(Prop::Sizing(sizing))
}

/// How a text follows its content after someone gave it another width or height.
pub(crate) fn resized(old: TextSizing, is_new_height: bool) -> TextSizing {
    match old {
        _ if is_new_height => TextSizing::Fixed,
        TextSizing::AutoWidth => TextSizing::AutoHeight,
        old => old,
    }
}

/// What must change so that the layer fits its text again. `old` is the layer before
/// someone gave it another size.
fn fit(fonts: &Fonts, old: Option<&Node>, node: &Node) -> Vec<Prop> {
    if let NodeKind::Board(layer) = &node.kind {
        let size = board_size(fonts, node.size, layer);
        let place = node.transform.to_affine(node.size);
        return match size == node.size {
            true => vec![],
            false => vec![
                Prop::Size(size),
                Prop::Transform(node.transform.with_affine(place, size)),
            ],
        };
    }
    let NodeKind::Text(content) = &node.kind else {
        return vec![];
    };
    let mut props = vec![];
    let mut content = content.clone();
    if let Some(old) = old
        && let NodeKind::Text(old_content) = &old.kind
        && old_content.sizing == content.sizing
        // The scale tool changes both, and the layer still follows its text.
        && old_content.size == content.size
        && old.size != node.size
    {
        // Someone else than the text has changed the size, so it no longer follows there.
        content.sizing = resized(content.sizing, old.size.height != node.size.height);
        if content.sizing != old_content.sizing {
            props.push(Prop::Kind(NodeKind::Text(content.clone())));
        }
    }
    if let Some((transform, size)) = fitted(fonts, node, &content) {
        props.push(Prop::Size(size));
        props.push(Prop::Transform(transform));
    }
    props
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Rect, Size};
    use draftnook_doc::{AutoLayout, Direction, Parent, TextAlign};

    fn editor(content: TextContent) -> (Editor, NodeId) {
        let mut editor = Editor::new(Document::new());
        let page = Parent::Page(editor.page());
        let rect = Rect::new(100.0, 0.0, 100.0, 0.0);
        let node = Node::new(page, "Text", rect, NodeKind::Text(content));
        let id = editor.source.reserve_id();
        editor.commit(vec![Op::Insert {
            subtree: draftnook_doc::Subtree::single(id, node),
            parent: page,
            index: 0,
        }]);
        (editor, id)
    }

    fn set(editor: &mut Editor, node: NodeId, prop: Prop) -> (Size, TextSizing) {
        editor.commit(vec![Op::Set { node, prop }]);
        let size = editor.document().node(node).unwrap().size;
        (size, editor.text(node).unwrap().sizing)
    }

    #[test]
    fn the_layer_follows_the_text() {
        let (mut editor, id) = editor(TextContent::new("One"));
        let small = editor.document().node(id).unwrap().size;
        let mut content = TextContent::new("One and two");
        let kind = NodeKind::Text(content.clone());
        let (wide, _) = set(&mut editor, id, Prop::Kind(kind));
        assert!(wide.width > 2.0 * small.width && wide.height == small.height);
        content.text.push_str("\nThree");
        let kind = NodeKind::Text(content);
        let (tall, _) = set(&mut editor, id, Prop::Kind(kind));
        assert_eq!(tall.width, wide.width);
        assert!((tall.height - 2.0 * small.height).abs() < 1e-9);
        editor.run(crate::Command::Undo);
        assert_eq!(editor.document().node(id).unwrap().size, wide);
    }

    #[test]
    fn a_new_size_changes_the_sizing() {
        let (mut editor, id) = editor(TextContent::new("One and two"));
        let old = editor.document().node(id).unwrap().size;
        let narrow = Size::new(40.0, old.height);
        let (size, sizing) = set(&mut editor, id, Prop::Size(narrow));
        assert_eq!(sizing, TextSizing::AutoHeight);
        assert!((size.height - 3.0 * old.height).abs() < 1e-9, "{size:?}");
        assert_eq!(size.width, 40.0);
        let fixed = Size::new(60.0, 200.0);
        assert_eq!(
            set(&mut editor, id, Prop::Size(fixed)),
            (fixed, TextSizing::Fixed)
        );
    }

    #[test]
    fn a_button_follows_its_label_until_it_is_resized() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut button = Node::frame(page, "Button", Rect::new(0.0, 0.0, 9.0, 9.0));
        button.layout = Some(AutoLayout {
            padding: [16.0; 4],
            ..AutoLayout::new(Direction::Row)
        });
        button.sizing = [Sizing::Hug; 2];
        let button = document.add_node(button).unwrap();
        let kind = |text: &str| NodeKind::Text(TextContent::new(text));
        let label = Node::new(Parent::Node(button), "Label", Rect::ZERO, kind("Save"));
        let label = document.add_node(label).unwrap();
        let mut editor = Editor::new(document);
        let size = |editor: &Editor, id| editor.document().node(id).unwrap().size;
        for text in ["Save", "Save as..."] {
            set(&mut editor, label, Prop::Kind(kind(text)));
            let expected = size(&editor, label) + Size::new(32.0, 32.0);
            assert_eq!(size(&editor, button), expected);
        }

        let hugged = size(&editor, button);
        let wide = Size::new(300.0, hugged.height);
        editor.commit(vec![Op::Set {
            node: button,
            prop: Prop::Size(wide),
        }]);
        assert_eq!(size(&editor, button), wide);
        let sizing = editor.document().node(button).unwrap().sizing;
        assert_eq!(sizing, [Sizing::Fixed, Sizing::Hug]);
        editor.run(crate::Command::Undo);
        assert_eq!(size(&editor, button), hugged);
    }

    #[test]
    fn missing_fonts_are_only_replaced_on_request() {
        let mut content = TextContent::new("One");
        content.family = "Not here".to_owned();
        let (mut editor, id) = editor(content);
        let position = editor.position();
        let missing = BTreeMap::from([("Not here".to_owned(), vec!["Text".to_owned()])]);
        assert_eq!(editor.missing_fonts(), missing);
        editor.replace_fonts(&BTreeMap::new());
        assert_eq!(editor.position(), position);
        assert_eq!(editor.text(id).unwrap().family, "Not here");

        let new = BTreeMap::from([("Not here".to_owned(), "Inter".to_owned())]);
        editor.replace_fonts(&new);
        assert_eq!(editor.text(id).unwrap().family, "Inter");
        assert!(editor.missing_fonts().is_empty());
    }

    #[test]
    fn right_aligned_text_grows_to_the_left() {
        let mut content = TextContent::new("One");
        content.align = TextAlign::Right;
        let (mut editor, id) = editor(content.clone());
        content.text.push_str(" and two");
        set(&mut editor, id, Prop::Kind(NodeKind::Text(content)));
        let bounds = editor.scene().item(id).unwrap().bounds();
        assert!((bounds.x1 - 100.0).abs() < 1e-9, "{bounds:?}");
    }
}
