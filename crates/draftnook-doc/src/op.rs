//! Operations: the only way to change a document. Each one returns its opposite.

use std::collections::BTreeMap;
use std::fmt;
use std::mem;

use kurbo::Size;
use serde::{Deserialize, Serialize};

use crate::node::is_length;
use crate::validate::{MAX_DEPTH, check_tree};
use crate::{
    Annotation, AssetId, AutoLayout, BindTarget, BlendMode, Collection, CollectionId, Color,
    Component, Constraint, Device, Document, Effect, ExportSetting, Fill, Flow, GridPlacement,
    Interaction, LayoutGuide, Libraries, Limits, MaskMode, ModeId, Node, NodeId, NodeKind, Page,
    PageId, Parent, PropertyId, PropertyKind, PropertyValue, Ready, RulerLines, Scroll, Sizing,
    Stroke, Style, StyleId, StyleKind, Transform, VariableId, WhenScrolled,
};

/// A change of the document. There is no other way to change one, so undo, saving and
/// checks need to be right in one place only.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Insert {
        subtree: Subtree,
        parent: Parent,
        /// The place among the children of the parent. 0 is the back.
        index: usize,
    },
    Remove {
        node: NodeId,
    },
    Move {
        node: NodeId,
        parent: Parent,
        index: usize,
    },
    Set {
        node: NodeId,
        prop: Prop,
    },
    /// The new page must be empty. Its layers are inserted afterwards.
    InsertPage {
        page: Page,
        index: usize,
    },
    /// The page must be empty, and it cannot be the last one.
    RemovePage {
        page: PageId,
    },
    MovePage {
        page: PageId,
        index: usize,
    },
    SetPage {
        page: PageId,
        prop: PageProp,
    },
    /// Replaces all variables. There are few of them, so one operation is enough for
    /// adding, changing, sorting and deleting.
    SetCollections(Vec<Collection>),
    /// The same for all styles.
    SetStyles(Vec<Style>),
    SetLibraries(Libraries),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageProp {
    Name(String),
    Background(Color),
    /// `None` uses the first mode of the collection.
    Mode(CollectionId, Option<ModeId>),
    RulerLines(RulerLines),
    Flows(Vec<Flow>),
    Device(Device),
}

/// A property with its new value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Prop {
    Name(String),
    Transform(Transform),
    Size(Size),
    Fills(Vec<Fill>),
    Strokes(Vec<Stroke>),
    Effects(Vec<Effect>),
    Exports(Vec<ExportSetting>),
    Interactions(Vec<Interaction>),
    Scroll(Scroll),
    WhenScrolled(WhenScrolled),
    Annotations(Vec<Annotation>),
    Notes(String),
    Ready(Option<Ready>),
    Layout(Option<AutoLayout>),
    /// In the horizontal and the vertical direction.
    Sizing([Sizing; 2]),
    Limits([Limits; 2]),
    Guides(Vec<LayoutGuide>),
    RulerLines(RulerLines),
    Constraints([Constraint; 2]),
    Grid(Option<GridPlacement>),
    Absolute(bool),
    CornerRadii([f64; 4]),
    CornerSmoothing(f64),
    Kind(NodeKind),
    /// What a text layer says. `Kind` also contains it.
    Text(String),
    /// Another component for an instance.
    Swap(NodeId),
    Component(Option<Component>),
    ComponentSet(Option<Component>),
    /// Connects a layer of a component to a property, or separates them.
    Link(PropertyKind, Option<PropertyId>),
    /// The value of a property in an instance. Only an override can contain it.
    Value(PropertyId, PropertyValue),
    Opacity(f64),
    Blend(Option<BlendMode>),
    Mask(Option<MaskMode>),
    Visible(bool),
    Locked(bool),
    /// Connects a property to a variable, or separates them.
    Binding(BindTarget, Option<VariableId>),
    /// Uses a style, or none.
    Style(StyleKind, Option<StyleId>),
    /// `None` uses that of the parent.
    Mode(CollectionId, Option<ModeId>),
}

/// A layer together with everything inside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subtree {
    pub root: NodeId,
    pub nodes: BTreeMap<NodeId, Node>,
}

