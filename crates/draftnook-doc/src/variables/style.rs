//! Named combinations of values, like all fills of a card. A variable is one value, and a
//! style can contain several of them.

use std::collections::BTreeSet;

use kurbo::Rect;
use serde::{Deserialize, Serialize};

use crate::id::is_shared;
use crate::{
    Color, Document, Effect, Fill, LayoutGuide, Modes, Node, NodeKind, OpError, PageId, Parent,
    Prop, TextContent,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StyleId(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub id: StyleId,
    /// Unique among the styles of the same kind, without those of libraries.
    pub name: String,
    pub value: StyleValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StyleValue {
    /// From back to front. No patterns, because they belong to a layer.
    Fills(Vec<Fill>),
    Text(TextStyle),
    /// From back to front.
    Effects(Vec<Effect>),
    Guides(Vec<LayoutGuide>),
}

/// The font of a text. What it says, its color and its alignment are up to the layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub family: String,
    pub weight: u16,
    pub size: f64,
    /// See `TextContent::line_height`.
    pub line_height: Option<f64>,
    pub letter_spacing: f64,
}

impl TextStyle {
    fn of(content: &TextContent) -> Self {
        Self {
            family: content.family.clone(),
            weight: content.weight,
            size: content.size,
            line_height: content.line_height,
            letter_spacing: content.letter_spacing,
        }
    }

    fn apply(&self, content: &TextContent) -> TextContent {
        TextContent {
            family: self.family.clone(),
            weight: self.weight,
            size: self.size,
            line_height: self.line_height,
            letter_spacing: self.letter_spacing,
            ..content.clone()
        }
    }
}

/// A layer has at most one style of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum StyleKind {
    Fills,
    Text,
    Effects,
    Guides,
}

impl StyleValue {
    pub fn kind(&self) -> StyleKind {
        match self {
            Self::Fills(_) => StyleKind::Fills,
            Self::Text(_) => StyleKind::Text,
            Self::Effects(_) => StyleKind::Effects,
            Self::Guides(_) => StyleKind::Guides,
        }
    }

    /// The change that gives the layer these values, if it can have them.
    pub fn prop(&self, node: &Node) -> Option<Prop> {
        self.kind().value(node)?;
        Some(match self {
            Self::Fills(fills) => Prop::Fills(fills.clone()),
            Self::Effects(effects) => Prop::Effects(effects.clone()),
            Self::Guides(guides) => Prop::Guides(guides.clone()),
            Self::Text(style) => match &node.kind {
                NodeKind::Text(content) => Prop::Kind(NodeKind::Text(style.apply(content))),
                _ => return None,
            },
        })
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Fills(fills) => {
                let is_valid = |fill: &Fill| fill.is_valid() && fill.pattern().is_none();
                fills.iter().all(is_valid)
            }
            Self::Text(style) => style.apply(&TextContent::new("")).is_valid(),
            Self::Effects(effects) => effects.iter().all(Effect::is_valid),
            Self::Guides(guides) => guides.iter().all(LayoutGuide::is_valid),
        }
    }

    pub(crate) fn fills(&self) -> &[Fill] {
        match self {
            Self::Fills(fills) => fills,
            Self::Text(_) | Self::Effects(_) | Self::Guides(_) => &[],
        }
    }

    pub(crate) fn fills_mut(&mut self) -> &mut [Fill] {
        match self {
            Self::Fills(fills) => fills,
            Self::Text(_) | Self::Effects(_) | Self::Guides(_) => &mut [],
        }
    }
}

impl StyleKind {
    pub const ALL: [Self; 4] = [Self::Fills, Self::Text, Self::Effects, Self::Guides];

    /// The values of a layer that a style of this kind can replace.
    pub fn value(self, node: &Node) -> Option<StyleValue> {
        match self {
            Self::Fills if node.kind == NodeKind::Group => None,
            Self::Fills => Some(StyleValue::Fills(node.fills.clone())),
            Self::Text => match &node.kind {
                NodeKind::Text(content) => Some(StyleValue::Text(TextStyle::of(content))),
                _ => None,
            },
            Self::Effects => Some(StyleValue::Effects(node.effects.clone())),
            Self::Guides if !node.is_frame() => None,
            Self::Guides => Some(StyleValue::Guides(node.guides.clone())),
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
        let kind = match style.value {
            StyleValue::Text(_) => NodeKind::Text(TextContent::new("Text")),
            StyleValue::Guides(_) => NodeKind::Frame { clip: false },
            _ => NodeKind::Rectangle,
        };
        let node = Node::shape(parent, &style.name, rect, color, kind);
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
            // Two libraries can use the same name.
            let is_taken =
                !is_shared(style.id.0) && !names.insert((style.value.kind(), &style.name));
            if style.name.is_empty() || is_taken {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TextAlign, VariableId};

    #[test]
    fn a_text_style_keeps_the_words_and_the_color() {
        let parent = Parent::Page(PageId::REMOVED);
        let text = |content| {
            let kind = NodeKind::Text(content);
            Node::shape(parent, "Text", Rect::ZERO, Color::hex(0xFF0000), kind)
        };
        let title = text(TextContent {
            size: 32.0,
            weight: 700,
            letter_spacing: -2.0,
            ..TextContent::new("Title")
        });
        let style = StyleKind::Text.value(&title).unwrap();
        let mut other = text(TextContent {
            align: TextAlign::Center,
            underline: true,
            ..TextContent::new("Other")
        });
        other.fills[0] = Fill::solid(Color {
            variable: Some(VariableId(7)),
            ..Color::hex(0)
        });
        let new = other.with(style.prop(&other).unwrap());
        assert_eq!(new.fills, other.fills);
        let expected = TextContent {
            size: 32.0,
            weight: 700,
            letter_spacing: -2.0,
            align: TextAlign::Center,
            underline: true,
            ..TextContent::new("Other")
        };
        assert_eq!(new.kind, NodeKind::Text(expected));
        // Shapes have no font.
        let shape = Node::rectangle(parent, "Shape", Rect::ZERO, Color::hex(0));
        assert_eq!(style.prop(&shape), None);
    }
}
