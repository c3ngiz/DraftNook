use std::collections::{BTreeMap, BTreeSet};

use crate::{Document, Node, NodeId, NodeKind, OpError, PageId, Parent};

/// Drawing calls itself once for each level, and the memory for calls is limited.
pub(crate) const MAX_DEPTH: usize = 100;

impl Document {
    /// Checks what operations normally guarantee. Files need this once after reading, so
    /// the rest of the program can rely on it.
    pub fn validate(&self) -> Result<(), OpError> {
        let mut pages = BTreeSet::new();
        for page in &self.pages {
            let is_misplaced = page.id == PageId::REMOVED && pages.len() + 1 < self.pages.len();
            if is_misplaced || !pages.insert(page.id) || !self.is_reserved_page_id(page.id) {
                return Err(OpError::InvalidId);
            }
            if !page.background.is_finite() {
                return Err(OpError::InvalidNumber);
            }
        }
        if !self.nodes.keys().all(|id| self.is_reserved(*id)) {
            return Err(OpError::InvalidId);
        }
        let mut properties = self.nodes.values().flat_map(Node::properties);
        if !properties.all(|property| self.is_reserved_number(property.id.0)) {
            return Err(OpError::InvalidId);
        }
        self.check_assets(self.used_assets().into_iter())?;
        self.check_collections(&self.collections)?;
        self.check_styles(&self.styles)?;
        self.check_libraries(&self.libraries)?;
        let mut roots = vec![];
        for page in &self.pages {
            for id in &page.children {
                let node = self.nodes.get(id).ok_or(OpError::MissingNode)?;
                if node.parent != Parent::Page(page.id) {
                    return Err(OpError::BrokenSubtree);
                }
                roots.push(*id);
            }
        }
        check_tree(&self.nodes, roots, 0)?;
        for node in self.nodes.values() {
            self.check_belongs(node)?;
        }
        match self.has_loop() {
            true => Err(OpError::ContainsItself),
            false => Ok(()),
        }
    }
}

/// Every layer must be reached exactly once from `roots`, and must name the layer above
/// it as its parent. The parents of the roots are not checked. `depth` counts the layers
/// around the roots.
pub(crate) fn check_tree(
    nodes: &BTreeMap<NodeId, Node>,
    roots: Vec<NodeId>,
    depth: usize,
) -> Result<(), OpError> {
    let mut found = BTreeSet::new();
    let mut waiting: Vec<_> = roots.into_iter().map(|id| (id, depth + 1)).collect();
    while let Some((id, depth)) = waiting.pop() {
        let node = nodes.get(&id).ok_or(OpError::BrokenSubtree)?;
        if !found.insert(id) {
            return Err(OpError::BrokenSubtree);
        }
        if depth > MAX_DEPTH {
            return Err(OpError::TooDeep);
        }
        node.check()?;
        for child in &node.children {
            let child_node = nodes.get(child).ok_or(OpError::BrokenSubtree)?;
            if child_node.parent != Parent::Node(id) {
                return Err(OpError::BrokenSubtree);
            }
            if child_node.kind == NodeKind::Section && node.kind != NodeKind::Section {
                return Err(OpError::MisplacedSection);
            }
            waiting.push((*child, depth + 1));
        }
    }
    if found.len() == nodes.len() {
        Ok(())
    } else {
        Err(OpError::BrokenSubtree)
    }
}