impl Subtree {
    pub fn single(id: NodeId, node: Node) -> Self {
        Self {
            root: id,
            nodes: BTreeMap::from([(id, node)]),
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = NodeId> {
        self.nodes.keys().copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpError {
    MissingNode,
    MissingParent,
    MissingPage,
    PageNotEmpty,
    LastPage,
    IndexTooLarge,
    /// The ID is taken, or it was not reserved with `Document::reserve_id`.
    InvalidId,
    /// The parents and children inside a new subtree do not fit together.
    BrokenSubtree,
    TooDeep,
    MoveIntoItself,
    /// A component would show itself, over and over.
    ContainsItself,
    /// Sections lie on a page or in another section.
    MisplacedSection,
    /// This layer or property belongs to another kind of document.
    WrongDocument,
    /// The image was not added to the document, or its content does not fit its name.
    MissingAsset,
    /// Another variable in the collection has this name, or it is empty.
    NameTaken,
    /// Items of a library can only be changed in the library.
    FromLibrary,
    /// A value is missing or does not fit the kind of the variable.
    InvalidVariable,
    /// A number is too large, not a number, or negative where that makes no sense.
    InvalidNumber,
}

impl OpError {
    /// True if someone can ask for this change, and it just does not happen. Everything
    /// else is a mistake in the code that created the operation.
    pub fn is_limit(self) -> bool {
        matches!(
            self,
            Self::TooDeep
                | Self::ContainsItself
                | Self::MisplacedSection
                | Self::WrongDocument
                | Self::NameTaken
                | Self::FromLibrary
                | Self::InvalidNumber
        )
    }
}

impl fmt::Display for OpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MissingNode => "the layer does not exist",
            Self::MissingParent => "the parent does not exist",
            Self::MissingPage => "the page does not exist",
            Self::PageNotEmpty => "the page still has layers",
            Self::LastPage => "a document needs at least one page",
            Self::IndexTooLarge => "the position in the parent does not exist",
            Self::InvalidId => "the ID of a new layer is not usable",
            Self::BrokenSubtree => "the new layers do not fit together",
            Self::TooDeep => "too many layers are nested inside each other",
            Self::MoveIntoItself => "a layer cannot be moved into itself",
            Self::ContainsItself => "a component or variable cannot contain itself",
            Self::MisplacedSection => "a section must lie on the page or in another section",
            Self::WrongDocument => "this does not exist in this kind of document",
            Self::MissingAsset => "an image is missing",
            Self::NameTaken => "the name of a variable is taken or empty",
            Self::FromLibrary => "this comes from a library and can only be changed there",
            Self::InvalidVariable => "a value of a variable is not usable",
            Self::InvalidNumber => "a number is not usable",
        })
    }
}

impl std::error::Error for OpError {}

impl Document {
    /// Applies the operation and returns the one that undoes it. If the operation is not
    /// possible, nothing changes.
    pub fn apply(&mut self, op: Op) -> Result<Op, OpError> {
        match op {
            Op::Insert {
                subtree,
                parent,
                index,
            } => self.insert(subtree, parent, index),
            Op::Remove { node } => self.remove(node),
            Op::Move {
                node,
                parent,
                index,
            } => self.move_node(node, parent, index),
            Op::Set { node, prop } => self.set(node, prop),
            Op::InsertPage { page, index } => self.insert_page(page, index),
            Op::RemovePage { page } => {
                let index = self.page_index(page)?;
                if !self.pages[index].children.is_empty() {
                    return Err(OpError::PageNotEmpty);
                }
                if self.pages().len() == 1 && page != PageId::REMOVED {
                    return Err(OpError::LastPage);
                }
                let page = self.pages.remove(index);
                Ok(Op::InsertPage { page, index })
            }
            Op::MovePage { page, index } => {
                let old = self.page_index(page)?;
                if index >= self.pages().len() || page == PageId::REMOVED {
                    return Err(OpError::IndexTooLarge);
                }
                let moved = self.pages.remove(old);
                self.pages.insert(index, moved);
                Ok(Op::MovePage { page, index: old })
            }
            Op::SetPage { page, prop } => {
                prop.check()?;
                let index = self.page_index(page)?;
                let prop = prop.swap(&mut self.pages[index]);
                Ok(Op::SetPage { page, prop })
            }
            Op::SetCollections(new) => {
                self.check_collections(&new)?;
                let old = mem::replace(&mut self.collections, new);
                Ok(Op::SetCollections(old))
            }
            Op::SetStyles(new) => {
                self.check_styles(&new)?;
                let old = mem::replace(&mut self.styles, new);
                Ok(Op::SetStyles(old))
            }
            Op::SetLibraries(new) => {
                self.check_libraries(&new)?;
                let old = mem::replace(&mut self.libraries, new);
                Ok(Op::SetLibraries(old))
            }
        }
    }

