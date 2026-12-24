//! A layer: its place, its kind, its fills and strokes.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use kurbo::{Rect, Size};

use serde::{Deserialize, Serialize};

use crate::{
    Annotation, AutoLayout, BindTarget, BlendMode, BoardLayer, Color, Component, Constraint,
    Effect, ExportSetting, Fill, GridPlacement, Instance, Interaction, LayoutGuide, Limits, Modes,
    NodeId, Outline, PageId, Paint, Prop, PropertyId, PropertyKind, Ready, RulerLines, Scroll,
    Sizing, Stroke, StyleId, StyleKind, TextContent, Transform, VariableId, WhenScrolled,
};

/// One layer. Its ID is not stored here, because the document already files it there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub parent: Parent,
    /// From back to front.
    pub children: Vec<NodeId>,
    pub transform: Transform,
    pub size: Size,
    /// From back to front.
    pub fills: Vec<Fill>,
    /// From back to front, and in front of the fills.
    pub strokes: Vec<Stroke>,
    /// From back to front.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// Only frames use it.
    #[serde(default)]
    pub layout: Option<AutoLayout>,
    /// In the horizontal and the vertical direction. Unless it is fixed, `size` is only
    /// a rest from before.
    #[serde(default)]
    pub sizing: [Sizing; 2],
    #[serde(default)]
    pub limits: [Limits; 2],
    /// Only for frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<LayoutGuide>,
    /// What happens with it in a prototype.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<Interaction>,
    /// Only for frames in a prototype.
    #[serde(default, skip_serializing_if = "Scroll::is_none")]
    pub scroll: Scroll,
    #[serde(default, skip_serializing_if = "WhenScrolled::moves")]
    pub when_scrolled: WhenScrolled,
    /// Notes for developers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
    /// What to say while this slide is shown. Never part of an export.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Only for frames that are not inside of another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<Ready>,
    /// Only for frames directly on a page.
    #[serde(default, skip_serializing_if = "crate::document::no_lines")]
    pub ruler_lines: RulerLines,
    /// Inside of an auto layout, this layer keeps its own place and takes no space.
    #[serde(default)]
    pub absolute: bool,
    /// Only for layers directly inside of a grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<GridPlacement>,
    /// How the layer follows the size of the frame around it, horizontally and vertically.
    #[serde(default)]
    pub constraints: [Constraint; 2],
    /// The files that an export writes.
    #[serde(default)]
    pub exports: Vec<ExportSetting>,
    /// Top left, top right, bottom right, bottom left. They may be larger than the layer
    /// has room for. Drawing limits them, so they return when the layer grows.
    pub corner_radii: [f64; 4],
    /// From 0 to 1. More lets round corners begin softly.
    #[serde(default)]
    pub corner_smoothing: f64,
    pub kind: NodeKind,
    /// Only for frames.
    #[serde(default)]
    pub component: Option<Component>,
    /// The properties of the component around this layer that decide about it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<PropertyKind, PropertyId>,
    /// Makes a frame a set. The components directly inside are its variants, and what they
    /// have in common is stored here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_set: Option<Component>,
    /// Properties that follow a variable. Their own value is only a rest from before, and
    /// counts if the variable is gone.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<BindTarget, VariableId>,
    /// Styles whose values replace those of the layer, like `bindings`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<StyleKind, StyleId>,
    /// The modes for this layer and everything inside it, if they are not those of its
    /// parent. Only frames can choose one.
    #[serde(default, skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    /// From 0 to 1. The layer and everything inside it become transparent together.
    #[serde(default = "opaque")]
    pub opacity: f64,
    /// How the layer and everything inside it look together with what is behind them. `None`
    /// leaves that to each layer inside, so they can still see the colors behind this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<BlendMode>,
    /// Makes the layer a mask: it is not drawn itself, but decides what is visible of the
    /// following layers in the same parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<MaskMode>,
    /// A hidden layer also hides everything inside it.
    pub visible: bool,
    /// A locked layer and everything inside it cannot be selected on the canvas.
    pub locked: bool,
}

/// For files from before layers had an opacity.
fn opaque() -> f64 {
    1.0
}

impl Node {
    /// Its fills, and those of its strokes.
    pub fn paints(&self) -> impl Iterator<Item = &Fill> {
        let strokes = self.strokes.iter().map(|stroke| &stroke.fill);
        self.fills.iter().chain(strokes)
    }

