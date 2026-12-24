//! Copying layers as text, so that they can be pasted into another window, too.

use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

use base64::Engine;
use base64::prelude::BASE64_STANDARD as BASE64;
use draftnook_doc::kurbo::{Point, Rect, Size, Vec2};
use draftnook_doc::{
    Action, Asset, Fill, Node, NodeId, NodeKind, Op, Parent, Prop, Property, PropertyKind, Subtree,
    TextContent, TextSizing,
};
use serde::{Deserialize, Serialize};

use crate::gesture::new_text;
use crate::layout::arrange::in_page_order;
use crate::{Editor, Tool};

/// Tells our own text on the clipboard apart from any other JSON.
const MARKER: &str = "draftnook/nodes";

/// How far the first duplicate is away from its original.
const DUPLICATE_DISTANCE: Vec2 = Vec2::new(10.0, 10.0);

#[derive(Serialize, Deserialize)]
struct Clipboard {
    marker: String,
    /// The images that the layers use. Another window does not have them.
    #[serde(default)]
    images: Vec<CopiedImage>,
    /// From back to front.
    layers: Vec<Copied>,
}

#[derive(Serialize, Deserialize)]
struct CopiedImage {
    #[serde(flatten)]
    asset: Asset,
    /// The file in Base64, because the clipboard only takes text.
    data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Copied {
    /// The transform of its root leads to the page, not to the parent it had.
    pub subtree: Subtree,
    /// The same without instances, for a document that does not have their components.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain: Option<Subtree>,
    /// Where the coordinates of the old parent started on the page.
    pub origin: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PastePlace {
    /// In the middle of the selected frame, or else of the canvas.
    #[default]
    Center,
    /// Where it was before, seen from the frame around it.
    Same,
    /// In front of the selected layers and on their center.
    OverSelection,
}

/// The last copies, to repeat the distance to their originals.
#[derive(Debug, Clone)]
pub(crate) struct Duplicated {
    /// The top left corner around the originals.
    pub from: Point,
    pub copies: Vec<NodeId>,
}

impl Editor {
    /// The selected layers as text for the clipboard.
    pub fn copy(&mut self) -> Option<String> {
        let nodes = self.ordered_selection();
        let copied = self.document.with_all_descendants(&nodes);
        let layers: Vec<_> = nodes
            .iter()
            .filter_map(|id| self.copied_for_clipboard(*id, &copied))
            .collect();
        if layers.is_empty() {
            return None;
        }
        self.copied = nodes;
        let marker = MARKER.to_owned();
        let nodes = layers.iter().flat_map(|layer| layer.subtree.nodes.values());
        let images: BTreeSet<_> = nodes.flat_map(Node::assets).collect();
        let images = images.into_iter().filter_map(|id| {
            let asset = self.document.asset(id)?.clone();
            let data = BASE64.encode(&asset.bytes);
            Some(CopiedImage { asset, data })
        });
        let clipboard = Clipboard {
            marker,
            images: images.collect(),
            layers,
        };
        let text = serde_json::to_string(&clipboard).ok()?;
        self.copied_text_hash = hash(&text);
        Some(text)
    }

    /// A copy with new IDs. A copied component is an instance.
    pub fn copy_of(&mut self, id: NodeId) -> Option<Subtree> {
        if self.document.node(id).is_none() {
            // A component of a library.
            let document = self.document_with(id);
            let name = |id| document.component_name(id).map(str::to_owned);
            let subtree = document.collapsed(id)?.with_instances(name);
            return self.source.renumber(&subtree).ok();
        }
        let (_, copy) = self.copies_of(&[id]).pop()?;
        Some(copy)
    }

    /// The same for several layers, together with their old IDs. Links between them lead to
    /// the copies.
    pub(crate) fn copies_of(&mut self, nodes: &[NodeId]) -> Vec<(NodeId, Subtree)> {
        let name = |id| self.document.component_name(id).map(str::to_owned);
        let copied = self.document.with_all_descendants(nodes);
        let subtrees = nodes.iter().filter_map(|id| {
            let mut subtree = self.document.collapsed(*id)?;
            self.release_copy(&mut subtree, &copied);
            Some((*id, subtree.with_instances(name)))
        });
        let (ids, subtrees): (Vec<_>, Vec<_>) = subtrees.unzip();
        let copies = self.source.renumber_all(&subtrees).unwrap_or_default();
        ids.into_iter().zip(copies).collect()
    }

    /// A copied connector only stays at shapes that are copied with it.
    fn release_copy(&self, subtree: &mut Subtree, copied: &BTreeSet<NodeId>) {
        for (id, node) in &mut subtree.nodes {
            let released = self.document.released(*id, |id| !copied.contains(&id));
            if let Some((connector, new)) = node.connector_mut().zip(released) {
                *connector = new;
            }
        }
    }

    /// Puts a copy of this layer directly on the page, at the same place.
    fn copied(&self, id: NodeId, subtree: Subtree, plain: Option<Subtree>) -> Option<Copied> {
        let parent = self.document.to_page(self.document.node(id)?.parent);
        let on_page = |mut subtree: Subtree| {
            let root = subtree.nodes.get_mut(&subtree.root)?;
            let place = parent * root.transform.to_affine(root.size);
            root.transform = root.transform.with_affine(place, root.size);
            Some(subtree)
        };
        Some(Copied {
            subtree: on_page(subtree)?,
            plain: plain.and_then(on_page),
            origin: parent.translation().to_point(),
        })
    }

    /// With the old IDs, to find the components again when pasting.
    fn copied_for_clipboard(&self, id: NodeId, copied: &BTreeSet<NodeId>) -> Option<Copied> {
        let mut subtree = self.document.collapsed(id)?;
        self.release_copy(&mut subtree, copied);
        let has_instances = subtree.nodes.values().any(|node| node.instance().is_some());
        let plain = has_instances.then(|| self.document.subtree(id)).flatten();
        self.copied(id, subtree, plain)
    }

    /// Pastes copied layers. Any other text becomes a text layer.
    pub fn paste(&mut self, text: &str, place: PastePlace) {
        if self.is_dragging() || self.dev_mode || text.trim().is_empty() {
            return;
        }
        self.finish_typing();
        let clipboard = serde_json::from_str::<Clipboard>(text);
        let mut layers = match clipboard {
            Ok(clipboard) if clipboard.marker == MARKER => {
                self.add_images(clipboard.images);
                clipboard.layers
            }
            _ => vec![self.copied_text(text)],
        };
        // The text could have been changed, or come from anywhere.
        let is_ours = hash(text) == self.copied_text_hash;
        // A component that was cut keeps its ID. `insert_new` moves it back.
        let is_back =
            |editor: &Self, layer: &Copied| is_ours && editor.is_removed(layer.subtree.root);
        let mut subtrees = vec![];
        for layer in &mut layers {
            if is_back(self, layer) {
                continue;
            }
            if is_ours {
                let name = |id| self.source.component_name(id).map(str::to_owned);
                layer.subtree = layer.subtree.clone().with_instances(name);
            } else {
                if let Some(plain) = layer.plain.take() {
                    layer.subtree = plain;
                }
                remove_foreign_links(&mut layer.subtree);
            }
            let Some(adapted) = self.source.adapted(layer.subtree.clone()) else {
                return;
            };
            subtrees.push(adapted);
        }
        let Ok(copies) = self.source.renumber_all(&subtrees) else {
            return;
        };
        let new = layers.iter_mut().filter(|layer| !is_back(self, layer));
        for (layer, copy) in new.zip(copies) {
            layer.subtree = copy;
        }
        let has_section = layers.iter().any(|layer| {
            let root = layer.subtree.nodes.get(&layer.subtree.root);
            root.is_some_and(|node| node.kind == NodeKind::Section)
        });
        let Some((parent, index)) = self.paste_target(place, has_section) else {
            return;
        };
        let distance = self.paste_distance(&layers, parent, place);
        let to_parent = self.document.to_page(parent).translation();
        self.insert_new(layers, parent, index, |layer| match (place, parent) {
            (PastePlace::Same, Parent::Node(_)) => to_parent - layer.origin.to_vec2(),
            _ => distance,
        });
    }

    fn add_images(&mut self, images: Vec<CopiedImage>) {
        for CopiedImage { mut asset, data } in images {
            // Without its content, the layer is refused later.
            if let Ok(bytes) = BASE64.decode(data) {
                asset.bytes = bytes.into();
                self.source.add_asset(asset);
            }
        }
    }

    /// Inserts layers and selects them. `distance` says how far to move each one.
    pub(crate) fn insert_new(
        &mut self,
        layers: Vec<Copied>,
        parent: Parent,
        index: usize,
        distance: impl Fn(&Copied) -> Vec2,
    ) {
        let mut ops = vec![];
        let mut pasted = vec![];
        for (offset, mut layer) in layers.into_iter().enumerate() {
            let root = layer.subtree.root;
            pasted.push(root);
            let distance = distance(&layer);
            if let Some(node) = layer.subtree.nodes.get_mut(&root) {
                node.transform.position += distance;
            }
            let index = index + offset;
            let transform = layer.subtree.nodes.get(&root).map(|node| node.transform);
            match (self.insert_at(layer.subtree, parent, index), transform) {
                (_, Some(transform)) if self.is_removed(root) => {
                    let node = root;
                    ops.push(Op::Move {
                        node,
                        parent,
                        index,
                    });
                    let prop = Prop::Transform(transform);
                    ops.push(Op::Set { node, prop });
                }
                (op, _) => ops.push(op),
            }
        }
        self.commit(ops);
        self.select_new(pasted);
    }

    fn copied_text(&mut self, text: &str) -> Copied {
        let content = TextContent {
            sizing: TextSizing::AutoWidth,
            ..TextContent::new(text)
        };
        let size = self.fonts.layout(&content, Size::ZERO).size;
        let node = new_text(Parent::Page(self.page), size.to_rect(), content);
        Copied {
            subtree: Subtree::single(self.source.reserve_id(), node),
            plain: None,
            origin: Point::ZERO,
        }
    }

    /// The parent for new layers, and the index of the first one there.
    pub(crate) fn paste_target(
        &self,
        place: PastePlace,
        has_section: bool,
    ) -> Option<(Parent, usize)> {
        let (parent, index) = self.wanted_target(place)?;
        let allowed = self.allowed_parent(parent, has_section);
        match allowed == parent {
            true => Some((parent, index)),
            false => Some((allowed, self.document.children(allowed)?.len())),
        }
    }

    fn wanted_target(&self, place: PastePlace) -> Option<(Parent, usize)> {
        let selected = in_page_order(&self.document, self.page, &self.selection);
        if let [id] = selected[..]
            && let Some(node) = self.document.node(id)
            && matches!(node.kind, NodeKind::Frame { .. } | NodeKind::Section)
            && self.document.origin(id).is_none()
            && place != PastePlace::OverSelection
            // Someone who copies a frame wants a second one beside it, not inside.
            && self.copied != selected
        {
            return Some((Parent::Node(id), node.children.len()));
        }
        match selected.last() {
            Some(front) => {
                // Not into an instance, but in front of it.
                let origin = self.document.origin(*front);
                let front = origin.map_or(*front, |origin| origin.instance);
                let (parent, index) = self.document.place(front)?;
                let index = match place {
                    PastePlace::OverSelection => index + 1,
                    _ => self.document.children(parent)?.len(),
                };
                Some((parent, index))
            }
            None => {
                let page = Parent::Page(self.page);
                Some((page, self.document.children(page)?.len()))
            }
        }
    }

    pub(crate) fn paste_distance(
        &self,
        layers: &[Copied],
        parent: Parent,
        place: PastePlace,
    ) -> Vec2 {
        let bounds = layers.iter().filter_map(|layer| {
            let root = layer.subtree.measured()?;
            let place = root.transform.to_affine(root.size);
            Some(place.transform_rect_bbox(root.size.to_rect()))
        });
        let Some(bounds) = bounds.reduce(|all, layer: Rect| all.union(layer)) else {
            return Vec2::ZERO;
        };
        let frame = match parent {
            Parent::Node(id) if self.selection == [id] => self.scene().item(id),
            _ => None,
        };
        let center = match (place, frame) {
            (PastePlace::Same, _) => return Vec2::ZERO,
            (PastePlace::OverSelection, _) => self
                .selection_box()
                .map(|area| area.transform * area.size.to_rect().center()),
            (PastePlace::Center, Some(frame)) => Some(frame.bounds().center()),
            (PastePlace::Center, None) => None,
        };
        let canvas = self.canvas_size().to_rect().center();
        let center = center.unwrap_or_else(|| self.view.to_page(canvas));
        // The top left corner decides, because it should lie on a whole number.
        (center - bounds.size().to_vec2() / 2.0).round() - bounds.origin()
    }

    /// Copies the selected layers right in front of themselves. Repeated, every copy has
    /// the same distance to the one before.
    pub(crate) fn duplicate(&mut self) {
        let nodes = self.ordered_selection();
        let Some(from) = self.selection_origin() else {
            return;
        };
        let last = self.duplicated.as_ref();
        let distance = match last.filter(|last| last.copies == nodes) {
            Some(last) => from - last.from,
            None => DUPLICATE_DISTANCE,
        };
        let copies = self.copy_layers(&nodes);
        let ops = self.insert_copies(&copies, None, distance);
        self.finish_copies(from, ops, &copies);
    }

    /// Copies layers without inserting them, together with the IDs of the originals.
    pub(crate) fn copy_layers(&mut self, nodes: &[NodeId]) -> Vec<(NodeId, Copied)> {
        let copies = self.copies_of(nodes).into_iter();
        let copies = copies.filter_map(|(id, subtree)| Some((id, self.copied(id, subtree, None)?)));
        copies.collect()
    }

    /// Inserts copies at one place, or else each one right in front of its original.
    pub(crate) fn insert_copies(
        &self,
        copies: &[(NodeId, Copied)],
        target: Option<(Parent, usize)>,
        distance: Vec2,
    ) -> Vec<Op> {
        let place_of = |copy: &(NodeId, Copied)| match target {
            Some(target) => Some(target),
            None => {
                let (parent, index) = self.document.place(copy.0)?;
                Some((parent, index + 1))
            }
        };
        let mut counts: HashMap<Parent, usize> = HashMap::new();
        let ops = copies.iter().filter_map(|copy| {
            let (parent, index) = place_of(copy)?;
            // Every copy before this one in the same parent has moved it by one place.
            let earlier = counts.entry(parent).or_default();
            let index = index + *earlier;
            *earlier += 1;
            let mut subtree = copy.1.subtree.clone();
            if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
                node.transform.position += distance;
                // The cells of the original are taken.
                node.grid = None;
            }
            Some(self.insert_at(subtree, parent, index))
        });
        ops.collect()
    }

    /// What `insert_copies` does, for any layers and without selecting them. Also returns
    /// the IDs of the originals with those of their copies, from back to front.
    pub fn duplicate_ops(
        &mut self,
        layers: &[NodeId],
        target: Option<(Parent, usize)>,
        distance: Vec2,
    ) -> (Vec<Op>, Vec<(NodeId, NodeId)>) {
        let pages = self.document.pages().iter();
        let layers: Vec<_> = pages
            .flat_map(|page| in_page_order(&self.document, page.id, layers))
            .filter(|id| !self.is_inside(*id, layers))
            .collect();
        let copies = self.copy_layers(&layers);
        let ops = self.insert_copies(&copies, target, distance);
        let ids = copies.iter().map(|(old, copy)| (*old, copy.subtree.root));
        (ops, ids.collect())
    }

    /// `from` is the top left corner around the originals.
    pub(crate) fn finish_copies(&mut self, from: Point, ops: Vec<Op>, copies: &[(NodeId, Copied)]) {
        // Undo selects the originals again.
        self.selection = copies.iter().map(|(old, _)| *old).collect();
        self.commit(ops);
        let copies = copied_ids(copies);
        self.duplicated = Some(Duplicated {
            from,
            copies: copies.clone(),
        });
        self.select_new(copies);
    }

    /// The top left corner around the selection on the page.
    pub(crate) fn selection_origin(&self) -> Option<Point> {
        Some(self.selection_box()?.bounds().origin())
    }

    pub(crate) fn select_new(&mut self, mut nodes: Vec<NodeId>) {
        // Layers that were too large or too deep do not exist.
        nodes.retain(|id| self.document.node(*id).is_some());
        self.selection = nodes;
        self.tool = Tool::Move;
    }

    /// Inserts layers whose root has its transform given for the page. It is changed
    /// here, so that it means the same inside the parent.
    pub(crate) fn insert_at(&self, mut subtree: Subtree, parent: Parent, index: usize) -> Op {
        let from_page = self.document.to_page(parent).inverse();
        if let Some(node) = subtree.nodes.get_mut(&subtree.root) {
            let place = from_page * node.transform.to_affine(node.size);
            node.transform = node.transform.with_affine(place, node.size);
        }
        self.keep_shown_size(&mut subtree, parent);
        Op::Insert {
            subtree,
            parent,
            index,
        }
    }
}

pub(crate) fn copied_ids(copies: &[(NodeId, Copied)]) -> Vec<NodeId> {
    copies.iter().map(|(_, copy)| copy.subtree.root).collect()
}

/// In another document, the ID of the source could belong to any layer.
fn remove_foreign_links(subtree: &mut Subtree) {
    let ids: BTreeSet<_> = subtree.nodes.keys().copied().collect();
    let is_known = |fill: &Fill| fill.pattern().is_none_or(|source| ids.contains(&source));
    for node in subtree.nodes.values_mut() {
        let components = node.component.iter_mut().chain(&mut node.component_set);
        // Instances are ordinary layers by now, so there is nothing to exchange.
        let is_plain = |property: &Property| property.default.kind() != PropertyKind::Component;
        components.for_each(|component| component.properties.retain(is_plain));
    }
    let properties = subtree.nodes.values().flat_map(Node::properties);
    let properties: BTreeSet<_> = properties.map(|property| property.id).collect();
    for node in subtree.nodes.values_mut() {
        node.links.retain(|_, id| properties.contains(id));
        node.fills.retain(&is_known);
        node.strokes.retain(|stroke| is_known(&stroke.fill));
        // The same number is another variable here.
        node.colors_mut().for_each(|color| *color = color.plain());
        for interaction in &mut node.interactions {
            let is_foreign = |action: &Action| {
                matches!(
                    action,
                    Action::SetVariable { .. } | Action::SetMode { .. } | Action::If { .. }
                )
            };
            interaction.actions.retain(|action| !is_foreign(action));
        }
        node.interactions
            .retain(|interaction| !interaction.actions.is_empty());
        let interactions = node.interactions.iter_mut();
        let actions = interactions.flat_map(|interaction| &mut interaction.actions);
        for target in actions.filter_map(Action::target_mut) {
            target.take_if(|target| !ids.contains(target));
        }
        node.bindings.clear();
        node.modes.clear();
        node.styles.clear();
    }
}

/// The text itself can be large, because it contains images.
fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::{Color, Document};