    fn set(&mut self, node: NodeId, prop: Prop) -> Result<Op, OpError> {
        prop.check()?;
        self.check_prop_belongs(&prop)?;
        self.check_assets(prop.assets().into_iter())?;
        if let Prop::Kind(kind) = &prop {
            self.check_new_kind(node, kind)?;
        }
        let target = self.nodes.get_mut(&node).ok_or(OpError::MissingNode)?;
        let is_instance = matches!(
            prop,
            Prop::Swap(_)
                | Prop::Kind(NodeKind::Instance(_))
                | Prop::Component(_)
                | Prop::ComponentSet(_)
                | Prop::Link(..)
        );
        let old = prop.swap(target);
        let undo = Op::Set { node, prop: old };
        if is_instance {
            let inner: Vec<_> = self.contents(node).collect();
            return self.refuse_loop(node, inner, undo);
        }
        Ok(undo)
    }

    fn insert_page(&mut self, page: Page, index: usize) -> Result<Op, OpError> {
        let is_last = page.id == PageId::REMOVED;
        let last = if is_last {
            self.pages.len()
        } else {
            self.pages().len()
        };
        if index > last || (is_last && index < last) {
            return Err(OpError::IndexTooLarge);
        }
        if !self.is_reserved_page_id(page.id) || self.page(page.id).is_some() {
            return Err(OpError::InvalidId);
        }
        if !page.children.is_empty() {
            return Err(OpError::PageNotEmpty);
        }
        PageProp::Background(page.background).check()?;
        PageProp::RulerLines(page.ruler_lines.clone()).check()?;
        let id = page.id;
        self.pages.insert(index, page);
        Ok(Op::RemovePage { page: id })
    }

    fn check_new_kind(&self, id: NodeId, kind: &NodeKind) -> Result<(), OpError> {
        let node = self.nodes.get(&id).ok_or(OpError::MissingNode)?;
        self.check_section(kind, node.parent)?;
        let mut children = node.children.iter().filter_map(|id| self.nodes.get(id));
        let has_section = children.any(|child| child.kind == NodeKind::Section);
        match has_section && *kind != NodeKind::Section {
            true => Err(OpError::MisplacedSection),
            false => Ok(()),
        }
    }

    /// Whether a layer of this kind may lie in this parent.
    fn check_section(&self, kind: &NodeKind, parent: Parent) -> Result<(), OpError> {
        if let Parent::Node(parent) = parent
            && *kind == NodeKind::Section
            && let Some(parent) = self.nodes.get(&parent)
            && parent.kind != NodeKind::Section
        {
            return Err(OpError::MisplacedSection);
        }
        Ok(())
    }

    /// How many layers are around the content of this parent, itself included.
    pub(crate) fn depth(&self, mut parent: Parent) -> usize {
        let mut depth = 0;
        while let Parent::Node(id) = parent
            && let Some(node) = self.nodes.get(&id)
        {
            depth += 1;
            parent = node.parent;
        }
        depth
    }

    fn page_index(&self, page: PageId) -> Result<usize, OpError> {
        let index = self.pages.iter().position(|other| other.id == page);
        index.ok_or(OpError::MissingPage)
    }

    fn insert(&mut self, subtree: Subtree, parent: Parent, index: usize) -> Result<Op, OpError> {
        self.check_subtree(&subtree, parent)?;
        let siblings = self.children_mut(parent).ok_or(OpError::MissingParent)?;
        if index > siblings.len() {
            return Err(OpError::IndexTooLarge);
        }
        let Subtree { root, mut nodes } = subtree;
        siblings.insert(index, root);
        if let Some(node) = nodes.get_mut(&root) {
            node.parent = parent;
        }
        self.nodes.append(&mut nodes);
        self.refuse_loop_in(parent, root, Op::Remove { node: root })
    }

