//! The properties of a layer, as agents read and write them.

use draftnook_doc::{
    Align, BlendMode, Color, Constraint, Direction, Fill, Gap, MaskMode, Node, NodeKind, Paint,
    Scroll, Sizing, StrokePosition, StyleKind, TextAlign, TextCase, TextContent, TextList, Track,
    WhenScrolled, sizing_of,
};
use draftnook_editor::name_of_text;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::ids;

mod change;
mod effects;
mod gradient;

pub(crate) use change::read_color;
use effects::EffectProps;
use gradient::FillProps;
pub(crate) use gradient::keep_angle;

/// Longer texts are cut, unless the agent asks for exactly this layer.
const SHORT: usize = 300;

/// The properties of a layer in the words of agents. They read the same names that they
/// write. The descriptions of the fields are part of what they learn about the tools.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct Props {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The left side, from that of the parent. Has no effect inside of a parent with a
    /// layout, except with `absolute`.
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
    /// The limits are for a size that is not fixed. 0 removes one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_height: Option<f64>,
    /// The layout of the parent ignores this layer, so `x` and `y` count. For a badge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub absolute: Option<bool>,
    /// What happens if the parent gets wider, for layers that are not in a layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_x: Option<PinMode>,
    /// The same for the height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_y: Option<PinMode>,
    /// In degrees, clockwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<FillProps>,
    /// The color of the outline, like `fill`, but no gradient.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    /// One number, or top, right, bottom and left. `[0, 0, 1, 0]` is a line at the bottom.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<OneOrFour>,
    /// New ones are inside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_position: Option<PositionMode>,
    /// The length of a dash and of a gap. An empty list makes the line solid.
    /// Has no effect with four widths.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_dashes: Option<Vec<f64>>,
    /// One number, or top left, top right, bottom right and bottom left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<OneOrFour>,
    /// Shadows and blurs, from back to front. The list replaces all that the layer has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<EffectProps>>,
    /// From 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    /// How the colors mix with what is behind the layer: `normal`, `multiply`, `screen`,
    /// `overlay`, `soft_light` and the others from CSS. `none` leaves it to the layers inside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
    /// Makes the layer a mask for all layers after it in the same parent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<MaskWord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    /// Protects a layer and everything inside it. To change it, unlock it in the same update.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Only for polygons and stars: how many points they have, from 3 to 60.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<u32>,
    /// Only for frames: how they arrange their children, like flexbox in CSS.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutMode>,
    /// Between the children, or between the columns of a grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Only for grids, like `rows` and `row_gap`. A number for equal columns, or their
    /// sizes: `["1fr", 200, "hug"]`. A new grid has two equal ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Tracks>,
    /// Like `columns`. Without it, rows are as high as their content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<Tracks>,
    /// Between the rows of a grid or of a layout with `wrap`. New ones use `gap` for both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_gap: Option<f64>,
    /// For layers in a grid: column and row, counted from 0, then how many columns and rows
    /// they cover. An empty list, like none, means the next free cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<Vec<u16>>,
    /// Only for the layout `row`: children without enough space continue in another row below.
    /// For tags. Needs a width that does not hug.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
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
    pub align_y: Option<AlignYMode>,
    /// Only for frames: whether they hide what sticks out. New ones do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    /// Only for frames: in which direction somebody can scroll them in the prototype.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<ScrollMode>,
    /// What the layer does when the frame around it is scrolled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when_scrolled: Option<ScrolledMode>,
    /// Only for texts, like all of the following.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The ID of a text style. See list_styles. It decides the font and its size, weight, line
    /// height and letter spacing. With one of these changed or with `none`, the text is
    /// separated from its style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_style: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    /// In percent of the font size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f64>,
    /// All digits get the same width, for numbers in tables and counters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabular_numbers: Option<bool>,
    /// Longer texts end with "…". 0 shows all lines. Needs a `width`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_lines: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    /// Only changes how the text looks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_case: Option<CaseMode>,
    /// What stands in front of each paragraph. A line break starts a new one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<ListMode>,
    /// Between two paragraphs, in addition to the line height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph_spacing: Option<f64>,
}