    /// A frame at (100, 0) with a rectangle at (10, 20) inside it.
    fn editor() -> (Editor, NodeId, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let frame = Node::frame(page, "Frame", Rect::new(100.0, 0.0, 300.0, 200.0));
        let frame = document.add_node(frame).unwrap();
        let rect = Rect::new(10.0, 20.0, 50.0, 40.0);
        let child = Node::rectangle(Parent::Node(frame), "Rectangle", rect, Color::hex(0));
        let child = document.add_node(child).unwrap();
        let mut editor = Editor::new(document);
        editor.set_canvas_size(Size::new(1000.0, 800.0));
        (editor, frame, child)
    }

    fn selected_origin(editor: &Editor) -> (f64, f64) {
        let origin = editor.selection_origin().unwrap();
        (origin.x.round(), origin.y.round())
    }

    #[test]
    fn a_copied_picture_shows_only_the_selection() {
        let (mut editor, frame, child) = editor();
        let top = Parent::Page(editor.page());
        let rect = Rect::new(0.0, 0.0, 5.0, 5.0);
        let other = Node::rectangle(top, "Other", rect, Color::hex(0));
        let other = editor.source.add_node(other).unwrap();
        editor.refresh();
        editor.selection = vec![other, child];
        let scene = editor.selected_scene();
        let nodes: Vec<_> = scene.items.iter().map(|item| item.node).collect();
        // Not in the order of the clicks, and without the frame around the child.
        assert_eq!(nodes, [child, other]);
        let place = scene.item(child).unwrap().transform;
        assert_eq!(place * Point::ZERO, Point::new(110.0, 20.0));
        assert!(scene.item(frame).is_none());
    }