    fn refuse_loop_in(&mut self, parent: Parent, node: NodeId, undo: Op) -> Result<Op, OpError> {
        match parent {
            Parent::Node(parent) => self.refuse_loop(parent, [node], undo),
            Parent::Page(_) => Ok(undo),
        }
    }

    fn check_subtree(&self, subtree: &Subtree, parent: Parent) -> Result<(), OpError> {
        let is_free = |id: &NodeId| self.is_reserved(*id) && !self.nodes.contains_key(id);
        if !subtree.nodes.keys().all(is_free) {
            return Err(OpError::InvalidId);
        }
        self.check_assets(subtree.nodes.values().flat_map(Node::assets))?;
        for node in subtree.nodes.values() {
            self.check_belongs(node)?;
        }
        if let Some(root) = subtree.nodes.get(&subtree.root) {
            self.check_section(&root.kind, parent)?;
        }
        check_tree(&subtree.nodes, vec![subtree.root], self.depth(parent))
    }

    pub(crate) fn remove(&mut self, node: NodeId) -> Result<Op, OpError> {
        let (parent, index) = self.place(node).ok_or(OpError::MissingNode)?;
        let mut nodes = BTreeMap::new();
        for id in self.with_descendants(node) {
            if let Some(node) = self.nodes.remove(&id) {
                nodes.insert(id, node);
            }
        }
        if let Some(siblings) = self.children_mut(parent) {
            siblings.remove(index);
        }
        Ok(Op::Insert {
            subtree: Subtree { root: node, nodes },
            parent,
            index,
        })
    }

    /// `index` counts without the moved layer.
    fn move_node(&mut self, node: NodeId, parent: Parent, index: usize) -> Result<Op, OpError> {
        let (old_parent, old_index) = self.place(node).ok_or(OpError::MissingNode)?;
        let inside = self.with_descendants(node);
        if parent.node().is_some_and(|parent| inside.contains(&parent)) {
            return Err(OpError::MoveIntoItself);
        }
        let deepest = inside
            .into_iter()
            .map(|id| self.depth(Parent::Node(id)))
            .max();
        let levels = deepest.unwrap_or(0) - self.depth(old_parent);
        if self.depth(parent) + levels > MAX_DEPTH {
            return Err(OpError::TooDeep);
        }
        if let Some(node) = self.nodes.get(&node) {
            self.check_section(&node.kind, parent)?;
        }
        let siblings = self.children(parent).ok_or(OpError::MissingParent)?;
        let others = siblings.len() - usize::from(parent == old_parent);
        if index > others {
            return Err(OpError::IndexTooLarge);
        }
        if let Some(siblings) = self.children_mut(old_parent) {
            siblings.remove(old_index);
        }
        if let Some(siblings) = self.children_mut(parent) {
            siblings.insert(index, node);
        }
        if let Some(node) = self.nodes.get_mut(&node) {
            node.parent = parent;
        }
        let undo = Op::Move {
            node,
            parent: old_parent,
            index: old_index,
        };
        self.refuse_loop_in(parent, node, undo)
    }
}

/// Returns the old one.
fn swap_entry<K: Ord, V>(map: &mut BTreeMap<K, V>, key: K, new: Option<V>) -> Option<V> {
    match new {
        Some(new) => map.insert(key, new),
        None => map.remove(&key),
    }
}

impl PageProp {
    fn swap(self, page: &mut Page) -> Self {
        match self {
            Self::Name(new) => Self::Name(mem::replace(&mut page.name, new)),
            Self::Background(new) => Self::Background(mem::replace(&mut page.background, new)),
            Self::RulerLines(new) => Self::RulerLines(mem::replace(&mut page.ruler_lines, new)),
            Self::Flows(new) => Self::Flows(mem::replace(&mut page.flows, new)),
            Self::Device(new) => Self::Device(mem::replace(&mut page.device, new)),
            Self::Mode(collection, new) => {
                Self::Mode(collection, swap_entry(&mut page.modes, collection, new))
            }
        }
    }

    fn check(&self) -> Result<(), OpError> {
        match self {
            Self::Background(color) if !color.is_finite() => Err(OpError::InvalidNumber),
            Self::RulerLines(lines) if !are_lines(lines) => Err(OpError::InvalidNumber),
            _ => Ok(()),
        }
    }
}