    pub fn paints_mut(&mut self) -> impl Iterator<Item = &mut Fill> {
        let strokes = self.strokes.iter_mut().map(|stroke| &mut stroke.fill);
        self.fills.iter_mut().chain(strokes)
    }

    /// All colors: of fills, strokes, gradients and shadows.
    pub fn colors(&self) -> Vec<Color> {
        let mut colors = vec![];
        self.clone().change_colors(|color| {
            colors.push(color);
            color
        });
        colors
    }

    pub fn change_colors(&mut self, mut change: impl FnMut(Color) -> Color) {
        for fill in self.paints_mut() {
            let shown = fill.color();
            match &mut fill.paint {
                Paint::Solid(color) => {
                    let new = shown.map(&mut change);
                    // The visible color includes the opacity.
                    if new != shown {
                        *color = new.unwrap_or(*color);
                        fill.opacity = 1.0;
                    }
                }
                Paint::Gradient(gradient) => {
                    for stop in &mut gradient.stops {
                        stop.color = change(stop.color);
                    }
                }
                Paint::Image { .. } | Paint::Pattern { .. } => {}
            }
        }
        for effect in &mut self.effects {
            if let Some(color) = effect.kind.color_mut() {
                *color = change(*color);
            }
        }
    }

    /// The colors as they are stored. That of a fill does not include its opacity.
    pub fn colors_mut(&mut self) -> impl Iterator<Item = &mut Color> {
        let strokes = self.strokes.iter_mut().map(|stroke| &mut stroke.fill);
        let paints = self.fills.iter_mut().chain(strokes);
        let paints = paints.flat_map(|fill| match &mut fill.paint {
            Paint::Solid(color) => vec![color],
            Paint::Gradient(gradient) => {
                let stops = gradient.stops.iter_mut();
                stops.map(|stop| &mut stop.color).collect()
            }
            Paint::Image { .. } | Paint::Pattern { .. } => vec![],
        });
        let effects = self.effects.iter_mut();
        paints.chain(effects.filter_map(|effect| effect.kind.color_mut()))
    }

    pub fn new(parent: Parent, name: impl Into<String>, rect: Rect, kind: NodeKind) -> Self {
        Self {
            name: name.into(),
            parent,
            children: vec![],
            transform: Transform::at(rect.origin()),
            size: rect.size(),
            fills: vec![],
            strokes: vec![],
            effects: vec![],
            layout: None,
            sizing: [Sizing::Fixed; 2],
            limits: Default::default(),
            guides: vec![],
            ruler_lines: Default::default(),
            absolute: false,
            grid: None,
            constraints: Default::default(),
            exports: vec![],
            interactions: vec![],
            scroll: Scroll::None,
            when_scrolled: WhenScrolled::Moves,
            annotations: vec![],
            notes: String::new(),
            ready: None,
            corner_radii: [0.0; 4],
            corner_smoothing: 0.0,
            kind,
            component: None,
            component_set: None,
            links: BTreeMap::new(),
            bindings: BTreeMap::new(),
            styles: BTreeMap::new(),
            modes: Modes::new(),
            opacity: 1.0,
            blend: None,
            mask: None,
            visible: true,
            locked: false,
        }
    }

    /// The same layer with another property.
    #[must_use]
    pub fn with(&self, prop: Prop) -> Self {
        let mut node = self.clone();
        prop.swap(&mut node);
        node
    }

    pub fn rectangle(parent: Parent, name: impl Into<String>, rect: Rect, color: Color) -> Self {
        Self::shape(parent, name, rect, color, NodeKind::Rectangle)
    }

    pub fn shape(
        parent: Parent,
        name: impl Into<String>,
        rect: Rect,
        color: Color,
        kind: NodeKind,
    ) -> Self {
        Self {
            fills: vec![Fill::solid(color)],
            ..Self::new(parent, name, rect, kind)
        }
    }

    /// How this layer arranges its children, if it does.
    pub fn auto_layout(&self) -> Option<&AutoLayout> {
        self.layout.as_ref().filter(|_| self.is_frame())
    }

    pub fn is_frame(&self) -> bool {
        matches!(self.kind, NodeKind::Frame { .. })
    }

    /// Whether the corners can be round.
    pub fn has_corners(&self) -> bool {
        matches!(
            self.kind,
            NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Rectangle
        )
    }

