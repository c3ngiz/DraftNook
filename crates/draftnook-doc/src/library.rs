//! What a file offers to other files: its components, styles and collections of variables.

use kurbo::Point;
use serde::{Deserialize, Serialize};

use crate::id::is_shared;
use crate::{Collection, Document, FileId, NodeId, PageId, Parent, Style, Subtree};

/// The number of the layer, style or collection in the published document. These share one
/// counter in a file, so the number alone is clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ItemId(pub(crate) u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// Also a set with all of its variants.
    Component,
    Style,
    /// Variables are shared together, because all of them need a value for every mode.
    Collection,
}

/// One entry in the list of what a library contains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    pub name: String,
    /// Another one means that something has changed.
    pub hash: String,
}

/// A published state of a file. Later changes of the file are not in here, so nobody gets
/// unfinished work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub id: FileId,
    pub name: String,
    /// Counts up with every publishing.
    pub version: u32,
    pub items: Vec<Item>,
    /// With the IDs that all files use. Saved next to the list, not inside of it.
    #[serde(skip)]
    pub document: Document,
}

/// Everything that belongs to an item itself. What it uses are other items.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum ItemContent {
    Component(Subtree),
    Style(Style),
    Collection(Collection),
}

impl ItemContent {
    pub fn describe(&self) -> (ItemKind, String) {
        match self {
            Self::Component(subtree) => {
                let root = subtree.nodes.get(&subtree.root);
                let name = root.map(|node| node.name.clone());
                (ItemKind::Component, name.unwrap_or_default())
            }
            Self::Style(style) => (ItemKind::Style, style.name.clone()),
            Self::Collection(collection) => (ItemKind::Collection, collection.name.clone()),
        }
    }
}

impl Document {
    /// What this file can share. Items that come from another library are left out.
    pub fn own_items(&self) -> Vec<(ItemId, ItemKind, &str)> {
        let mut items: Vec<(ItemId, ItemKind, &str)> = vec![];
        for (_, component) in self.components() {
            let id = self.item_of(component);
            if let Some(node) = self.node(id)
                && !items.iter().any(|(other, ..)| other.0 == id.0)
            {
                items.push((ItemId(id.0), ItemKind::Component, &node.name));
            }
        }
        for style in &self.styles {
            items.push((ItemId(style.id.0), ItemKind::Style, &style.name));
        }
        for collection in &self.collections {
            let id = ItemId(collection.id.0);
            items.push((id, ItemKind::Collection, &collection.name));
        }
        items.retain(|(id, ..)| !is_shared(id.0));
        items
    }

    /// The layer that is copied to get this one: the outermost component or set around it.
    /// Without one, it is the layer itself.
    pub(crate) fn item_of(&self, layer: NodeId) -> NodeId {
        let mut found = layer;
        let mut next = Some(layer);
        while let Some(id) = next
            && let Some(node) = self.node(id)
        {
            if node.component.is_some() || node.component_set.is_some() {
                found = id;
            }
            next = match node.parent {
                Parent::Node(parent) => Some(parent),
                Parent::Page(_) => None,
            };
        }
        found
    }

    /// Where a component lies on its page does not belong to it.
    pub fn item(&self, id: ItemId) -> Option<ItemContent> {
        if let Some(mut subtree) = self.subtree(NodeId(id.0)) {
            let root = subtree.nodes.get_mut(&subtree.root)?;
            root.parent = Parent::Page(PageId::REMOVED);
            root.transform.position = Point::ZERO;
            return Some(ItemContent::Component(subtree));
        }
        if let Some(style) = self.styles.iter().find(|style| style.id.0 == id.0) {
            return Some(ItemContent::Style(style.clone()));
        }
        let mut collections = self.collections.iter();
        let collection = collections.find(|collection| collection.id.0 == id.0)?;
        Some(ItemContent::Collection(collection.clone()))
    }
}
