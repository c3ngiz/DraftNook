//! Items of libraries that a file uses. The file has a copy of each, so it is complete
//! without the library. Copied layers lie on the page for removed components, where nobody
//! sees them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::id::{IdKind, Visit, is_shared};
use crate::{
    Collection, CollectionId, Document, FileId, ItemContent, ItemId, Library, Modes, NodeId, Op,
    OpError, Page, PageId, PageProp, Parent, StyleId, VariableValue,
};

/// What a file knows about libraries.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Libraries {
    /// Offered for this file, in this order.
    pub enabled: Vec<EnabledLibrary>,
    /// Where each copied item comes from.
    pub copies: BTreeMap<ItemId, Copy>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnabledLibrary {
    pub id: FileId,
    /// For when the library itself is missing.
    pub name: String,
    /// The last version whose changes were accepted or declined.
    pub reviewed: u32,
}

/// Like an entry in `Cargo.lock`: the exact state of the item that the file uses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Copy {
    pub library: FileId,
    /// See `Item::hash`.
    pub hash: String,
}

impl Libraries {
    pub(crate) fn is_empty(&self) -> bool {
        self.enabled.is_empty() && self.copies.is_empty()
    }
}

/// An ID together with what it stands for.
type Link = (IdKind, u64);

/// Everything that a visit finds.
fn links(visit_all: impl FnOnce(&mut Visit)) -> Vec<Link> {
    let mut links = vec![];
    visit_all(&mut |kind, id| links.push((kind, *id)));
    links
}

impl Op {
    fn links(&self) -> Vec<Link> {
        links(|visit| match self.clone() {
            Self::Set { mut prop, .. } => prop.visit_ids(visit),
            Self::Insert { mut subtree, .. } => {
                let nodes = subtree.nodes.values_mut();
                nodes.for_each(|node| node.visit_ids(visit));
            }
            Self::SetCollections(mut all) => all.iter_mut().for_each(|new| new.visit_ids(visit)),
            Self::SetStyles(mut all) => all.iter_mut().for_each(|new| new.visit_ids(visit)),
            Self::SetPage { prop, .. } => match prop {
                PageProp::Background(color) => {
                    if let Some(id) = color.variable {
                        visit(IdKind::Variable, &mut { id.0 });
                    }
                }
                PageProp::Mode(collection, _) => visit(IdKind::Collection, &mut { collection.0 }),
                _ => {}
            },
            _ => {}
        })
    }
}

impl ItemContent {
    fn links(&self) -> Vec<Link> {
        links(|visit| match self.clone() {
            Self::Component(mut subtree) => {
                let nodes = subtree.nodes.values_mut();
                nodes.for_each(|node| node.visit_ids(visit));
            }
            Self::Style(mut style) => style.visit_ids(visit),
            Self::Collection(mut collection) => collection.visit_ids(visit),
        })
    }
}

impl Document {
    pub fn libraries(&self) -> &Libraries {
        &self.libraries
    }

    /// The components that were copied from this library, one variant for each set.
    pub fn copied_components(&self, library: FileId) -> Vec<NodeId> {
        let copies = self.libraries.copies.iter();
        let ids = copies.filter(|(_, copy)| copy.library == library);
        let ids = ids.map(|(id, _)| NodeId(id.0));
        let components = ids.filter_map(|id| match self.node(id)?.component_set {
            Some(_) => self.variants(id).first().map(|(variant, _)| *variant),
            None => self.node(id)?.component.is_some().then_some(id),
        });
        components.collect()
    }

    /// The item that has to be copied to get this. `None` if it is not in this document,
    /// or if nothing depends on it.
    fn item_with(&self, (kind, id): Link) -> Option<ItemId> {
        let mut collections = self.collections.iter();
        match kind {
            IdKind::Layer => {
                self.node(NodeId(id))?;
                Some(ItemId(self.item_of(NodeId(id)).0))
            }
            IdKind::Style => self.style(StyleId(id)).map(|style| ItemId(style.id.0)),
            IdKind::Variable => {
                let found = collections.find(|collection| {
                    let mut variables = collection.variables.iter();
                    variables.any(|variable| variable.id.0 == id)
                });
                found.map(|collection| ItemId(collection.id.0))
            }
            IdKind::Collection => {
                let found = collections.find(|collection| collection.id == CollectionId(id));
                found.map(|collection| ItemId(collection.id.0))
            }
            IdKind::Other => None,
        }
    }

    /// The items of these libraries that a change needs and this document does not have,
    /// as operations that come before it.
    pub fn copies_for(&self, libraries: &[&Library], ops: &[Op]) -> Vec<Op> {
        let links = ops.iter().flat_map(Op::links);
        self.copy_all(libraries, links.collect())
    }

