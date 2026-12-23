use draftnook_doc::kurbo::Point;
use draftnook_doc::{
    Align, AutoLayout, Color, Direction, Document, Fill, Gap, Modes, Node, NodeKind, Paint, Prop,
    Sizing, Stroke, StrokePosition, TextAlign, TextContent, TextSizing, VariableValue,
};
use draftnook_editor::sizing_of;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::ids;

/// Longer texts are cut, unless the agent asks for exactly this layer.
const SHORT: usize = 300;
const MAX_NAME: usize = 500;
const DEFAULT_STROKE_WIDTH: f64 = 1.0;

/// The properties of a layer in the words of agents. They read the same names that they
/// write. The descriptions of the fields are part of what they learn about the tools.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct Props {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The left side, from that of the parent. Has no effect inside of a parent with a
    /// layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    /// The upper side, like `x`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mode: Option<SizeMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mode: Option<SizeMode>,
    /// In degrees, clockwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    /// `#RRGGBB`, `#RRGGBBAA`, the ID of a color variable such as `v3`, or `none`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// The color of the outline, like `fill`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f64>,
    /// Of all corners.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// From 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Only for frames: how they arrange their children, like flexbox in CSS.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutMode>,
    /// Between the children.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Spreads the children evenly instead of using `gap`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread: Option<bool>,
    /// Top, right, bottom, left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<[f64; 4]>,
    /// Where the children are horizontally.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align_x: Option<AlignMode>,
    /// Where the children are vertically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align_y: Option<AlignMode>,
    /// Only for frames: whether they hide what sticks out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    /// Only for texts, like all of the following.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The name of a font family. Inter always works.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    /// From 100 to 900. 400 is regular.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlignMode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum SizeMode {
    /// Uses `width` or `height`.
    Fixed,
    /// As large as the content. For texts and for frames with a layout.
    Hug,
    /// Takes the free space of a parent with a layout.
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum LayoutMode {
    None,
    Row,
    Column,
    /// Can only be read.
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum AlignMode {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum TextAlignMode {
    Left,
    Center,
    Right,
    Justified,
}

impl Props {
    /// What is special about this layer. What everybody would expect is left out, because
    /// every word costs the agent time.
    pub fn of(node: &Node, is_complete: bool) -> Self {
        let cut = |text: &str| match text.char_indices().nth(SHORT) {
            Some((end, _)) if !is_complete => format!("{}…", &text[..end]),
            _ => text.to_owned(),
        };
        let [width_mode, height_mode] = sizing_of(node).map(|sizing| match sizing {
            Sizing::Fixed => None,
            Sizing::Hug => Some(SizeMode::Hug),
            Sizing::Fill => Some(SizeMode::Fill),
        });
        let rotation = node.transform.rotation;
        let [first, ..] = node.corner_radii;
        let is_even = node.corner_radii.iter().all(|radius| *radius == first);
        let mut props = Self {
            name: Some(cut(&node.name)),
            x: Some(short(node.transform.position.x)),
            y: Some(short(node.transform.position.y)),
            width: Some(short(node.size.width)),
            height: Some(short(node.size.height)),
            width_mode,
            height_mode,
            rotation: (rotation != 0.0).then_some(rotation),
            radius: (is_even && first > 0.0).then_some(first),
            opacity: (node.opacity < 1.0).then_some(node.opacity),
            visible: (!node.visible).then_some(false),
            locked: node.locked.then_some(true),
            ..Self::default()
        };
        if let [fill] = &node.fills[..] {
            props.fill = color_text(fill);
        }
        if let [stroke] = &node.strokes[..] {
            props.stroke = color_text(&stroke.fill);
            props.stroke_width = stroke.even_width();
        }
        if let Some(layout) = node.auto_layout() {
            props.layout = Some(match layout.direction {
                _ if layout.grid.is_some() => LayoutMode::Grid,
                Direction::Row => LayoutMode::Row,
                Direction::Column => LayoutMode::Column,
            });
            match layout.gap {
                Gap::Fixed(gap) => props.gap = Some(gap),
                Gap::Auto => props.spread = Some(true),
            }
            props.padding = (layout.padding != [0.0; 4]).then_some(layout.padding);
            let align = |align| match align {
                Align::Start => None,
                Align::Center => Some(AlignMode::Center),
                Align::End => Some(AlignMode::End),
            };
            props.align_x = align(layout.align.horizontal);
            props.align_y = align(layout.align.vertical);
        }
        if matches!(node.kind, NodeKind::Frame { clip: false }) {
            props.clip = Some(false);
        }
        if let NodeKind::Text(content) = &node.kind {
            props.text = Some(cut(&content.text));
            props.font = Some(content.family.clone());
            props.font_size = Some(content.size);
            props.font_weight = Some(content.weight);
            props.line_height = content.line_height;
            props.text_align = match content.align {
                TextAlign::Left => None,
                TextAlign::Center => Some(TextAlignMode::Center),
                TextAlign::Right => Some(TextAlignMode::Right),
                TextAlign::Justified => Some(TextAlignMode::Justified),
            };
        }
        props
    }
}

impl Props {
    /// What must change in a layer so that it has these properties. `shown` is the layer
    /// as agents see it, with the size of its content if it is a group.
    pub fn changes(
        &self,
        document: &Document,
        node: &Node,
        shown: &Node,
    ) -> Result<Vec<Prop>, String> {
        let mut changes = Changes {
            node: node.clone(),
            props: vec![],
        };
        self.change_box(&mut changes, shown)?;
        self.change_look(&mut changes, document)?;
        self.change_layout(&mut changes)?;
        self.change_text(&mut changes)?;
        Ok(changes.props)
    }

    fn change_box(&self, changes: &mut Changes, shown: &Node) -> Result<(), String> {
        if let Some(name) = &self.name {
            if name.trim().is_empty() || name.len() > MAX_NAME {
                return Err(format!("name: needs 1 to {MAX_NAME} letters"));
            }
            changes.set("name", Prop::Name(name.clone()))?;
        }
        let mut transform = changes.node.transform;
        let old = shown.transform.position;
        // For groups, the place that agents see is not the saved one, but it moves with it.
        let place = Point::new(self.x.unwrap_or(old.x), self.y.unwrap_or(old.y));
        transform.position += place - old;
        if let Some(rotation) = self.rotation {
            transform = transform.with_rotation(rotation);
        }
        if transform != changes.node.transform {
            changes.set("x, y or rotation", Prop::Transform(transform))?;
        }
        if self.width.is_some() || self.height.is_some() {
            if changes.node.kind.is_group() {
                return Err("width and height: a group is as large as its layers".to_owned());
            }
            let mut size = changes.node.size;
            size.width = self.width.unwrap_or(size.width);
            size.height = self.height.unwrap_or(size.height);
            changes.set("width or height", Prop::Size(size))?;
        }
        // A size without a mode is meant to stay.
        let mode =
            |mode: Option<SizeMode>, size: Option<f64>| mode.or(size.map(|_| SizeMode::Fixed));
        let modes = [
            mode(self.width_mode, self.width),
            mode(self.height_mode, self.height),
        ];
        let mut sizing = changes.node.sizing;
        let is_text = matches!(changes.node.kind, NodeKind::Text(_));
        for (axis, mode) in modes.into_iter().enumerate() {
            sizing[axis] = match mode {
                None => sizing[axis],
                Some(SizeMode::Fill) => Sizing::Fill,
                Some(SizeMode::Hug) if !is_text => Sizing::Hug,
                Some(_) => Sizing::Fixed,
            };
        }
        if sizing != changes.node.sizing {
            changes.set("width_mode or height_mode", Prop::Sizing(sizing))?;
        }
        if let NodeKind::Text(content) = &changes.node.kind {
            let mut content = content.clone();
            content.sizing = text_sizing(content.sizing, modes);
            changes.set_text(content)?;
        }
        Ok(())
    }

    fn change_look(&self, changes: &mut Changes, document: &Document) -> Result<(), String> {
        if let Some(fill) = &self.fill {
            let color = read_color(document, "fill", fill)?;
            let fills = color.map(Fill::solid).into_iter().collect();
            changes.set("fill", Prop::Fills(fills))?;
        }
        if self.stroke.is_some() || self.stroke_width.is_some() {
            let old = changes.node.strokes.first();
            let mut stroke = old.cloned();
            if let Some(color) = &self.stroke {
                stroke = read_color(document, "stroke", color)?.map(|color| {
                    let width = old.map_or(DEFAULT_STROKE_WIDTH, |old| old.width);
                    Stroke::border(color, width)
                });
            }
            if let Some(width) = self.stroke_width {
                let stroke = stroke.as_mut();
                let stroke = stroke.ok_or("stroke_width: this layer has no stroke")?;
                stroke.width = width;
                stroke.sides = None;
            }
            changes.set("stroke_width", Prop::Strokes(stroke.into_iter().collect()))?;
        }
        if let Some(radius) = self.radius {
            if !changes.node.has_corners() {
                return Err("radius: only frames and rectangles have corners".to_owned());
            }
            changes.set("radius", Prop::CornerRadii([radius; 4]))?;
        }
        let set = [
            ("opacity", self.opacity.map(Prop::Opacity)),
            ("visible", self.visible.map(Prop::Visible)),
            ("locked", self.locked.map(Prop::Locked)),
        ];
        for (field, prop) in set {
            if let Some(prop) = prop {
                changes.set(field, prop)?;
            }
        }
        Ok(())
    }

    fn change_layout(&self, changes: &mut Changes) -> Result<(), String> {
        let is_frame = changes.node.is_frame();
        if let Some(clip) = self.clip {
            if !is_frame {
                return Err("clip: only frames can hide what sticks out".to_owned());
            }
            changes.set("clip", Prop::Kind(NodeKind::Frame { clip }))?;
        }
        let old = changes.node.layout.clone();
        let has_grid = old.as_ref().is_some_and(|layout| layout.grid.is_some());
        let new = |direction| match old.clone().filter(|_| !has_grid) {
            Some(layout) => AutoLayout {
                direction,
                ..layout
            },
            None => AutoLayout::new(direction),
        };
        let mut layout = match self.layout {
            Some(_) if !is_frame => return Err("layout: only frames can have one".to_owned()),
            Some(LayoutMode::None) => None,
            Some(LayoutMode::Row) => Some(new(Direction::Row)),
            Some(LayoutMode::Column) => Some(new(Direction::Column)),
            Some(LayoutMode::Grid) if !has_grid => {
                return Err("layout: a grid can only be created in the app".to_owned());
            }
            Some(LayoutMode::Grid) | None => old.clone(),
        };
        if let Some(layout) = &mut layout {
            if let Some(gap) = self.gap {
                layout.gap = Gap::Fixed(gap);
            }
            if self.spread == Some(true) {
                layout.gap = Gap::Auto;
            }
            layout.padding = self.padding.unwrap_or(layout.padding);
            let align = |new: Option<AlignMode>, old| match new {
                None => old,
                Some(AlignMode::Start) => Align::Start,
                Some(AlignMode::Center) => Align::Center,
                Some(AlignMode::End) => Align::End,
            };
            layout.align.horizontal = align(self.align_x, layout.align.horizontal);
            layout.align.vertical = align(self.align_y, layout.align.vertical);
        } else if self.gap.is_some()
            || self.spread == Some(true)
            || self.padding.is_some()
            || self.align_x.is_some()
            || self.align_y.is_some()
        {
            return Err("gap, spread, padding, align_x and align_y: need a layout".to_owned());
        }
        if layout != old {
            changes.set("gap or padding", Prop::Layout(layout))?;
        }
        Ok(())
    }

    fn change_text(&self, changes: &mut Changes) -> Result<(), String> {
        let NodeKind::Text(old) = &changes.node.kind else {
            let is_used = self.text.is_some()
                || self.font.is_some()
                || self.font_size.is_some()
                || self.font_weight.is_some()
                || self.line_height.is_some()
                || self.text_align.is_some();
            return match is_used {
                true => Err("text, font, line_height and text_align: only for texts".to_owned()),
                false => Ok(()),
            };
        };
        let mut content = old.clone();
        if let Some(font) = &self.font {
            if font.trim().is_empty() || font.len() > MAX_NAME {
                return Err("font: this is no name of a font".to_owned());
            }
            content.family = font.clone();
        }
        content.size = self.font_size.unwrap_or(content.size);
        content.weight = self.font_weight.unwrap_or(content.weight);
        content.line_height = self.line_height.or(content.line_height);
        content.align = match self.text_align {
            None => content.align,
            Some(TextAlignMode::Left) => TextAlign::Left,
            Some(TextAlignMode::Center) => TextAlign::Center,
            Some(TextAlignMode::Right) => TextAlign::Right,
            Some(TextAlignMode::Justified) => TextAlign::Justified,
        };
        changes.set_text(content)?;
        if let Some(text) = &self.text {
            if text.len() > TextContent::MAX_BYTES {
                return Err(format!(
                    "text: longer than {} bytes",
                    TextContent::MAX_BYTES
                ));
            }
            changes.set("text", Prop::Text(text.clone()))?;
        }
        Ok(())
    }
}

/// The properties so far, and the layer as it is after them.
struct Changes {
    node: Node,
    props: Vec<Prop>,
}

impl Changes {
    /// `field` tells the agent what to repair.
    fn set(&mut self, field: &str, prop: Prop) -> Result<(), String> {
        let checked = prop.check();
        checked.map_err(|error| format!("{field}: {error}"))?;
        self.node = self.node.with(prop.clone());
        self.props.push(prop);
        Ok(())
    }

    fn set_text(&mut self, content: TextContent) -> Result<(), String> {
        let kind = NodeKind::Text(content);
        if kind == self.node.kind {
            return Ok(());
        }
        self.set("font_size, font_weight or line_height", Prop::Kind(kind))
    }
}

/// A text has one setting for both directions.
fn text_sizing(old: TextSizing, [width, height]: [Option<SizeMode>; 2]) -> TextSizing {
    use SizeMode::{Fill, Fixed, Hug};
    match (width, height) {
        (_, Some(Fixed | Fill)) => TextSizing::Fixed,
        (Some(Hug), _) => TextSizing::AutoWidth,
        (Some(Fixed | Fill), Some(Hug)) => TextSizing::AutoHeight,
        (Some(Fixed | Fill), None) if old == TextSizing::AutoWidth => TextSizing::AutoHeight,
        (None, Some(Hug)) if old == TextSizing::Fixed => TextSizing::AutoHeight,
        _ => old,
    }
}

/// `None` for "none".
pub(crate) fn read_color(
    document: &Document,
    field: &str,
    text: &str,
) -> Result<Option<Color>, String> {
    if text == "none" {
        return Ok(None);
    }
    if let Some(id) = ids::read_variable(text) {
        let value = document.variable_value(id, &Modes::new());
        return match value {
            Some(VariableValue::Color(color)) => Ok(Some(Color {
                variable: Some(id),
                ..*color
            })),
            _ => Err(format!(
                "{field}: {text} is no color variable. Use list_variables."
            )),
        };
    }
    let is_opaque = text.len() == "#RRGGBB".len();
    let color = if is_opaque {
        format!("{text}FF")
    } else {
        text.to_owned()
    };
    let color = color.parse().map_err(|_| {
        format!("{field}: must be #RRGGBB, #RRGGBBAA, the ID of a color variable, or none")
    })?;
    Ok(Some(color))
}

/// `None` for everything that is more than one color.
fn color_text(fill: &Fill) -> Option<String> {
    let Paint::Solid(color) = fill.paint else {
        return None;
    };
    match color.variable {
        _ if !fill.visible => None,
        Some(variable) if fill.opacity == 1.0 => Some(ids::variable(variable)),
        _ => fill.color().map(|color| color.to_string()),
    }
}

/// Nobody needs more than two decimal places to understand a design.
pub(crate) fn short(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// What the layer has beyond `Props`, in a few words.
pub(crate) fn extras(node: &Node) -> Vec<String> {
    let mut extras = vec![];
    let paints = |name: &str, fills: Vec<&Fill>| {
        let special = fills.iter().find_map(|fill| match fill.paint {
            Paint::Solid(_) => None,
            Paint::Image { .. } => Some("image"),
            Paint::Gradient(_) => Some("gradient"),
            Paint::Pattern { .. } => Some("pattern"),
        });
        match (fills.len(), special) {
            (0 | 1, None) => None,
            (_, Some(special)) => Some(format!("{name} with {special}")),
            (count, None) => Some(format!("{count} {name}s")),
        }
    };
    extras.extend(paints("fill", node.fills.iter().collect()));
    let strokes = node.strokes.iter().map(|stroke| &stroke.fill);
    extras.extend(paints("stroke", strokes.collect()));
    let is_other = |position| position != StrokePosition::Inside;
    if node.strokes.iter().any(|stroke| is_other(stroke.position)) {
        extras.push("stroke is not inside".to_owned());
    }
    if !node.effects.is_empty() {
        extras.push(format!("{} effects", node.effects.len()));
    }
    if node.mask.is_some() {
        extras.push("mask".to_owned());
    }
    if !node.styles.is_empty() {
        extras.push("uses styles".to_owned());
    }
    extras
}