    /// A white frame that hides what sticks out of it.
    pub fn frame(parent: Parent, name: impl Into<String>, rect: Rect) -> Self {
        Self {
            fills: vec![Fill::solid(Color::hex(0xFFFFFF))],
            ..Self::new(parent, name, rect, NodeKind::Frame { clip: true })
        }
    }
}

/// Where a layer lies: directly on a page, or inside another layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Parent {
    Page(PageId),
    Node(NodeId),
}

impl Parent {
    /// The layer around it. `None` directly on a page.
    pub fn node(self) -> Option<NodeId> {
        match self {
            Self::Node(id) => Some(id),
            Self::Page(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeKind {
    /// Holds other layers. With `clip`, everything outside its shape is hidden.
    Frame {
        clip: bool,
    },
    /// Holds layers together, but has no look of its own. Its `size` stays zero, see
    /// `Document::measured`.
    Group,
    /// A group whose layers are combined into one shape. Only the operation is saved. The
    /// shape follows from the layers, so they can still be changed.
    Boolean {
        operation: BooleanOperation,
    },
    /// An area that organizes the canvas, with its name as the title. It lies on a page or
    /// in another section, never in a frame, because it is not part of a design.
    Section,
    Rectangle,
    /// Runs along the width of the layer, whose height is 0. Its direction is the rotation
    /// of the layer.
    Line {
        start: LineEnd,
        end: LineEnd,
    },
    /// Its corners lie on the ellipse that fills the layer, and the first one is at the top.
    Polygon {
        points: u32,
    },
    Star {
        points: u32,
        /// How far the inner corners are from the center, from 0 to 1.
        inner_ratio: f64,
    },
    Ellipse {
        /// In degrees, clockwise from the right.
        start: f64,
        /// 360 is the full ellipse. Less leaves out a piece, like a pie.
        sweep: f64,
        /// The size of the hole, from 0 (none) to 1.
        inner_radius: f64,
    },
    Path(Outline),
    Text(TextContent),
    /// Shows a component. It has no children in the document, see `Document::resolved`.
    Instance(Instance),
    /// A note, a connector and everything else that only a whiteboard has.
    Board(BoardLayer),
}

/// How the shapes of several layers become one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BooleanOperation {
    /// What is in any of them.
    Union,
    /// What is in the layer at the back, but in none of the others.
    Subtract,
    /// What is in all of them.
    Intersect,
    /// What is in an odd number of them. For two layers, this leaves out what they share.
    Exclude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEnd {
    Plain,
    Arrow,
}

/// Positions and sizes must stay below this. The canvas is still larger than anyone needs,
/// and no calculation can grow so large that drawing fails.
pub const MAX_LENGTH: f64 = 10_000_000.0;

/// False for infinite numbers and for "not a number", too.
pub(crate) fn is_length(value: f64) -> bool {
    (0.0..=MAX_LENGTH).contains(&value)
}

impl NodeKind {
    /// Whether the size follows from the layers inside, see `Document::measured`.
    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group | Self::Boolean { .. })
    }

    /// How many points polygons and stars can have.
    pub const POINTS: RangeInclusive<u32> = 3..=60;

    pub const FULL_ELLIPSE: Self = Self::Ellipse {
        start: 0.0,
        sweep: 360.0,
        inner_radius: 0.0,
    };

    pub(crate) fn is_valid(&self) -> bool {
        match self {
            Self::Path(outline) => outline.is_valid(),
            Self::Text(content) => content.is_valid(),
            Self::Instance(instance) => instance.is_valid(),
            Self::Board(layer) => layer.is_valid(),
            Self::Frame { .. }
            | Self::Group
            | Self::Boolean { .. }
            | Self::Section
            | Self::Rectangle
            | Self::Line { .. } => true,
            Self::Polygon { points } => Self::POINTS.contains(points),
            Self::Star {
                points,
                inner_ratio,
            } => Self::POINTS.contains(points) && (0.0..=1.0).contains(inner_ratio),
            Self::Ellipse {
                start,
                sweep,
                inner_radius,
            } => {
                is_length(start.abs()) && sweep.abs() <= 360.0 && (0.0..=1.0).contains(inner_radius)
            }
        }
    }
}

/// What of a mask decides how visible the layers after it are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskMode {
    /// How opaque it is.
    Alpha,
    /// Only its shape, no matter which fills it has.
    Outline,
    /// How bright it is. Black hides, and so does nothing at all.
    Brightness,
}
