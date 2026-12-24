//! The document: all pages and layers, and how to find one of them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::iter;
use std::slice;

use kurbo::Affine;
use serde::{Deserialize, Serialize};

use crate::id::{is_shared, mixed};
use crate::validate::check_tree;
use crate::{
    Asset, AssetId, AutoLayout, Collection, Color, Device, DocumentKind, FileId, Fill, Flow,
    Libraries, Modes, Node, Op, OpError, Origin, Parent, Style, Subtree,
};

/// Identifies a layer. Unique within a document and never used again after deleting.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct NodeId(pub(crate) u64);

impl NodeId {
    /// Layers of a document count up from zero and never get this far.
    const DERIVED: u64 = 1 << 63;

    /// The ID of a layer that an instance shows.
    pub(crate) fn inside(self, original: Self) -> Self {
        Self(mixed(self.0, original.0) | Self::DERIVED)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PageId(u64);

impl PageId {
    /// Holds components that were deleted while instances still use them. It is always the
    /// last page, and nobody sees it.
    pub const REMOVED: Self = Self(u64::MAX);
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    /// Shown behind the layers. It is not part of exported pictures.
    pub background: Color,
    /// For everything on the page, unless a frame chooses another one.
    #[serde(default, skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    #[serde(default, skip_serializing_if = "no_lines")]
    pub ruler_lines: RulerLines,
    /// Where a prototype can start. The first one is the usual one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flows: Vec<Flow>,
    #[serde(default)]
    pub device: Device,
    /// The layers directly on the page, from back to front.
    pub children: Vec<NodeId>,
}

/// Lines that were dragged out of the rulers: the x of vertical ones, and the y of
/// horizontal ones. They count from the frame or page that owns them.
pub type RulerLines = [Vec<f64>; 2];

pub(crate) fn no_lines(lines: &RulerLines) -> bool {
    lines.iter().all(Vec::is_empty)
}

impl Page {
    pub fn new(id: PageId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            background: Color::hex(0xE4E2DD),
            modes: Modes::new(),
            ruler_lines: RulerLines::default(),
            flows: vec![],
            device: Device::None,
            children: vec![],
        }
    }
}

/// Everything that is saved. The fields are private, because operations are the only way
/// to change a document. See `Document::apply`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Document {
    /// Never changes. Files from before there were boards are designs.
    #[serde(default, skip_serializing_if = "DocumentKind::is_design")]
    pub(crate) kind: DocumentKind,
    /// Only for files that were published as a library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) file_id: Option<FileId>,
    pub(crate) pages: Vec<Page>,
    // Unlike a HashMap, this always has the same order. Files and tests are repeatable.
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    next_id: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) assets: BTreeMap<AssetId, Asset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) collections: Vec<Collection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) styles: Vec<Style>,
    #[serde(default, skip_serializing_if = "Libraries::is_empty")]
    pub(crate) libraries: Libraries,
    /// Only filled in a resolved document.
    #[serde(skip)]
    pub(crate) origins: BTreeMap<NodeId, Origin>,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    /// Without the page for removed components.
    pub fn pages(&self) -> &[Page] {
        match self.pages.split_last() {
            Some((last, others)) if last.id == PageId::REMOVED => others,
            _ => &self.pages,
        }
    }

    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &Node)> {
        self.nodes.iter().map(|(id, node)| (*id, node))
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// Adds a page at the end. This is a shortcut for samples and tests.
    pub fn add_page(&mut self, name: impl Into<String>) -> PageId {
        let id = PageId(self.take_id());
        self.pages.push(Page::new(id, name));
        id
    }

    /// The layers directly inside a page or layer, from back to front.
    pub fn children(&self, parent: Parent) -> Option<&[NodeId]> {
        match parent {
            Parent::Page(page) => self.page(page).map(|page| page.children.as_slice()),
            Parent::Node(node) => self.node(node).map(|node| node.children.as_slice()),
        }
    }

    pub(crate) fn children_mut(&mut self, parent: Parent) -> Option<&mut Vec<NodeId>> {
        match parent {
            Parent::Page(id) => {
                let page = self.pages.iter_mut().find(|page| page.id == id)?;
                Some(&mut page.children)
            }
            Parent::Node(id) => Some(&mut self.nodes.get_mut(&id)?.children),
        }
    }

    /// The parent of a layer and its place among the children there.
    pub fn place(&self, node: NodeId) -> Option<(Parent, usize)> {
        let parent = self.node(node)?.parent;
        let index = self.children(parent)?.iter().position(|id| *id == node)?;
        Some((parent, index))
    }

    /// These layers and everything inside them.
    pub fn with_all_descendants(&self, nodes: &[NodeId]) -> BTreeSet<NodeId> {
        let all = nodes.iter().flat_map(|id| self.with_descendants(*id));
        all.collect()
    }

    /// The layer itself and everything inside it, each parent before its children.
    pub fn with_descendants(&self, node: NodeId) -> Vec<NodeId> {
        let mut found = vec![node];
        let mut next = 0;
        while let Some(node) = found.get(next).and_then(|id| self.nodes.get(id)) {
            found.extend(&node.children);
            next += 1;
        }
        found
    }

    /// The layer itself and all layers around it, from the inside to the outside.
    pub fn with_parents(&self, node: NodeId) -> impl Iterator<Item = NodeId> {
        iter::successors(Some(node), |id| self.node(*id)?.parent.node())
    }

    pub fn page_of(&self, node: NodeId) -> Option<PageId> {
        match self.node(self.with_parents(node).last()?)?.parent {
            Parent::Page(page) => Some(page),
            Parent::Node(_) => None,
        }
    }

    /// The auto layout that decides where this layer lies.
    pub fn layout_around(&self, node: &Node) -> Option<&AutoLayout> {
        self.layout_of_parent(node).filter(|_| !node.absolute)
    }

    /// Also for a layer that ignores it.
    pub fn layout_of_parent(&self, node: &Node) -> Option<&AutoLayout> {
        self.node(node.parent.node()?)?.auto_layout()
    }

    /// Converts coordinates inside the parent into coordinates of the page. Unlike the
    /// scene, this also knows hidden layers.
    pub fn to_page(&self, parent: Parent) -> Affine {
        to_page(&self.nodes, parent)
    }

    /// Whether drawing `source` also draws `node`, inside of it or in a pattern. Then
    /// `node` cannot have `source` as its pattern, because it would contain itself.
    pub fn draws(&self, source: NodeId, node: NodeId) -> bool {
        self.reaches(source, node, |id| {
            // The source of a pattern can be missing.
            let node = self.nodes.get(&id);
            let patterns = node.into_iter().flat_map(Node::paints);
            let patterns = patterns.filter_map(Fill::pattern);
            self.contents(id).chain(patterns).collect()
        })
    }

    /// Follows the layers that `next` returns, each one only once.
    pub(crate) fn reaches(
        &self,
        start: NodeId,
        goal: NodeId,
        next: impl Fn(NodeId) -> Vec<NodeId>,
    ) -> bool {
        let mut found = BTreeSet::from([start]);
        let mut open = vec![start];
        while let Some(id) = open.pop() {
            open.extend(next(id).into_iter().filter(|id| found.insert(*id)));
        }
        found.contains(&goal)
    }

    /// All colors on a page, the most frequent one first.
    pub fn colors(&self, page: PageId) -> Vec<Color> {
        let mut counts: BTreeMap<_, (usize, Color)> = BTreeMap::new();
        let top = self.children(Parent::Page(page)).unwrap_or_default();
        let nodes = top.iter().flat_map(|id| self.with_descendants(*id));
        for node in nodes.filter_map(|id| self.node(id)) {
            for color in node.colors() {
                counts.entry(color.to_bytes()).or_insert((0, color)).0 += 1;
            }
        }
        let mut counts: Vec<_> = counts.into_values().collect();
        counts.sort_by_key(|(count, _)| Reverse(*count));
        counts.into_iter().map(|(_, color)| color).collect()
    }

    /// Allows the IDs that a changed copy of this document has reserved.
    pub fn reserve_ids_of(&mut self, copy: &Self) {
        self.next_id = self.next_id.max(copy.next_id);
    }

    /// Returns an ID for a new layer. This is not a change that can be undone, so an ID
    /// is never used twice, not even after undo.
    pub fn reserve_id(&mut self) -> NodeId {
        NodeId(self.take_id())
    }

    /// Like `reserve_id`, for a new page.
    pub fn reserve_page_id(&mut self) -> PageId {
        PageId(self.take_id())
    }

    pub(crate) fn is_reserved(&self, id: NodeId) -> bool {
        self.is_reserved_number(id.0) && id.0 < NodeId::DERIVED
    }

    /// The IDs of library items do not come from the counter of this document.
    pub(crate) fn is_reserved_number(&self, id: u64) -> bool {
        id < self.next_id || is_shared(id)
    }

    pub(crate) fn is_reserved_page_id(&self, id: PageId) -> bool {
        id.0 < self.next_id || id == PageId::REMOVED
    }

    /// A layer with everything inside it.
    pub fn subtree(&self, root: NodeId) -> Option<Subtree> {
        self.node(root)?;
        let ids = self.with_descendants(root).into_iter();
        let nodes = ids.filter_map(|id| Some((id, self.node(id)?.clone())));
        let nodes = nodes.collect();
        Some(Subtree { root, nodes })
    }

    /// The same layers with new IDs. They may come from another document, so this checks
    /// whether they fit together.
    pub fn renumber(&mut self, subtree: &Subtree) -> Result<Subtree, OpError> {
        let copies = self.renumber_all(slice::from_ref(subtree))?;
        copies.into_iter().next().ok_or(OpError::BrokenSubtree)
    }

    /// The same for several layers. Links from one of them to another lead to its copy.
    pub fn renumber_all(&mut self, subtrees: &[Subtree]) -> Result<Vec<Subtree>, OpError> {
        let mut new_ids = BTreeMap::new();
        for subtree in subtrees {
            check_tree(&subtree.nodes, vec![subtree.root], 0)?;
            self.check_assets(subtree.nodes.values().flat_map(Node::assets))?;
            for id in subtree.ids() {
                if new_ids.insert(id, self.reserve_id()).is_some() {
                    return Err(OpError::InvalidId);
                }
            }
        }
        let copies = subtrees.iter();
        Ok(copies
            .map(|subtree| self.renumbered(subtree, &new_ids))
            .collect())
    }

    fn renumbered(&mut self, subtree: &Subtree, new_ids: &BTreeMap<NodeId, NodeId>) -> Subtree {
        let old = subtree.nodes.values().flat_map(Node::properties);
        let properties = old.map(|old| (old.id, self.reserve_property_id()));
        let properties: BTreeMap<_, _> = properties.collect();
        // The check makes sure that every ID in the layers is one of theirs.
        let nodes = subtree.nodes.iter().map(|(id, node)| {
            let mut node = node.clone();
            if let Parent::Node(parent) = &mut node.parent
                && let Some(new) = new_ids.get(parent)
            {
                *parent = *new;
            }
            for child in &mut node.children {
                *child = new_ids[child];
            }
            // What was not copied, like the source of a pattern, keeps its ID.
            node.change_links(|id| new_ids.get(&id).copied().unwrap_or(id));
            node.change_property_ids(&properties);
            (new_ids[id], node)
        });
        Subtree {
            root: new_ids[&subtree.root],
            nodes: nodes.collect(),
        }
    }

    /// Adds a layer in front of the others in its parent. This is a shortcut for samples
    /// and tests. Returns `None` if the operation is refused.
    pub fn add_node(&mut self, node: Node) -> Option<NodeId> {
        let parent = node.parent;
        let index = self.children(parent)?.len();
        let id = self.reserve_id();
        let subtree = Subtree::single(id, node);
        self.apply(Op::Insert {
            subtree,
            parent,
            index,
        })
        .ok()?;
        Some(id)
    }

    pub(crate) fn take_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

/// See `Document::to_page`.
pub(crate) fn to_page(nodes: &BTreeMap<NodeId, Node>, mut parent: Parent) -> Affine {
    let mut transform = Affine::IDENTITY;
    while let Parent::Node(id) = parent
        && let Some(node) = nodes.get(&id)
    {
        transform = node.transform.to_affine(node.size) * transform;
        parent = node.parent;
    }
    transform
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Fill, Stroke};
    use kurbo::Rect;

    fn rectangle(parent: Parent) -> Node {
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        Node::rectangle(parent, "Rectangle", rect, Color::hex(0))
    }

    #[test]
    fn layers_are_listed_from_back_to_front() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let back = document.add_node(rectangle(Parent::Page(page))).unwrap();
        let front = document.add_node(rectangle(Parent::Page(page))).unwrap();
        let inside = document.add_node(rectangle(Parent::Node(back))).unwrap();
        assert_eq!(document.page(page).unwrap().children, [back, front]);
        assert_eq!(document.node(back).unwrap().children, [inside]);
    }

    #[test]
    fn colors_are_counted_inside_frames_and_only_on_one_page() {
        let mut document = Document::new();
        let [first, second] = ["Page 1", "Page 2"].map(|name| document.add_page(name));
        let [black, red, green] = [0, 0xFF0000, 0x00FF00].map(Color::hex);
        let mut add = |parent, fills: &[Color], stroke: Option<Color>| {
            let mut node = rectangle(parent);
            node.fills = fills.iter().map(|color| Fill::solid(*color)).collect();
            node.strokes = Vec::from_iter(stroke.map(|color| Stroke::solid(color, 1.0)));
            document.add_node(node).unwrap()
        };
        let outer = add(Parent::Page(first), &[black], Some(red));
        let inner = add(Parent::Node(outer), &[red, green], None);
        add(Parent::Node(inner), &[green, red], None);
        add(Parent::Page(second), &[black; 5], None);
        assert_eq!(document.colors(first), [red, green, black]);
    }

    #[test]
    fn a_missing_parent_changes_nothing() {
        let mut document = Document::new();
        document.add_page("Page 1");
        let before = document.clone();
        assert_eq!(document.add_node(rectangle(Parent::Page(PageId(99)))), None);
        assert_eq!(document.add_node(rectangle(Parent::Node(NodeId(99)))), None);
        assert_eq!(document, before);
    }

    #[test]
    fn a_copy_has_the_same_shape_and_new_ids() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let outer = document.add_node(rectangle(Parent::Page(page))).unwrap();
        let inner = document.add_node(rectangle(Parent::Node(outer))).unwrap();
        document.add_node(rectangle(Parent::Node(inner))).unwrap();
        let subtree = document.subtree(outer).unwrap();
        let copy = document.renumber(&subtree).unwrap();
        assert_eq!(copy.nodes.len(), 3);
        assert!(copy.nodes.keys().all(|id| document.node(*id).is_none()));
        // Inserting checks that parents and children inside the copy fit together.
        let insert = Op::Insert {
            subtree: copy,
            parent: Parent::Page(page),
            index: 1,
        };
        document.apply(insert).unwrap();
        assert_eq!(document.nodes.len(), 6);
    }

    #[test]
    fn every_id_is_new() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut ids = vec![page.0];
        for _ in 0..3 {
            ids.push(document.add_node(rectangle(Parent::Page(page))).unwrap().0);
            ids.push(document.add_page("Another page").0);
        }
        let count = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }
}
