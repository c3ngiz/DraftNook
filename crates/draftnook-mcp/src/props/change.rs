//! Turns the properties that an agent has sent into changes of a layer.

use draftnook_doc::kurbo::Point;
use draftnook_doc::{
    Align, AutoLayout, BlendMode, Color, Constraint, Dashes, Direction, Document, Fill, Gap, Grid,
    GridPlacement, Limits, MaskMode, Modes, Node, NodeKind, Prop, Scroll, Sizing, Stroke,
    StrokePosition, StyleKind, TextAlign, TextCase, TextContent, TextList, TextSizing,
    VariableValue, WhenScrolled,
};
use serde_json::{Map, Value};

use super::effects;
use super::{
    AlignMode, AlignYMode, CaseMode, LayoutMode, ListMode, MaskWord, OneOrFour, PinMode,
    PositionMode, Props, ScrollMode, ScrolledMode, SizeMode, TextAlignMode, blend_word,
};
use crate::ids;
use crate::read::start;

const MAX_NAME: usize = 500;
const DEFAULT_STROKE_WIDTH: f64 = 1.0;

impl Props {
    /// What must change in a layer so that it has these properties. `shown` is the layer
    /// as agents see it, with the size of its content if it is a group. Each change comes
    /// with the names of the properties behind it.
    pub fn changes(
        &self,
        document: &Document,
        node: &Node,
        shown: &Node,
    ) -> Result<Vec<(&'static str, Prop)>, String> {
        let mut changes = Changes {
            node: node.clone(),
            props: vec![],
        };
        let new = self.without_same(&Self::of(shown, true));
        new.change_box(&mut changes, shown)?;
        new.change_place(&mut changes)?;
        new.change_look(&mut changes, document)?;
        new.change_mixing(&mut changes)?;
        new.change_scrolling(&mut changes)?;
        new.change_layout(&mut changes)?;
        new.change_text(&mut changes, document)?;
        Ok(changes.props)
    }