fn are_lines(lines: &RulerLines) -> bool {
    lines.iter().flatten().all(|at| is_length(at.abs()))
}

impl Prop {
    /// Puts the value into the layer and returns the old one.
    pub(crate) fn swap(self, node: &mut Node) -> Self {
        match self {
            Self::Name(new) => Self::Name(mem::replace(&mut node.name, new)),
            Self::Transform(new) => Self::Transform(mem::replace(&mut node.transform, new)),
            Self::Size(new) => Self::Size(mem::replace(&mut node.size, new)),
            Self::Fills(new) => Self::Fills(mem::replace(&mut node.fills, new)),
            Self::Strokes(new) => Self::Strokes(mem::replace(&mut node.strokes, new)),
            Self::Effects(new) => Self::Effects(mem::replace(&mut node.effects, new)),
            Self::RulerLines(new) => Self::RulerLines(mem::replace(&mut node.ruler_lines, new)),
            Self::Guides(new) => Self::Guides(mem::replace(&mut node.guides, new)),
            Self::Limits(new) => Self::Limits(mem::replace(&mut node.limits, new)),
            Self::Grid(new) => Self::Grid(mem::replace(&mut node.grid, new)),
            Self::Constraints(new) => Self::Constraints(mem::replace(&mut node.constraints, new)),
            Self::Absolute(new) => Self::Absolute(mem::replace(&mut node.absolute, new)),
            Self::Sizing(new) => Self::Sizing(mem::replace(&mut node.sizing, new)),
            Self::Layout(new) => Self::Layout(mem::replace(&mut node.layout, new)),
            Self::Exports(new) => Self::Exports(mem::replace(&mut node.exports, new)),
            Self::Interactions(new) => {
                Self::Interactions(mem::replace(&mut node.interactions, new))
            }
            Self::Scroll(new) => Self::Scroll(mem::replace(&mut node.scroll, new)),
            Self::WhenScrolled(new) => {
                Self::WhenScrolled(mem::replace(&mut node.when_scrolled, new))
            }
            Self::Annotations(new) => Self::Annotations(mem::replace(&mut node.annotations, new)),
            Self::Notes(new) => Self::Notes(mem::replace(&mut node.notes, new)),
            Self::Ready(new) => Self::Ready(mem::replace(&mut node.ready, new)),
            Self::CornerRadii(new) => Self::CornerRadii(mem::replace(&mut node.corner_radii, new)),
            Self::CornerSmoothing(new) => {
                Self::CornerSmoothing(mem::replace(&mut node.corner_smoothing, new))
            }
            Self::Kind(new) => Self::Kind(mem::replace(&mut node.kind, new)),
            Self::Text(new) => match &mut node.kind {
                NodeKind::Text(content) => Self::Text(mem::replace(&mut content.text, new)),
                _ => Self::Text(new),
            },
            Self::Swap(new) => match &mut node.kind {
                NodeKind::Instance(instance) => {
                    Self::Swap(mem::replace(&mut instance.component, new))
                }
                _ => Self::Swap(new),
            },
            Self::Component(new) => Self::Component(mem::replace(&mut node.component, new)),
            Self::ComponentSet(new) => {
                Self::ComponentSet(mem::replace(&mut node.component_set, new))
            }
            Self::Link(kind, new) => Self::Link(kind, swap_entry(&mut node.links, kind, new)),
            Self::Value(..) => self,
            Self::Opacity(new) => Self::Opacity(mem::replace(&mut node.opacity, new)),
            Self::Blend(new) => Self::Blend(mem::replace(&mut node.blend, new)),
            Self::Mask(new) => Self::Mask(mem::replace(&mut node.mask, new)),
            Self::Visible(new) => Self::Visible(mem::replace(&mut node.visible, new)),
            Self::Locked(new) => Self::Locked(mem::replace(&mut node.locked, new)),
            Self::Binding(target, new) => {
                Self::Binding(target, swap_entry(&mut node.bindings, target, new))
            }
            Self::Style(kind, new) => Self::Style(kind, swap_entry(&mut node.styles, kind, new)),
            Self::Mode(collection, new) => {
                Self::Mode(collection, swap_entry(&mut node.modes, collection, new))
            }
        }
    }