    #[test]
    fn copies_have_new_ids_and_come_back_with_undo() {
        let (mut editor, frame, _) = editor();
        let before = editor.document.clone();
        editor.select(frame);
        let text = editor.copy().unwrap();
        editor.paste(&text, PastePlace::Same);
        let copy = editor.selection[0];
        assert_ne!(copy, frame);
        // The frame was copied itself, so the copy lies beside it.
        let node = editor.document.node(copy).unwrap();
        assert_eq!(node.parent, Parent::Page(editor.page));
        assert_eq!(node.children.len(), 1);
        assert_eq!(selected_origin(&editor), (100.0, 0.0));
        editor.run(Command::Undo);
        assert_eq!(editor.document.pages(), before.pages());
    }

    #[test]
    fn another_window_can_paste_into_a_selected_frame() {
        let (mut source, _, child) = editor();
        source.select(child);
        let text = source.copy().unwrap();
        let (mut target, frame, _) = editor();
        target.commit(vec![Op::Set {
            node: frame,
            prop: draftnook_doc::Prop::Transform(draftnook_doc::Transform::at(Point::new(
                500.0, 500.0,
            ))),
        }]);
        target.select(frame);
        target.paste(&text, PastePlace::Same);
        let id = target.selection[0];
        assert_eq!(target.document.place(id), Some((Parent::Node(frame), 1)));
        // The same distance to the corner of the frame.
        assert_eq!(selected_origin(&target), (510.0, 520.0));
        target.select(frame);
        target.paste(&text, PastePlace::Center);
        assert_eq!(selected_origin(&target), (580.0, 590.0));
        target.paste(&text, PastePlace::OverSelection);
        assert_eq!(selected_origin(&target), (580.0, 590.0));
        assert_eq!(
            target.document.children(Parent::Node(frame)).unwrap().len(),
            4
        );
    }