    /// The same for what is missing in the entire document.
    pub fn missing_copies(&self, libraries: &[&Library]) -> Vec<Op> {
        self.copy_all(libraries, self.used_links())
    }

    fn copy_all(&self, libraries: &[&Library], mut open: Vec<Link>) -> Vec<Op> {
        let mut found = BTreeSet::new();
        let mut contents = vec![];
        while let Some(link) = open.pop() {
            if !is_shared(link.1) || self.item_with(link).is_some() {
                continue;
            }
            let mut sources = libraries.iter();
            let source = sources.find_map(|all| Some((all, all.document.item_with(link)?)));
            if let Some((library, id)) = source
                && found.insert(id)
                && let Some(content) = library.document.item(id)
            {
                open.extend(content.links());
                contents.push((id, content, library.copy(id)));
            }
        }
        self.take_items(contents)
    }

    /// Operations that add these items, or replace those that are here already.
    pub fn take_items(&self, items: Vec<(ItemId, ItemContent, Option<Copy>)>) -> Vec<Op> {
        if items.is_empty() {
            return vec![];
        }
        let inner = items.iter().filter_map(|(_, content, _)| match content {
            ItemContent::Component(subtree) => Some(subtree),
            _ => None,
        });
        let inner = inner.flat_map(|all| all.ids().filter(|id| *id != all.root));
        let inner: BTreeSet<_> = inner.collect();
        let hidden = Parent::Page(PageId::REMOVED);
        let old_layers = self.children(hidden);
        let mut ops = vec![];
        let mut replaced = BTreeSet::new();
        let mut inserts = vec![];
        let mut styles = self.styles.clone();
        let mut collections = self.collections.clone();
        let mut libraries = self.libraries.clone();
        for (id, content, copy) in items {
            match content {
                // It comes with the one around it.
                ItemContent::Component(subtree) if inner.contains(&subtree.root) => {}
                ItemContent::Component(subtree) => {
                    // A component can have moved into another one or out of it.
                    let old = old_layers.unwrap_or_default().iter().filter(|old| {
                        let inside = self.with_descendants(**old);
                        inside.iter().any(|id| subtree.nodes.contains_key(id))
                    });
                    replaced.extend(old.copied());
                    inserts.push(Op::Insert {
                        subtree,
                        parent: hidden,
                        index: 0,
                    });
                }
                ItemContent::Style(new) => match styles.iter_mut().find(|old| old.id == new.id) {
                    Some(old) => *old = new,
                    None => styles.push(new),
                },
                ItemContent::Collection(new) => {
                    match collections.iter_mut().find(|old| old.id == new.id) {
                        Some(old) => *old = new,
                        None => collections.push(new),
                    }
                }
            }
            match copy {
                Some(copy) => libraries.copies.insert(id, copy),
                None => libraries.copies.remove(&id),
            };
        }
        self.cut_aliases(&mut collections);
        if old_layers.is_none() && !inserts.is_empty() {
            let page = Page::new(PageId::REMOVED, "Removed components");
            let index = self.pages().len();
            ops.push(Op::InsertPage { page, index });
        }
        ops.extend(replaced.into_iter().map(|node| Op::Remove { node }));
        // Values first, because layers can already use them.
        ops.push(Op::SetCollections(collections));
        ops.push(Op::SetStyles(styles));
        ops.push(Op::SetLibraries(libraries));
        ops.extend(inserts);
        ops
    }

    /// If a variable is gone, those that point to it keep the value they have now.
    fn cut_aliases(&self, collections: &mut [Collection]) {
        let all = collections.iter().flat_map(|all| &all.variables);
        let kinds: BTreeMap<_, _> = all.map(|variable| (variable.id, variable.kind)).collect();
        for collection in collections {
            for variable in &mut collection.variables {
                for (mode, value) in &mut variable.values {
                    let is_lost = matches!(value, VariableValue::Alias(target)
                        if kinds.get(target) != Some(&variable.kind));
                    if is_lost {
                        let modes = Modes::from([(collection.id, *mode)]);
                        let old = self.variable_value(variable.id, &modes);
                        let old = old.filter(|old| old.kind() == Some(variable.kind));
                        *value = old.cloned().unwrap_or(variable.kind.default_value());
                    }
                }
            }
        }
    }