    pub(crate) fn assets(&self) -> Vec<AssetId> {
        match self {
            Self::Fills(fills) => fills.iter().filter_map(Fill::asset).collect(),
            Self::Strokes(strokes) => {
                let fills = strokes.iter().map(|stroke| &stroke.fill);
                fills.filter_map(Fill::asset).collect()
            }
            Self::Kind(NodeKind::Instance(instance)) => {
                let changes = instance.overrides.iter();
                changes.flat_map(|change| change.prop.assets()).collect()
            }
            _ => vec![],
        }
    }

    pub(crate) fn replace_assets(&mut self, map: &BTreeMap<AssetId, AssetId>) {
        match self {
            Self::Fills(fills) => {
                for fill in fills {
                    fill.replace_asset(map);
                }
            }
            Self::Strokes(strokes) => {
                for stroke in strokes {
                    stroke.fill.replace_asset(map);
                }
            }
            Self::Kind(NodeKind::Instance(instance)) => {
                for change in &mut instance.overrides {
                    change.prop.replace_assets(map);
                }
            }
            _ => {}
        }
    }

    /// Whether a layer could have this value. `Document::apply` checks it as well.
    pub fn check(&self) -> Result<(), OpError> {
        let valid = match self {
            Self::Absolute(_)
            | Self::Constraints(_)
            | Self::Text(_)
            | Self::Swap(_)
            | Self::Component(_)
            | Self::ComponentSet(_)
            | Self::Link(..)
            | Self::Value(..)
            | Self::Sizing(_)
            | Self::Name(_)
            | Self::Blend(_)
            | Self::Mask(_)
            | Self::Visible(_)
            | Self::Locked(_)
            | Self::Binding(..)
            | Self::Style(..)
            | Self::Mode(..)
            | Self::Annotations(_)
            | Self::Notes(_)
            | Self::Ready(_)
            | Self::Scroll(_)
            | Self::WhenScrolled(_) => true,
            Self::Transform(transform) => transform.is_valid(),
            Self::Size(size) => is_length(size.width) && is_length(size.height),
            Self::Fills(fills) => fills.iter().all(Fill::is_valid),
            Self::Strokes(strokes) => strokes.iter().all(Stroke::is_valid),
            Self::Effects(effects) => effects.iter().all(Effect::is_valid),
            Self::RulerLines(lines) => are_lines(lines),
            Self::Guides(guides) => guides.iter().all(LayoutGuide::is_valid),
            Self::Grid(place) => place.is_none_or(|place| place.is_valid()),
            Self::Limits(limits) => limits.iter().all(|limits| limits.is_valid()),
            Self::Layout(layout) => layout.as_ref().is_none_or(AutoLayout::is_valid),
            Self::Interactions(list) => list.iter().all(Interaction::is_valid),
            Self::Exports(exports) => exports.iter().all(ExportSetting::is_valid),
            Self::Kind(kind) => kind.is_valid(),
            Self::Opacity(share) | Self::CornerSmoothing(share) => (0.0..=1.0).contains(share),
            Self::CornerRadii(radii) => radii.iter().copied().all(is_length),
        };
        if valid {
            Ok(())
        } else {
            Err(OpError::InvalidNumber)
        }
    }
}

impl Node {
    /// Checks everything that `Prop::check` checks for single properties.
    pub(crate) fn check(&self) -> Result<(), OpError> {
        Prop::Kind(self.kind.clone()).check()?;
        Prop::Opacity(self.opacity).check()?;
        Prop::Transform(self.transform).check()?;
        Prop::Size(self.size).check()?;
        Prop::Fills(self.fills.clone()).check()?;
        Prop::Strokes(self.strokes.clone()).check()?;
        Prop::Effects(self.effects.clone()).check()?;
        Prop::Exports(self.exports.clone()).check()?;
        Prop::Interactions(self.interactions.clone()).check()?;
        Prop::Layout(self.layout.clone()).check()?;
        Prop::Limits(self.limits).check()?;
        Prop::Grid(self.grid).check()?;
        Prop::Guides(self.guides.clone()).check()?;
        Prop::RulerLines(self.ruler_lines.clone()).check()?;
        Prop::CornerSmoothing(self.corner_smoothing).check()?;
        Prop::CornerRadii(self.corner_radii).check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, sample};
    use kurbo::{Point, Rect};

