//! The properties of a layer that a variable can control. Colors are not among them,
//! because they know their variable themselves.

use kurbo::Size;
use serde::{Deserialize, Serialize};

use crate::{Gap, MAX_LENGTH, Node, NodeKind, Prop, TextContent, VariableKind, VariableValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BindTarget {
    Width,
    Height,
    Gap,
    PaddingTop,
    PaddingRight,
    PaddingBottom,
    PaddingLeft,
    TopLeftRadius,
    TopRightRadius,
    BottomRightRadius,
    BottomLeftRadius,
    /// Of all strokes, on all sides.
    StrokeWidth,
    /// In percent, like in the inspector.
    Opacity,
    FontSize,
    /// What a text says.
    Content,
    Visible,
}

impl BindTarget {
    pub const ALL: [Self; 16] = [
        Self::Width,
        Self::Height,
        Self::Gap,
        Self::PaddingTop,
        Self::PaddingRight,
        Self::PaddingBottom,
        Self::PaddingLeft,
        Self::TopLeftRadius,
        Self::TopRightRadius,
        Self::BottomRightRadius,
        Self::BottomLeftRadius,
        Self::StrokeWidth,
        Self::Opacity,
        Self::FontSize,
        Self::Content,
        Self::Visible,
    ];
    /// Top, right, bottom, left.
    pub const PADDING: [Self; 4] = [
        Self::PaddingTop,
        Self::PaddingRight,
        Self::PaddingBottom,
        Self::PaddingLeft,
    ];
    /// Top left, top right, bottom right, bottom left.
    pub const RADII: [Self; 4] = [
        Self::TopLeftRadius,
        Self::TopRightRadius,
        Self::BottomRightRadius,
        Self::BottomLeftRadius,
    ];

    pub fn kind(self) -> VariableKind {
        match self {
            Self::Content => VariableKind::Text,
            Self::Visible => VariableKind::Boolean,
            _ => VariableKind::Number,
        }
    }

    /// `None` if the layer does not have this property.
    pub fn value(self, node: &Node) -> Option<VariableValue> {
        let part = |all: [Self; 4]| all.iter().position(|target| *target == self);
        let number = match self {
            Self::Content => {
                return match &node.kind {
                    NodeKind::Text(content) => Some(VariableValue::Text(content.text.clone())),
                    _ => None,
                };
            }
            Self::Visible => return Some(VariableValue::Boolean(node.visible)),
            Self::Width | Self::Height if node.kind == NodeKind::Group => return None,
            Self::Width => node.size.width,
            Self::Height if matches!(node.kind, NodeKind::Line { .. }) => return None,
            Self::Height => node.size.height,
            Self::Gap => match node.auto_layout()?.gap {
                Gap::Fixed(gap) => gap,
                Gap::Auto => return None,
            },
            Self::PaddingTop | Self::PaddingRight | Self::PaddingBottom | Self::PaddingLeft => {
                node.auto_layout()?.padding[part(Self::PADDING)?]
            }
            Self::TopLeftRadius
            | Self::TopRightRadius
            | Self::BottomRightRadius
            | Self::BottomLeftRadius => {
                node.corner_radii[part(Self::RADII).filter(|_| node.has_corners())?]
            }
            Self::StrokeWidth => {
                let mut strokes = node.strokes.iter();
                let first = strokes.next()?.even_width();
                // Different widths cannot come from one variable.
                first.filter(|_| strokes.all(|stroke| stroke.even_width() == first))?
            }
            Self::Opacity => node.opacity * 100.0,
            Self::FontSize => match &node.kind {
                NodeKind::Text(content) => content.size,
                _ => return None,
            },
        };
        Some(VariableValue::Number(number))
    }

    /// The change that gives the layer this value. Numbers are limited to what the layer
    /// allows, because the same variable can be used for very different things. `None` if
    /// they do not fit together.
    pub fn prop(self, node: &Node, value: &VariableValue) -> Option<Prop> {
        let number = match (self, value) {
            (Self::Visible, VariableValue::Boolean(visible)) => {
                return Some(Prop::Visible(*visible));
            }
            (Self::Content, VariableValue::Text(text)) => {
                return match &node.kind {
                    NodeKind::Text(_) => Some(Prop::Text(text.clone())),
                    _ => None,
                };
            }
            (Self::Visible | Self::Content, _) => return None,
            (_, VariableValue::Number(number)) => number.clamp(0.0, MAX_LENGTH),
            _ => return None,
        };
        let part = |all: [Self; 4]| all.iter().position(|target| *target == self);
        match self {
            Self::Width | Self::Height if node.kind == NodeKind::Group => None,
            Self::Width => Some(Prop::Size(Size::new(number.max(0.01), node.size.height))),
            Self::Height if matches!(node.kind, NodeKind::Line { .. }) => None,
            Self::Height => Some(Prop::Size(Size::new(node.size.width, number.max(0.01)))),
            Self::Gap => {
                let mut layout = node.auto_layout()?.clone();
                layout.gap = Gap::Fixed(number);
                Some(Prop::Layout(Some(layout)))
            }
            Self::StrokeWidth => {
                let mut strokes = node.strokes.clone();
                for stroke in &mut strokes {
                    stroke.width = number;
                    stroke.sides = stroke.sides.map(|_| [number; 4]);
                }
                (!strokes.is_empty()).then_some(Prop::Strokes(strokes))
            }
            Self::Opacity => Some(Prop::Opacity(number.min(100.0) / 100.0)),
            Self::FontSize => match &node.kind {
                NodeKind::Text(content) => {
                    let (min, max) = TextContent::SIZES.into_inner();
                    Some(Prop::Kind(NodeKind::Text(TextContent {
                        size: number.clamp(min, max),
                        ..content.clone()
                    })))
                }
                _ => None,
            },
            _ => {
                if let Some(side) = part(Self::PADDING) {
                    let mut layout = node.auto_layout()?.clone();
                    layout.padding[side] = number;
                    return Some(Prop::Layout(Some(layout)));
                }
                let corner = part(Self::RADII).filter(|_| node.has_corners())?;
                let mut radii = node.corner_radii;
                radii[corner] = number;
                Some(Prop::CornerRadii(radii))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AutoLayout, Color, Direction, PageId, Parent, Stroke};
    use kurbo::Rect;

    #[test]
    fn every_target_reads_what_it_writes() {
        let parent = Parent::Page(PageId::REMOVED);
        let mut frame = Node::frame(parent, "Frame", Rect::new(0.0, 0.0, 9.0, 9.0));
        frame.layout = Some(AutoLayout::new(Direction::Row));
        frame.strokes = vec![Stroke::solid(Color::hex(0), 1.0); 2];
        let kind = NodeKind::Text(TextContent::new("Text"));
        let text = Node::new(parent, "Text", Rect::ZERO, kind);
        let group = Node::new(parent, "Group", Rect::ZERO, NodeKind::Group);
        for target in BindTarget::ALL {
            let value = match target.kind() {
                VariableKind::Number => VariableValue::Number(24.0),
                VariableKind::Text => VariableValue::Text("Other".to_owned()),
                _ => VariableValue::Boolean(false),
            };
            let of_text = matches!(target, BindTarget::FontSize | BindTarget::Content);
            let mut node = if of_text { text.clone() } else { frame.clone() };
            let before = target.value(&node);
            assert!(before.is_some_and(|before| before != value), "{target:?}");
            let prop = target.prop(&node, &value).unwrap();
            assert!(prop.check().is_ok());
            prop.swap(&mut node);
            assert_eq!(target.value(&node), Some(value.clone()), "{target:?}");
            // Another kind of value, or a layer without this property.
            let wrong = VariableValue::Color(Color::hex(0));
            assert_eq!(target.prop(&node, &wrong), None, "{target:?}");
            let has_it = matches!(target, BindTarget::Opacity | BindTarget::Visible);
            assert_eq!(target.prop(&group, &value).is_some(), has_it, "{target:?}");
            assert_eq!(target.value(&group).is_some(), has_it, "{target:?}");
        }
    }
}