/// The full list is long, and agents pay for each word. So only `create_layers` has it.
/// Wrong names still get an error that lists the right ones.
pub(crate) fn short_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "object",
        "description": "The same properties as in create_layers.",
    })
}

/// Four sides or corners, or the same number for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "expected one number or a list of four numbers")]
#[schemars(crate = "schemars")]
pub(crate) enum OneOrFour {
    One(f64),
    Four([f64; 4]),
}

impl OneOrFour {
    fn of(all: [f64; 4]) -> Self {
        match all.iter().all(|one| *one == all[0]) {
            true => Self::One(all[0]),
            false => Self::Four(all),
        }
    }

    fn all(self) -> [f64; 4] {
        match self {
            Self::One(one) => [one; 4],
            Self::Four(all) => all,
        }
    }
}

/// The columns or rows of a grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "expected a number of columns or rows, or a list such as [\"1fr\", 200, \"hug\"]"
)]
#[schemars(crate = "schemars")]
pub(crate) enum Tracks {
    Equal(u16),
    Each(Vec<TrackSize>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(crate = "schemars")]
pub(crate) enum TrackSize {
    Fixed(f64),
    /// `1fr` is a share of the free space, and `hug` is as large as the content.
    Word(String),
}

impl Tracks {
    fn of(tracks: &[Track]) -> Self {
        let size = |track: &Track| match track {
            Track::Fixed(size) => TrackSize::Fixed(*size),
            Track::Hug => TrackSize::Word("hug".to_owned()),
            Track::Flexible(_) => TrackSize::Word(track.to_string()),
        };
        Self::Each(tracks.iter().map(size).collect())
    }

