//! Named combinations of values, like all fills of a card. A variable is one value, and a
//! style can contain several of them.

use std::collections::BTreeSet;

use kurbo::Rect;
use serde::{Deserialize, Serialize};

use crate::{Color, Document, Fill, Modes, Node, NodeKind, OpError, PageId, Parent, Prop};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StyleId(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub id: StyleId,
    /// Unique among the styles of the same kind.
    pub name: String,
    pub value: StyleValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StyleValue {
    /// From back to front. No patterns, because they belong to a layer.
    Fills(Vec<Fill>),
}

/// A layer has at most one style of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StyleKind {
    Fills,
}

impl StyleValue {
    pub fn kind(&self) -> StyleKind {
        match self {
            Self::Fills(_) => StyleKind::Fills,
        }
    }

    /// The change that gives the layer these values, if it can have them.
    pub fn prop(&self, node: &Node) -> Option<Prop> {
        self.kind().value(node)?;
        Some(match self {
            Self::Fills(fills) => Prop::Fills(fills.clone()),
        })
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Fills(fills) => {
                let is_valid = |fill: &Fill| fill.is_valid() && fill.pattern().is_none();
                fills.iter().all(is_valid)
            }
        }
    }

    pub(crate) fn fills(&self) -> &[Fill] {
        match self {
            Self::Fills(fills) => fills,
        }
    }
}

impl StyleKind {
    pub const ALL: [Self; 1] = [Self::Fills];

    /// The values of a layer that a style of this kind can replace.
    pub fn value(self, node: &Node) -> Option<StyleValue> {
        match self {
            Self::Fills if node.kind == NodeKind::Group => None,
            Self::Fills => Some(StyleValue::Fills(node.fills.clone())),
        }
    }
}

impl Document {
    pub fn styles(&self) -> &[Style] {
        &self.styles
    }

    pub fn style(&self, id: StyleId) -> Option<&Style> {
        self.styles.iter().find(|style| style.id == id)
    }

    pub fn reserve_style_id(&mut self) -> StyleId {
        StyleId(self.take_id())
    }

    /// A layer outside of the document that looks like the style, to show or change it.
    pub fn sample_of(&self, id: StyleId) -> Option<Node> {
        let style = self.style(id)?;
        let parent = Parent::Page(PageId::REMOVED);
        let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
        let color = Color::hex(0);
        let node = Node::rectangle(parent, &style.name, rect, color);
        let mut node = node.with(style.value.prop(&node)?);
        self.apply_colors(&mut node, &Modes::new());
        Some(node)
    }

    pub(crate) fn check_styles(&self, styles: &[Style]) -> Result<(), OpError> {
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for style in styles {
            if !self.is_reserved_number(style.id.0) || !ids.insert(style.id) {
                return Err(OpError::InvalidId);
            }
            if style.name.is_empty() || !names.insert((style.value.kind(), &style.name)) {
                return Err(OpError::NameTaken);
            }
            if !style.value.is_valid() {
                return Err(OpError::InvalidNumber);
            }
        }
        let fills = styles.iter().flat_map(|style| style.value.fills());
        self.check_assets(fills.filter_map(Fill::asset))
    }
}