    /// Page 1 with the layers a and b. The layer c is inside a.
    fn example() -> (Document, Parent, [NodeId; 3]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut add = |parent, name| document.add_node(rectangle(parent, name)).unwrap();
        let a = add(page, "a");
        let b = add(page, "b");
        let c = add(Parent::Node(a), "c");
        (document, page, [a, b, c])
    }

    fn rectangle(parent: Parent, name: &str) -> Node {
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        Node::rectangle(parent, name, rect, Color::hex(0))
    }

    #[test]
    fn a_section_inside_a_frame_is_refused() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = kurbo::Rect::new(0.0, 0.0, 10.0, 10.0);
        let section = |parent| Node::new(parent, "Section", rect, NodeKind::Section);
        let frame = document.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let outer = document.add_node(section(page)).unwrap();
        let inner = document.add_node(section(Parent::Node(outer))).unwrap();
        let before = document.clone();
        let refused = Err(OpError::MisplacedSection);

        let id = document.reserve_id();
        let insert = Op::Insert {
            subtree: Subtree::single(id, section(page)),
            parent: Parent::Node(frame),
            index: 0,
        };
        assert_eq!(document.apply(insert), refused);
        for node in [outer, inner] {
            let parent = Parent::Node(frame);
            let op = Op::Move {
                node,
                parent,
                index: 0,
            };
            assert_eq!(document.apply(op), refused);
        }
        // The outer section cannot become a frame around the inner one either.
        let prop = Prop::Kind(NodeKind::Frame { clip: true });
        assert_eq!(document.apply(Op::Set { node: outer, prop }), refused);
        assert_eq!(document.pages(), before.pages());
        assert!(document.node(outer) == before.node(outer));
    }

    #[test]
    fn every_operation_can_be_undone() {
        let (mut document, page, [a, b, c]) = example();
        let new = document.reserve_id();
        let second = document.add_page("Page 2");
        let third = document.reserve_page_id();
        let set_page = |prop| Op::SetPage { page: second, prop };
        let node = rectangle(Parent::Node(b), "new");
        let set = |prop| Op::Set { node: c, prop };
        let ops = [
            Op::Insert {
                subtree: Subtree::single(new, node),
                parent: Parent::Node(b),
                index: 0,
            },
            Op::Remove { node: a },
            Op::Move {
                node: a,
                parent: page,
                index: 1,
            },
            Op::Move {
                node: c,
                parent: page,
                index: 0,
            },
            set(Prop::Name("other".to_owned())),
            set(Prop::Transform(Transform::at(Point::new(5.0, 6.0)))),
            set(Prop::Size(Size::new(1.0, 2.0))),
            set(Prop::Fills(vec![])),
            set(Prop::Strokes(vec![Stroke::solid(Color::hex(0), 2.0)])),
            set(Prop::CornerRadii([1.0, 2.0, 3.0, 4.0])),
            set(Prop::CornerSmoothing(0.6)),
            set(Prop::Kind(NodeKind::FULL_ELLIPSE)),
            set(Prop::Opacity(0.5)),
            set(Prop::Blend(Some(BlendMode::Multiply))),
            set(Prop::Mask(Some(MaskMode::Outline))),
            set(Prop::Exports(vec![ExportSetting::new(2.0)])),
            set(Prop::Annotations(vec![Annotation::default()])),
            set(Prop::Notes("Say hello".to_owned())),
            set(Prop::Interactions(vec![Interaction {
                trigger: crate::Trigger::Click,
                actions: vec![crate::Action::Back],
            }])),
            set(Prop::Scroll(Scroll::Vertical)),
            set(Prop::WhenScrolled(WhenScrolled::Fixed)),
            set(Prop::Ready(Some(Ready {
                since: 1,
                fingerprint: "a".to_owned(),
            }))),
            set(Prop::Layout(Some(AutoLayout::new(Direction::Row)))),
            set(Prop::Sizing([Sizing::Hug, Sizing::Fixed])),
            set(Prop::Limits(
                [Limits {
                    min: Some(1.0),
                    max: None,
                }; 2],
            )),
            set(Prop::Absolute(true)),
            set(Prop::Constraints([Constraint::Both; 2])),
            set(Prop::Grid(Some(GridPlacement {
                column: 1,
                row: 2,
                column_span: 1,
                row_span: 3,
            }))),
            set(Prop::Guides(vec![LayoutGuide::NEW])),
            set(Prop::RulerLines([vec![5.0], vec![]])),
            set(Prop::Visible(false)),
            set(Prop::Locked(true)),
            set(Prop::Component(Some(Component::default()))),
            set(Prop::Kind(NodeKind::Instance(crate::Instance::new(b)))),
            Op::InsertPage {
                page: Page::new(third, "Page 3"),
                index: 1,
            },
            Op::RemovePage { page: second },
            Op::MovePage {
                page: second,
                index: 0,
            },
            set_page(PageProp::Name("other".to_owned())),
            set_page(PageProp::Background(Color::hex(0))),
            set_page(PageProp::RulerLines([vec![], vec![-5.0]])),
            set_page(PageProp::Device(Device::Phone)),
            set_page(PageProp::Flows(vec![Flow {
                name: "Start".to_owned(),
                start: a,
            }])),
        ];
        let before = document.clone();
        for op in ops {
            let reverse = document.apply(op.clone()).unwrap();
            assert_ne!(document, before, "{op:?} did nothing");
            assert_eq!(document.apply(reverse), Ok(op));
            assert_eq!(document, before);
        }
    }

    #[test]
    fn nesting_has_a_limit() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut parent = page;
        while let Some(node) = document.add_node(rectangle(parent, "inside")) {
            parent = Parent::Node(node);
        }
        assert_eq!(document.nodes.len(), MAX_DEPTH);
        let outer = document.add_node(rectangle(page, "outer")).unwrap();
        let node = document.pages()[0].children[0];
        let result = document.apply(Op::Move {
            node,
            parent: Parent::Node(outer),
            index: 0,
        });
        assert_eq!(result, Err(OpError::TooDeep));
    }

    #[test]
    fn the_last_page_stays() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let result = document.apply(Op::RemovePage { page });
        assert_eq!(result, Err(OpError::LastPage));
    }

    #[test]
    fn impossible_operations_change_nothing() {
        let (mut document, page, [a, b, c]) = example();
        let reserved = document.reserve_id();
        let gone = document.add_node(rectangle(page, "gone")).unwrap();
        document.apply(Op::Remove { node: gone }).unwrap();
        let insert = |id, node, parent, index| Op::Insert {
            subtree: Subtree::single(id, node),
            parent,
            index,
        };
        let good = rectangle(page, "new");
        let mut with_missing_child = good.clone();
        with_missing_child.children = vec![b];
        let mut flat = good.clone();
        flat.kind = NodeKind::Polygon { points: 2 };
        let mut endless = good.clone();
        endless.size.width = f64::INFINITY;
        let set = |node, prop| Op::Set { node, prop };
        let move_to = |node, parent, index| Op::Move {
            node,
            parent,
            index,
        };
        let foreign = sample::cards(100);
        let unknown = *foreign.pages()[0].children.last().unwrap();

        use OpError::*;
        let cases = [
            (insert(a, good.clone(), page, 0), InvalidId),
            (insert(unknown, good.clone(), page, 0), InvalidId),
            (insert(reserved, good.clone(), page, 3), IndexTooLarge),
            (insert(reserved, good, Parent::Node(gone), 0), MissingParent),
            (insert(reserved, with_missing_child, page, 0), BrokenSubtree),
            (insert(reserved, endless, page, 0), InvalidNumber),
            (insert(reserved, flat, page, 0), InvalidNumber),
            (Op::Remove { node: gone }, MissingNode),
            (
                Op::RemovePage {
                    page: document.pages()[0].id,
                },
                PageNotEmpty,
            ),
            (move_to(a, Parent::Node(c), 0), MoveIntoItself),
            (move_to(a, Parent::Node(a), 0), MoveIntoItself),
            (move_to(a, page, 2), IndexTooLarge),
            (move_to(gone, page, 0), MissingNode),
            (set(gone, Prop::Fills(vec![])), MissingNode),
            (set(a, Prop::Size(Size::new(-1.0, 1.0))), InvalidNumber),
            (set(a, Prop::CornerRadii([f64::NAN; 4])), InvalidNumber),
        ];
        let before = document.clone();
        for (op, error) in cases {
            assert_eq!(document.apply(op.clone()), Err(error), "{op:?}");
            assert_eq!(document, before, "{op:?} changed something");
        }
    }
}