    fn read(&self, field: &str) -> Result<Vec<Track>, String> {
        let sizes = match self {
            Self::Equal(count) => return Ok(vec![Track::Flexible(1.0); usize::from(*count)]),
            Self::Each(sizes) => sizes.iter(),
        };
        let read = sizes.map(|size| match size {
            TrackSize::Fixed(size) => Ok(Track::Fixed(*size)),
            TrackSize::Word(word) if word == "hug" => Ok(Track::Hug),
            TrackSize::Word(word) => word.parse().map_err(|_| {
                format!("{field}: every size must be a number, \"hug\", or a share like \"1fr\"")
            }),
        });
        read.collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum PositionMode {
    Inside,
    Center,
    Outside,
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
pub(crate) enum PinMode {
    /// Keeps the distance to the left or top. This is the default.
    Start,
    /// Keeps the distance to the right or bottom.
    End,
    /// Keeps both distances, so the layer grows as well.
    Both,
    Center,
    /// Place and size stay the same part of the parent.
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum LayoutMode {
    None,
    Row,
    Column,
    /// Children go into the cells of `columns` and `rows`.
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
pub(crate) enum AlignYMode {
    Start,
    Center,
    End,
    /// Only for the layout `row`: texts of different sizes stand on the same line, such as a
    /// number and its unit.
    Baseline,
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

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum MaskWord {
    /// It is a normal layer.
    None,
    /// How opaque it is decides what is visible.
    Alpha,
    /// Only its shape counts.
    Outline,
    /// White shows, and black hides.
    Brightness,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum ScrollMode {
    None,
    Vertical,
    Horizontal,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum ScrolledMode {
    Moves,
    /// Stays where it is.
    Fixed,
    /// Moves until it touches the top, and stays there. For the header of a table.
    Sticks,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum CaseMode {
    Original,
    Upper,
    Lower,
    /// Each word starts with a capital letter.
    Title,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
pub(crate) enum ListMode {
    None,
    Bullets,
    Numbers,
}

/// "Soft light" is `soft_light` for agents.
pub(crate) fn blend_word(label: &str) -> String {
    label.to_lowercase().replace(' ', "_")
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
        let [limits_x, limits_y] = node.limits;
        let [pin_x, pin_y] = node.constraints.map(|constraint| match constraint {
            Constraint::Start => None,
            Constraint::End => Some(PinMode::End),
            Constraint::Both => Some(PinMode::Both),
            Constraint::Center => Some(PinMode::Center),
            Constraint::Scale => Some(PinMode::Scale),
        });
        let rotation = node.transform.rotation;
        let mut props = Self {
            name: Some(cut(&node.name)),
            x: Some(short(node.transform.position.x)),
            y: Some(short(node.transform.position.y)),
            width: Some(short(node.size.width)),
            height: Some(short(node.size.height)),
            width_mode,
            height_mode,
            min_width: limits_x.min,
            max_width: limits_x.max,
            min_height: limits_y.min,
            max_height: limits_y.max,
            absolute: node.absolute.then_some(true),
            pin_x,
            pin_y,
            rotation: (rotation != 0.0).then_some(rotation),
            radius: (node.corner_radii != [0.0; 4]).then_some(OneOrFour::of(node.corner_radii)),
            cell: node
                .grid
                .map(|cell| vec![cell.column, cell.row, cell.column_span, cell.row_span]),
            effects: effects::describe(&node.effects).filter(|effects| !effects.is_empty()),
            opacity: (node.opacity < 1.0).then_some(node.opacity),
            blend: node.blend.and_then(|blend| {
                let (_, label) = BlendMode::ALL.iter().find(|(mode, _)| *mode == blend)?;
                Some(blend_word(label))
            }),
            mask: node.mask.map(|mask| match mask {
                MaskMode::Alpha => MaskWord::Alpha,
                MaskMode::Outline => MaskWord::Outline,
                MaskMode::Brightness => MaskWord::Brightness,
            }),
            points: match node.kind {
                NodeKind::Polygon { points } | NodeKind::Star { points, .. } => Some(points),
                _ => None,
            },
            scroll: match node.scroll {
                Scroll::None => None,
                Scroll::Vertical => Some(ScrollMode::Vertical),
                Scroll::Horizontal => Some(ScrollMode::Horizontal),
                Scroll::Both => Some(ScrollMode::Both),
            },
            when_scrolled: match node.when_scrolled {
                WhenScrolled::Moves => None,
                WhenScrolled::Fixed => Some(ScrolledMode::Fixed),
                WhenScrolled::Sticks => Some(ScrolledMode::Sticks),
            },
            visible: (!node.visible).then_some(false),
            locked: node.locked.then_some(true),
            ..Self::default()
        };
        if let [fill] = &node.fills[..] {
            props.fill = FillProps::of(fill, node.size);
        }
        if let [stroke] = &node.strokes[..] {
            props.stroke = color_text(&stroke.fill);
            props.stroke_width = Some(OneOrFour::of(stroke.sides.unwrap_or([stroke.width; 4])));
            props.stroke_position = match stroke.position {
                // Lines have no inside.
                _ if matches!(node.kind, NodeKind::Line { .. }) => None,
                StrokePosition::Inside => None,
                StrokePosition::Center => Some(PositionMode::Center),
                StrokePosition::Outside => Some(PositionMode::Outside),
            };
            props.stroke_dashes = stroke.dashes.map(|dashes| vec![dashes.length, dashes.gap]);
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
            if let Some(grid) = &layout.grid {
                props.columns = Some(Tracks::of(&grid.columns));
                props.rows = (!grid.rows.is_empty()).then(|| Tracks::of(&grid.rows));
                props.row_gap = Some(grid.row_gap);
            }
            let is_row = layout.direction == Direction::Row && layout.grid.is_none();
            if let Some(row_gap) = layout.wrap.filter(|_| is_row) {
                props.wrap = Some(true);
                props.row_gap = Some(row_gap);
            }
            props.padding = (layout.padding != [0.0; 4]).then_some(layout.padding);
            props.align_x = match layout.align.horizontal {
                Align::Start => None,
                Align::Center => Some(AlignMode::Center),
                Align::End => Some(AlignMode::End),
            };
            props.align_y = match layout.align.vertical {
                _ if layout.align.baseline && is_row => Some(AlignYMode::Baseline),
                Align::Start => None,
                Align::Center => Some(AlignYMode::Center),
                Align::End => Some(AlignYMode::End),
            };
        }
        // Always shown, because in other tools the normal value is the opposite.
        if let NodeKind::Frame { clip } = node.kind {
            props.clip = Some(clip);
        }
        if let NodeKind::Text(content) = &node.kind {
            props.text = Some(cut(&content.text));
            let style = node.styles.get(&StyleKind::Text);
            props.text_style = style.map(|style| ids::style(*style));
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
            props.italic = content.italic.then_some(true);
            let spacing = content.letter_spacing;
            props.letter_spacing = (spacing != 0.0).then_some(spacing);
            props.tabular_numbers = content.tabular_numbers.then_some(true);
            props.max_lines = content.max_lines;
            props.underline = content.underline.then_some(true);
            props.text_case = match content.case {
                TextCase::Original => None,
                TextCase::Upper => Some(CaseMode::Upper),
                TextCase::Lower => Some(CaseMode::Lower),
                TextCase::Title => Some(CaseMode::Title),
            };
            props.list = match content.list {
                TextList::None => None,
                TextList::Bullets => Some(ListMode::Bullets),
                TextList::Numbers => Some(ListMode::Numbers),
            };
            let spacing = content.paragraph_spacing;
            props.paragraph_spacing = (spacing != 0.0).then_some(spacing);
        }
        props
    }

    /// Leaves out what a new layer has anyway, so what remains still creates the same layer.
    /// Where a layer hugs its content, like all groups, it has no size of its own. The second
    /// value is how large it is then.
    pub fn without_defaults(mut self, node: &Node, is_instance: bool) -> (Self, Option<[f64; 2]>) {
        self.x = self.x.filter(|x| *x != 0.0);
        self.y = self.y.filter(|y| *y != 0.0);
        // For a new instance, everything else comes from its component.
        if is_instance {
            return (self, None);
        }
        if let NodeKind::Text(content) = &node.kind {
            self.font_weight = self.font_weight.filter(|weight| *weight != 400);
            self.font = self.font.filter(|font| font != TextContent::DEFAULT_FAMILY);
            if name_of_text(&content.text).as_ref() == Some(&node.name) {
                self.name = None;
            }
        }
        let is_group = matches!(node.kind, NodeKind::Group | NodeKind::Boolean { .. });
        let [hugs_x, hugs_y] =
            [self.width_mode, self.height_mode].map(|mode| is_group || mode == Some(SizeMode::Hug));
        if hugs_x {
            (self.width, self.width_mode) = (None, None);
        }
        if hugs_y {
            (self.height, self.height_mode) = (None, None);
        }
        let size = [node.size.width, node.size.height].map(short);
        (self, (hugs_x || hugs_y).then_some(size))
    }
}

/// `None` for everything that is more than one color.
fn color_text(fill: &Fill) -> Option<String> {
    let Paint::Solid(color) = fill.paint else {
        return None;
    };
    match color.variable {
        _ if !fill.visible => None,
        Some(_) if fill.opacity == 1.0 => Some(color_name(color)),
        _ => fill.color().map(|color| color.to_string()),
    }
}

/// The variable that the color comes from, or else its numbers.
fn color_name(color: Color) -> String {
    let variable = color.variable.map(ids::variable);
    variable.unwrap_or_else(|| color.to_string())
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
    let is_described =
        matches!(&node.fills[..], [fill] if FillProps::of(fill, node.size).is_some());
    if !is_described {
        extras.extend(paints("fill", node.fills.iter().collect()));
    }
    let strokes = node.strokes.iter().map(|stroke| &stroke.fill);
    extras.extend(paints("stroke", strokes.collect()));
    if effects::describe(&node.effects).is_none() {
        extras.push(format!("effects: {}", effects::names(&node.effects)));
    }
    extras.extend(node.styles.iter().filter_map(|(kind, style)| {
        let kind = match kind {
            StyleKind::Text => return None,
            kind => style_kind(*kind),
        };
        Some(format!("uses the {kind} style {}", ids::style(*style)))
    }));
    extras
}

pub(crate) fn style_kind(kind: StyleKind) -> &'static str {
    match kind {
        StyleKind::Fills => "fill",
        StyleKind::Text => "text",
        StyleKind::Effects => "effects",
        StyleKind::Guides => "guides",
    }
}