    #[test]
    fn broken_layers_change_nothing() {
        let (mut editor, frame, _) = editor();
        let before = editor.document.clone();
        editor.select(frame);
        let text = editor.copy().unwrap();
        for (old, new) in [
            // An impossible size, and a layer inside that does not exist.
            ("\"width\":40.0", "\"width\":-40.0"),
            ("\"children\":[]", "\"children\":[987]"),
        ] {
            assert!(text.contains(old), "{text}");
            let text = text.replace(old, new);
            editor.paste(&text, PastePlace::Center);
            assert_eq!(editor.document.pages(), before.pages());
        }
    }

    #[test]
    fn other_text_becomes_a_text_layer() {
        let (mut editor, ..) = editor();
        for text in ["Hello\nworld", "{\"marker\":\"other\",\"layers\":[]}"] {
            editor.paste(text, PastePlace::Center);
            let id = editor.selection[0];
            assert_eq!(editor.text(id).unwrap().text, text);
        }
        editor.paste(" \n", PastePlace::Center);
        assert_eq!(editor.document.pages()[0].children.len(), 3);
    }

    #[test]
    fn repeated_duplicates_keep_their_distance() {
        let (mut editor, frame, child) = editor();
        editor.select(child);
        editor.run(Command::Duplicate);
        assert_eq!(selected_origin(&editor), (120.0, 30.0));
        editor.nudge(Vec2::new(40.0, -10.0));
        editor.run(Command::Duplicate);
        assert_eq!(selected_origin(&editor), (210.0, 20.0));
        editor.run(Command::Duplicate);
        assert_eq!(selected_origin(&editor), (260.0, 20.0));
        let children = &editor.document.node(frame).unwrap().children;
        assert_eq!(children.len(), 4);
        // Something else starts from the beginning.
        editor.select(child);
        editor.run(Command::Duplicate);
        assert_eq!(selected_origin(&editor), (120.0, 30.0));
        assert_eq!(editor.document.place(editor.selection[0]).unwrap().1, 1);
    }
}