    /// What the visible layers and everything that belongs to this file use.
    fn used_links(&self) -> Vec<Link> {
        let visible = self.pages().iter().flat_map(|page| &page.children);
        let visible = visible.flat_map(|id| self.with_descendants(*id));
        links(|visit| {
            for mut node in visible.filter_map(|id| self.node(id).cloned()) {
                node.visit_ids(visit);
            }
            for page in self.pages() {
                let modes = page.modes.keys().map(|id| (IdKind::Collection, id.0));
                let background = page.background.variable.iter();
                let background = background.map(|id| (IdKind::Variable, id.0));
                for (kind, mut id) in modes.chain(background) {
                    visit(kind, &mut id);
                }
            }
            for mut style in self
                .styles
                .iter()
                .filter(|all| !is_shared(all.id.0))
                .cloned()
            {
                style.visit_ids(visit);
            }
            let own = self.collections.iter().filter(|all| !is_shared(all.id.0));
            for mut collection in own.cloned() {
                collection.visit_ids(visit);
            }
        })
    }

    /// Forgets deleted components and copied items that nothing uses any more.
    pub fn remove_unused_items(&mut self) {
        let mut used = BTreeSet::new();
        let mut open = self.used_links();
        while let Some(link) = open.pop() {
            if let Some(id) = self.item_with(link)
                && used.insert(id)
                && let Some(content) = self.item(id)
            {
                open.extend(content.links());
            }
        }
        let removed = self.children(Parent::Page(PageId::REMOVED));
        for id in removed.unwrap_or_default().to_vec() {
            // A deleted frame can contain a component that is still used.
            let inside = self.with_descendants(id);
            if !inside.iter().any(|id| used.contains(&ItemId(id.0))) {
                // It exists, so this always works.
                let _ = self.remove(id);
            }
        }
        self.pages
            .retain(|page| page.id != PageId::REMOVED || !page.children.is_empty());
        let is_needed = |id: u64| !is_shared(id) || used.contains(&ItemId(id));
        self.styles.retain(|style| is_needed(style.id.0));
        self.collections.retain(|all| is_needed(all.id.0));
        self.libraries.copies.retain(|id, _| used.contains(id));
    }

    pub(crate) fn check_libraries(&self, new: &Libraries) -> Result<(), OpError> {
        match new.copies.keys().all(|id| is_shared(id.0)) {
            true => Ok(()),
            false => Err(OpError::InvalidId),
        }
    }
}