    /// Agents often send back what they have read, with rounded numbers. That is no change.
    fn without_same(&self, old: &Self) -> Self {
        let fields = |props: &Self| match serde_json::to_value(props) {
            Ok(Value::Object(fields)) => fields,
            _ => Map::new(),
        };
        let (mut new, old) = (fields(self), fields(old));
        let is_same = |name: &str, value: &Value| old.get(name) == Some(value);
        // These only make sense together.
        let mut together = vec![];
        for (size, mode) in [("width", "width_mode"), ("height", "height_mode")] {
            let fixed = || Value::from("fixed");
            let old_mode = old.get(mode).cloned().unwrap_or_else(fixed);
            let new_mode = new.get(mode).cloned();
            let new_mode = new_mode.or(new.get(size).map(|_| fixed()));
            let has_same_size = new.get(size).is_none_or(|value| is_same(size, value));
            if !has_same_size || new_mode.is_some_and(|mode| mode != old_mode) {
                together.extend([size, mode]);
            }
        }
        if new
            .get("layout")
            .is_some_and(|value| !is_same("layout", value))
        {
            together.extend(["gap", "spread", "padding", "align_x", "align_y"]);
            together.extend(["columns", "rows", "row_gap", "wrap"]);
        }
        // With another font size, the style would be gone without a word.
        let font = [
            "font",
            "font_size",
            "font_weight",
            "line_height",
            "letter_spacing",
        ];
        let is_new = |name: &str| new.get(name).is_some_and(|value| !is_same(name, value));
        if font.into_iter().any(is_new) {
            together.push("text_style");
        }
        new.retain(|name, value| together.contains(&name.as_str()) || !is_same(name, value));
        serde_json::from_value(Value::Object(new)).unwrap_or_else(|_| self.clone())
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

    /// The limits of the size, and what decides about the place besides `x` and `y`.
    fn change_place(&self, changes: &mut Changes) -> Result<(), String> {
        let limit = |new: Option<f64>, old| match new {
            None => old,
            Some(0.0) => None,
            new => new,
        };
        let [x, y] = changes.node.limits;
        let limits = [
            Limits {
                min: limit(self.min_width, x.min),
                max: limit(self.max_width, x.max),
            },
            Limits {
                min: limit(self.min_height, y.min),
                max: limit(self.max_height, y.max),
            },
        ];
        if limits != changes.node.limits {
            changes.set("min_width to max_height", Prop::Limits(limits))?;
        }
        if let Some(absolute) = self.absolute {
            changes.set("absolute", Prop::Absolute(absolute))?;
        }
        if let Some(cell) = &self.cell {
            let place = match cell[..] {
                [] => None,
                [column, row, column_span, row_span] => Some(GridPlacement {
                    column,
                    row,
                    column_span,
                    row_span,
                }),
                _ => return Err("cell: needs four numbers or none".to_owned()),
            };
            changes.set("cell", Prop::Grid(place))?;
        }
        let pin = |new: Option<PinMode>, old| match new {
            None => old,
            Some(PinMode::Start) => Constraint::Start,
            Some(PinMode::End) => Constraint::End,
            Some(PinMode::Both) => Constraint::Both,
            Some(PinMode::Center) => Constraint::Center,
            Some(PinMode::Scale) => Constraint::Scale,
        };
        let [x, y] = changes.node.constraints;
        let pins = [pin(self.pin_x, x), pin(self.pin_y, y)];
        if pins != changes.node.constraints {
            changes.set("pin_x or pin_y", Prop::Constraints(pins))?;
        }
        Ok(())
    }

    fn change_look(&self, changes: &mut Changes, document: &Document) -> Result<(), String> {
        if changes.node.kind == NodeKind::Group && (self.fill.is_some() || self.stroke.is_some()) {
            return Err("fill and stroke: a group has none. Use a frame.".to_owned());
        }
        if let Some(fill) = &self.fill {
            let fill = fill.read(document, changes.node.size)?;
            changes.set("fill", Prop::Fills(fill.into_iter().collect()))?;
        }
        self.change_stroke(changes, document)?;
        if let Some(radius) = self.radius {
            if !changes.node.has_corners() {
                return Err("radius: only frames and rectangles have corners".to_owned());
            }
            changes.set("radius", Prop::CornerRadii(radius.all()))?;
        }
        self.change_effects(changes, document)?;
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

    fn change_mixing(&self, changes: &mut Changes) -> Result<(), String> {
        if let Some(word) = &self.blend {
            let mut all = BlendMode::ALL.iter();
            let blend = match all.find(|(_, label)| blend_word(label) == *word) {
                Some((blend, _)) => Some(*blend),
                None if word == "none" => None,
                None => {
                    let words = BlendMode::ALL.map(|(_, label)| blend_word(label));
                    return Err(format!("blend: must be none, {}", words.join(", ")));
                }
            };
            changes.set("blend", Prop::Blend(blend))?;
        }
        if let Some(mask) = self.mask {
            let mask = match mask {
                MaskWord::None => None,
                MaskWord::Alpha => Some(MaskMode::Alpha),
                MaskWord::Outline => Some(MaskMode::Outline),
                MaskWord::Brightness => Some(MaskMode::Brightness),
            };
            changes.set("mask", Prop::Mask(mask))?;
        }
        if let Some(new) = self.points {
            if !NodeKind::POINTS.contains(&new) {
                return Err("points: must be from 3 to 60".to_owned());
            }
            let mut kind = changes.node.kind.clone();
            match &mut kind {
                NodeKind::Polygon { points } | NodeKind::Star { points, .. } => *points = new,
                _ => return Err("points: only polygons and stars have them".to_owned()),
            }
            changes.set("points", Prop::Kind(kind))?;
        }
        Ok(())
    }

    fn change_scrolling(&self, changes: &mut Changes) -> Result<(), String> {
        if let Some(scroll) = self.scroll {
            if !changes.node.is_frame() {
                return Err("scroll: only frames can be scrolled".to_owned());
            }
            let scroll = match scroll {
                ScrollMode::None => Scroll::None,
                ScrollMode::Vertical => Scroll::Vertical,
                ScrollMode::Horizontal => Scroll::Horizontal,
                ScrollMode::Both => Scroll::Both,
            };
            changes.set("scroll", Prop::Scroll(scroll))?;
        }
        if let Some(when) = self.when_scrolled {
            let when = match when {
                ScrolledMode::Moves => WhenScrolled::Moves,
                ScrolledMode::Fixed => WhenScrolled::Fixed,
                ScrolledMode::Sticks => WhenScrolled::Sticks,
            };
            changes.set("when_scrolled", Prop::WhenScrolled(when))?;
        }
        Ok(())
    }

    fn change_effects(&self, changes: &mut Changes, document: &Document) -> Result<(), String> {
        let Some(new) = &self.effects else {
            return Ok(());
        };
        let old = &changes.node.effects;
        if !new.is_empty() && effects::describe(old).is_none() {
            return Err(format!(
                "effects: this layer has {}, and a new list would remove that. If you want \
                 this, send an empty list first.",
                effects::names(old)
            ));
        }
        let read = new.iter().map(|effect| effect.read(document));
        let new = read.collect::<Result<Vec<_>, _>>()?;
        let needs_shape = new.iter().any(|effect| effect.kind.needs_shape());
        if needs_shape && changes.node.kind == NodeKind::Group {
            return Err("effects: a group can only have drop shadows and layer blurs".to_owned());
        }
        changes.set("effects", Prop::Effects(new))
    }

    /// What is not named stays, also if the color changes.
    fn change_stroke(&self, changes: &mut Changes, document: &Document) -> Result<(), String> {
        let mut stroke = changes.node.strokes.first().cloned();
        let has_details = self.stroke_width.is_some()
            || self.stroke_position.is_some()
            || self.stroke_dashes.is_some();
        if self.stroke.is_none() && !has_details {
            return Ok(());
        }
        if let Some(color) = &self.stroke {
            stroke = read_color(document, "stroke", color)?.map(|color| match stroke {
                Some(old) => Stroke {
                    fill: Fill::solid(color),
                    ..old
                },
                None => Stroke::border(color, DEFAULT_STROKE_WIDTH),
            });
        }
        if has_details {
            let stroke = stroke.as_mut();
            let stroke = stroke.ok_or("stroke_width: this layer has no stroke")?;
            match self.stroke_width {
                Some(OneOrFour::Four(sides)) => {
                    let has_sides = matches!(
                        changes.node.kind,
                        NodeKind::Frame { .. } | NodeKind::Rectangle
                    );
                    if !has_sides {
                        let error = "stroke_width: only frames and rectangles have four sides";
                        return Err(error.to_owned());
                    }
                    stroke.sides = Some(sides);
                }
                Some(OneOrFour::One(width)) => {
                    stroke.width = width;
                    stroke.sides = None;
                }
                None => {}
            }
            stroke.position = match self.stroke_position {
                None => stroke.position,
                Some(PositionMode::Inside) => StrokePosition::Inside,
                Some(PositionMode::Center) => StrokePosition::Center,
                Some(PositionMode::Outside) => StrokePosition::Outside,
            };
            stroke.dashes = match self.stroke_dashes.as_deref() {
                None => stroke.dashes,
                Some([]) => None,
                Some(&[length, gap]) => Some(Dashes { length, gap }),
                Some(_) => return Err("stroke_dashes: needs two numbers or none".to_owned()),
            };
        }
        let strokes = stroke.into_iter().collect();
        changes.set("stroke_width or stroke_dashes", Prop::Strokes(strokes))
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
                let mut layout = new(Direction::Row);
                let gap = self.gap.unwrap_or(layout.gap.length());
                layout.gap = Gap::Fixed(gap);
                layout.grid = Some(Grid {
                    row_gap: gap,
                    ..Grid::new()
                });
                Some(layout)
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
            let align = &mut layout.align;
            align.horizontal = match self.align_x {
                None => align.horizontal,
                Some(AlignMode::Start) => Align::Start,
                Some(AlignMode::Center) => Align::Center,
                Some(AlignMode::End) => Align::End,
            };
            if let Some(new) = self.align_y {
                align.baseline = new == AlignYMode::Baseline;
                align.vertical = match new {
                    AlignYMode::Baseline => align.vertical,
                    AlignYMode::Start => Align::Start,
                    AlignYMode::Center => Align::Center,
                    AlignYMode::End => Align::End,
                };
            }
            let is_row = layout.direction == Direction::Row && layout.grid.is_none();
            if self.align_y == Some(AlignYMode::Baseline) && !is_row {
                return Err("align_y: baseline needs the layout \"row\"".to_owned());
            }
            match self.wrap {
                Some(true) if !is_row => {
                    return Err("wrap: needs the layout \"row\"".to_owned());
                }
                Some(true) => layout.wrap = layout.wrap.or(Some(layout.gap.length())),
                Some(false) => layout.wrap = None,
                None => {}
            }
            if is_row && let (Some(row_gap), Some(new)) = (&mut layout.wrap, self.row_gap) {
                *row_gap = new;
            }
        } else if self.gap.is_some()
            || self.spread == Some(true)
            || self.padding.is_some()
            || self.align_x.is_some()
            || self.align_y.is_some()
            || self.wrap == Some(true)
        {
            return Err(
                "gap, spread, padding, align_x, align_y and wrap: need a layout".to_owned(),
            );
        }
        self.change_grid(layout.as_mut())?;
        if layout != old {
            // An instance can only have its own distances.
            let is_arranged = old.zip(layout.as_ref());
            let field = match is_arranged {
                Some((old, new)) if old.with_distances(new) == *new => "gap or padding",
                _ => "layout, columns, rows, wrap, align_x or align_y",
            };
            changes.set(field, Prop::Layout(layout))?;
        }
        Ok(())
    }

    fn change_grid(&self, layout: Option<&mut AutoLayout>) -> Result<(), String> {
        let wraps = layout
            .as_ref()
            .is_some_and(|layout| layout.direction == Direction::Row && layout.wrap.is_some());
        let Some(grid) = layout.and_then(|layout| layout.grid.as_mut()) else {
            if self.columns.is_some() || self.rows.is_some() {
                return Err("columns and rows: need the layout \"grid\"".to_owned());
            }
            return match self.row_gap.is_some() && !wraps {
                true => Err("row_gap: needs the layout \"grid\" or wrap: true".to_owned()),
                false => Ok(()),
            };
        };
        if self.spread == Some(true) {
            return Err("spread: a grid has none. Use columns such as \"1fr\".".to_owned());
        }
        if let Some(columns) = &self.columns {
            grid.columns = columns.read("columns")?;
        }
        if let Some(rows) = &self.rows {
            grid.rows = rows.read("rows")?;
        }
        grid.row_gap = self.row_gap.unwrap_or(grid.row_gap);
        Ok(())
    }

    fn change_text(&self, changes: &mut Changes, document: &Document) -> Result<(), String> {
        let style = match self.text_style.as_deref() {
            None => None,
            Some("none") => Some(None),
            Some(id) => {
                let style = ids::read_style(id).and_then(|id| document.style(id));
                let style = style.filter(|style| style.value.kind() == StyleKind::Text);
                let missing = "text_style: there is no text style with this ID. Use list_styles.";
                Some(Some(style.ok_or(missing)?))
            }
        };
        let NodeKind::Text(old) = &changes.node.kind else {
            let is_used = self.text.is_some()
                || self.font.is_some()
                || self.font_size.is_some()
                || self.font_weight.is_some()
                || self.line_height.is_some()
                || self.text_align.is_some()
                || self.italic.is_some()
                || self.letter_spacing.is_some()
                || self.tabular_numbers.is_some()
                || self.max_lines.is_some()
                || self.underline.is_some()
                || self.text_case.is_some()
                || self.list.is_some()
                || self.paragraph_spacing.is_some()
                || style.is_some();
            return match is_used {
                true => Err("text, font and everything after it: only for texts".to_owned()),
                false => Ok(()),
            };
        };
        let mut content = old.clone();
        match style {
            None => {}
            // The look stays, but from now on it belongs to the text.
            Some(None) if changes.node.styles.contains_key(&StyleKind::Text) => {
                changes.set("text_style", Prop::Kind(changes.node.kind.clone()))?;
                changes.set("text_style", Prop::Style(StyleKind::Text, None))?;
            }
            Some(None) => {}
            Some(Some(style)) => {
                // The values stay in the style. This only shows what the text looks like then.
                if let Some(prop) = style.value.prop(&changes.node) {
                    changes.node = changes.node.with(prop);
                }
                if let NodeKind::Text(styled) = &changes.node.kind {
                    content = styled.clone();
                }
            }
        }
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
        content.italic = self.italic.unwrap_or(content.italic);
        content.letter_spacing = self.letter_spacing.unwrap_or(content.letter_spacing);
        content.tabular_numbers = self.tabular_numbers.unwrap_or(content.tabular_numbers);
        content.max_lines = match self.max_lines {
            None => content.max_lines,
            Some(0) => None,
            lines => lines,
        };
        content.underline = self.underline.unwrap_or(content.underline);
        content.case = match self.text_case {
            None => content.case,
            Some(CaseMode::Original) => TextCase::Original,
            Some(CaseMode::Upper) => TextCase::Upper,
            Some(CaseMode::Lower) => TextCase::Lower,
            Some(CaseMode::Title) => TextCase::Title,
        };
        content.list = match self.list {
            None => content.list,
            Some(ListMode::None) => TextList::None,
            Some(ListMode::Bullets) => TextList::Bullets,
            Some(ListMode::Numbers) => TextList::Numbers,
        };
        content.paragraph_spacing = self.paragraph_spacing.unwrap_or(content.paragraph_spacing);
        if let Some(Some(style)) = style {
            let styled = StyleKind::Text.value(&changes.node);
            let wanted = changes
                .node
                .with(Prop::Kind(NodeKind::Text(content.clone())));
            if StyleKind::Text.value(&wanted) != styled {
                return Err(format!(
                    "text_style and font, font_size, font_weight, line_height or letter_spacing: \
                     the style \"{}\" decides them. Leave one of both out.",
                    start(&style.name)
                ));
            }
            let prop = Prop::Style(StyleKind::Text, Some(style.id));
            changes.set("text_style", prop)?;
        }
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
    props: Vec<(&'static str, Prop)>,
}

impl Changes {
    /// `field` tells the agent what to repair.
    fn set(&mut self, field: &'static str, prop: Prop) -> Result<(), String> {
        let checked = prop.check();
        checked.map_err(|error| format!("{field}: {error}"))?;
        self.node = self.node.with(prop.clone());
        self.props.push((field, prop));
        Ok(())
    }

    fn set_text(&mut self, content: TextContent) -> Result<(), String> {
        let kind = NodeKind::Text(content);
        if kind == self.node.kind {
            return Ok(());
        }
        let field = "font_size, font_weight, line_height, letter_spacing or paragraph_spacing";
        self.set(field, Prop::Kind(kind))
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
    let color = Color::from_web(text).ok_or_else(|| {
        format!("{field}: must be #RRGGBB, #RRGGBBAA, the ID of a color variable, or none")
    })?;
    Ok(Some(color))
}