impl Library {
    /// The entry for a copy of this item. The library can have it from another one.
    ///
    /// shortcut: a plain layer that is only the source of a pattern has no entry, so
    /// changes of it are not offered. Publish such layers as items once that matters.
    pub fn copy(&self, id: ItemId) -> Option<Copy> {
        let item = self.items.iter().find(|item| item.id == id);
        let own = item.map(|item| Copy {
            library: self.id,
            hash: item.hash.clone(),
        });
        own.or_else(|| self.document.libraries.copies.get(&id).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Color, Component, Fill, Instance, Item, Mode, Node, NodeKind, Prop, Variable, VariableKind,
    };
    use kurbo::Rect;

    const RECT: Rect = Rect::new(0.0, 0.0, 10.0, 10.0);

    /// Two components in the same color. The second one also shows the first one.
    fn library(color: Color) -> Library {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mode = document.reserve_mode_id();
        let brand = document.reserve_variable_id();
        let colors = Collection {
            id: document.reserve_collection_id(),
            name: "Colors".to_owned(),
            modes: vec![Mode {
                id: mode,
                name: "Light".to_owned(),
            }],
            variables: vec![Variable {
                id: brand,
                name: "brand".to_owned(),
                kind: VariableKind::Color,
                values: BTreeMap::from([(mode, VariableValue::Color(color))]),
            }],
        };
        document.apply(Op::SetCollections(vec![colors])).unwrap();
        let [icon, button] = ["Icon", "Button"].map(|name| {
            let mut node = Node::frame(page, name, RECT + kurbo::Vec2::new(50.0, 0.0));
            node.component = Some(Component::default());
            node.fills = vec![Fill::solid(Color {
                variable: Some(brand),
                ..Color::hex(0)
            })];
            document.add_node(node).unwrap()
        });
        let kind = NodeKind::Instance(Instance::new(icon));
        let inside = Node::shape(Parent::Node(button), "Icon", RECT, Color::hex(0), kind);
        document.add_node(inside).unwrap();
        publish(&document, FileId::random(), 1)
    }

    fn publish(document: &Document, id: FileId, version: u32) -> Library {
        let items = document.own_items().into_iter();
        let items = items.map(|(old, kind, name)| Item {
            id: id.item(old),
            kind,
            name: name.to_owned(),
            hash: version.to_string(),
        });
        Library {
            id,
            name: "Design".to_owned(),
            version,
            items: items.collect(),
            document: document.with_shared_ids(id),
        }
    }

    fn component(library: &Library, name: &str) -> NodeId {
        let item = library.items.iter().find(|item| item.name == name);
        NodeId(item.unwrap().id.0)
    }

    /// Adds an instance the way the editor does.
    fn place(document: &mut Document, libraries: &[&Library], component: NodeId) -> NodeId {
        let parent = Parent::Page(document.pages()[0].id);
        let kind = NodeKind::Instance(Instance::new(component));
        let root = document.reserve_id();
        let insert = Op::Insert {
            subtree: crate::Subtree::single(
                root,
                Node::shape(parent, "Use", RECT, Color::hex(0), kind),
            ),
            parent,
            index: 0,
        };
        let copies = document.copies_for(libraries, std::slice::from_ref(&insert));
        for op in copies.into_iter().chain([insert]) {
            document.apply(op).unwrap();
        }
        root
    }

    fn shown_color(document: &Document, instance: NodeId) -> [u8; 4] {
        document.resolved().node(instance).unwrap().colors()[0].to_bytes()
    }

    #[test]
    fn what_two_components_share_is_copied_once() {
        let library = library(Color::hex(0xFF0000));
        let [icon, button] = ["Icon", "Button"].map(|name| component(&library, name));
        let mut document = Document::new();
        document.add_page("Page 1");
        let user = place(&mut document, &[&library], button);
        // The icon came with the button.
        assert_eq!(document.nodes.len(), 4);
        assert_eq!(document.libraries.copies.len(), 3);
        place(&mut document, &[&library], icon);
        assert_eq!(document.nodes.len(), 5);
        assert_eq!(document.collections.len(), 1);
        assert_eq!(document.validate(), Ok(()));
        assert_eq!(document.pages().len(), 1);
        // The library is not needed for this.
        assert_eq!(shown_color(&document, user), [255, 0, 0, 255]);

        // Saving forgets what nothing uses any more.
        document.remove_unused_items();
        assert_eq!(document.nodes.len(), 5);
        document.apply(Op::Remove { node: user }).unwrap();
        document.remove_unused_items();
        assert_eq!(document.nodes.len(), 2);
        assert_eq!(document.libraries.copies.len(), 2);
    }

    #[test]
    fn a_new_version_replaces_the_copy() {
        let library = library(Color::hex(0xFF0000));
        let button = component(&library, "Button");
        let mut document = Document::new();
        document.add_page("Page 1");
        let user = place(&mut document, &[&library], button);
        // In this file, a variable of its own points to the one of the library.
        let mode = document.reserve_mode_id();
        let mut own = document.collections[0].clone();
        let target = own.variables[0].id;
        own.id = document.reserve_collection_id();
        own.modes[0].id = mode;
        own.variables[0].id = document.reserve_variable_id();
        own.variables[0].values = BTreeMap::from([(mode, VariableValue::Alias(target))]);
        let all = vec![document.collections[0].clone(), own];
        document.apply(Op::SetCollections(all)).unwrap();

        // The color has another name and value now, and the icon moved into the button.
        let mut new = library.document.clone();
        let icon = component(&library, "Icon");
        let values = &mut new.collections[0].variables[0].values;
        *values.values_mut().next().unwrap() = VariableValue::Color(Color::hex(0x00FF00));
        new.apply(Op::Move {
            node: icon,
            parent: Parent::Node(button),
            index: 0,
        })
        .unwrap();
        let set = Op::Set {
            node: button,
            prop: Prop::Name("Big button".to_owned()),
        };
        new.apply(set).unwrap();
        let take = |document: &Document, new: &Document| {
            let ids = document.libraries.copies.keys();
            let items = ids.map(|id| (*id, new.item(*id).unwrap(), library.copy(*id)));
            document.take_items(items.collect())
        };
        let before = document.clone();
        let mut undo = vec![];
        for op in take(&document, &new) {
            undo.push(document.apply(op).unwrap());
        }
        assert_eq!(document.validate(), Ok(()));
        assert_eq!(shown_color(&document, user), [0, 255, 0, 255]);
        assert_eq!(document.node(button).unwrap().name, "Big button");
        for op in undo.into_iter().rev() {
            document.apply(op).unwrap();
        }
        assert_eq!(document, before);

        // Without the variable, the own one keeps its color.
        new.collections[0].variables.clear();
        for op in take(&document, &new) {
            document.apply(op).unwrap();
        }
        let own = document.collections[1].variables[0].id;
        let value = document.variable_value(own, &Modes::new());
        assert_eq!(value, Some(&VariableValue::Color(Color::hex(0xFF0000))));
    }
}
