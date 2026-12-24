//! A layer: its place, its kind, its fills and strokes.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use kurbo::{Affine, Point, Rect, Size, Vec2};

use serde::{Deserialize, Serialize};

use crate::{
    Annotation, AssetId, AutoLayout, BindTarget, BlendMode, BoardLayer, Color, Component,
    Constraint, Effect, ExportSetting, Gradient, GridPlacement, ImageMode, Instance, Interaction,
    LayoutGuide, Limits, Modes, NodeId, Outline, PageId, Prop, PropertyId, PropertyKind, Ready,
    RulerLines, Scroll, Sizing, StyleId, StyleKind, TextContent, VariableId, WhenScrolled,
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

/// A layer of paint. A layer can have several, one on top of the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fill {
    pub paint: Paint,
    /// From 0 to 1, in addition to the transparency of the paint itself.
    pub opacity: f64,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "BlendMode::is_normal")]
    pub blend: BlendMode,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Paint {
    Solid(Color),
    /// A picture. The document knows its content by this name.
    Image {
        asset: AssetId,
        mode: ImageMode,
    },
    Gradient(Gradient),
    /// Another layer, repeated without an end. If it does not exist anymore, nothing is
    /// painted, and undoing its removal brings the pattern back.
    Pattern {
        source: NodeId,
        /// The gap between the repetitions, in units of the source.
        spacing: f64,
        /// 1 is the size of the source.
        scale: f64,
    },
}

impl Fill {
    pub const PATTERN_SCALE: RangeInclusive<f64> = 0.01..=100.0;

    /// The layer that is repeated.
    pub fn pattern(&self) -> Option<NodeId> {
        match self.paint {
            Paint::Pattern { source, .. } => Some(source),
            _ => None,
        }
    }

    pub const fn solid(color: Color) -> Self {
        Self {
            paint: Paint::Solid(color),
            opacity: 1.0,
            visible: true,
            blend: BlendMode::Normal,
        }
    }

    pub fn gradient(&self) -> Option<&Gradient> {
        match &self.paint {
            Paint::Gradient(gradient) => Some(gradient),
            _ => None,
        }
    }

    /// With the opacity of both the color and the fill. Nothing
    /// else has a single color.
    pub fn color(&self) -> Option<Color> {
        match self.paint {
            Paint::Solid(color) => Some(color.with_alpha(color.alpha * self.opacity as f32)),
            Paint::Image { .. } | Paint::Gradient(_) | Paint::Pattern { .. } => None,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let paint = match &self.paint {
            Paint::Solid(color) => color.is_finite(),
            Paint::Image { mode, .. } => mode.is_valid(),
            Paint::Gradient(gradient) => gradient.is_valid(),
            Paint::Pattern { spacing, scale, .. } => {
                is_length(*spacing) && Self::PATTERN_SCALE.contains(scale)
            }
        };
        paint && (0.0..=1.0).contains(&self.opacity)
    }
}

/// A line along the outline of a layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub fill: Fill,
    pub width: f64,
    #[serde(default)]
    pub cap: LineCap,
    #[serde(default)]
    pub join: LineJoin,
    #[serde(default)]
    pub position: StrokePosition,
    #[serde(default)]
    pub dashes: Option<Dashes>,
    /// The widths of the top, right, bottom and left side, if they differ from `width`.
    /// Only rectangles and frames have sides.
    #[serde(default)]
    pub sides: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dashes {
    pub length: f64,
    pub gap: f64,
}

/// Where a stroke lies on a closed shape. Lines and other open shapes have no inside,
/// so their strokes are always in the center.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StrokePosition {
    Inside,
    #[default]
    Center,
    Outside,
}

/// How an open line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineCap {
    /// Exactly at its last point.
    #[default]
    Butt,
    Round,
    /// Half of the width beyond its last point.
    Square,
}

/// The corners of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineJoin {
    /// Pointed. Very sharp corners are cut off, because their tips would be endless.
    #[default]
    Miter,
    Round,
    Bevel,
}

impl Stroke {
    /// `None` if the sides differ.
    pub fn even_width(&self) -> Option<f64> {
        let sides = self.sides.unwrap_or([self.width; 4]);
        sides
            .iter()
            .all(|side| *side == sides[0])
            .then_some(sides[0])
    }

    /// Lies inside of the shape, so adding it does not make a layer larger.
    pub const fn border(color: Color, width: f64) -> Self {
        let mut stroke = Self::solid(color, width);
        stroke.position = StrokePosition::Inside;
        stroke
    }

    pub const fn solid(color: Color, width: f64) -> Self {
        Self {
            fill: Fill::solid(color),
            width,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            position: StrokePosition::Center,
            dashes: None,
            sides: None,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let is_dash = |dashes: Dashes| {
            is_length(dashes.length) && is_length(dashes.gap) && dashes.length + dashes.gap > 0.0
        };
        self.fill.is_valid()
            && is_length(self.width)
            && self.dashes.is_none_or(is_dash)
            && self.sides.into_iter().flatten().all(is_length)
    }
}

/// Position, rotation and flip of a layer inside its parent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    /// The top left corner before rotating.
    pub position: Point,
    /// Clockwise, in degrees, around the center of the layer.
    pub rotation: f64,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Transform {
    pub fn at(position: Point) -> Self {
        Self {
            position,
            rotation: 0.0,
            flip_x: false,
            flip_y: false,
        }
    }

    pub(crate) fn is_valid(&self) -> bool {
        let numbers = [self.position.x, self.position.y, self.rotation];
        numbers.iter().all(|number| is_length(number.abs()))
    }

    /// The reverse of `to_affine`. Different flips and rotations can look the same, so
    /// the vertical flip is taken from `self`. `affine` must not stretch or skew.
    #[must_use]
    pub fn with_affine(self, affine: Affine, size: Size) -> Self {
        let flip_x = (affine.determinant() < 0.0) != self.flip_y;
        let [a, b, ..] = affine.as_coeffs();
        let sign = if flip_x { -1.0 } else { 1.0 };
        let rotation = (sign * b).atan2(sign * a).to_degrees();
        let half = size.to_vec2() / 2.0;
        let position = affine * half.to_point() - half;
        Self {
            position: Point::new(round(position.x), round(position.y)),
            rotation: round(rotation),
            flip_x,
            flip_y: self.flip_y,
        }
    }

    /// Turned to this angle, which can be written in several ways: 270 becomes -90.
    #[must_use]
    pub fn with_rotation(self, degrees: f64) -> Self {
        let rotation = 180.0 - (180.0 - round(degrees)).rem_euclid(360.0);
        Self { rotation, ..self }
    }

    /// Whether the width still runs from left to right or back.
    pub fn is_upright(self) -> bool {
        self.rotation % 180.0 == 0.0
    }

    /// Where the top left corner of the box lies in the parent. A flip only changes what
    /// is inside of the box.
    pub fn corner(self, size: Size) -> Point {
        let half = size.to_vec2() / 2.0;
        let turned = Affine::rotate(self.rotation.to_radians()) * half.to_point();
        let corner = self.position + half - turned.to_vec2();
        Point::new(round(corner.x), round(corner.y))
    }

    #[must_use]
    pub fn with_corner(self, corner: Point, size: Size) -> Self {
        let position = self.position + (corner - self.corner(size));
        Self { position, ..self }
    }

    /// Converts a point inside the layer, where (0, 0) is its top left corner, into a
    /// point of the parent.
    pub fn to_affine(self, size: Size) -> Affine {
        let center = size.to_vec2() / 2.0;
        let sign = |flip| if flip { -1.0 } else { 1.0 };
        // Read from right to left: move the center to (0, 0), flip, rotate, move back.
        Affine::translate(self.position.to_vec2() + center)
            * Affine::rotate(self.rotation.to_radians())
            * Affine::scale_non_uniform(sign(self.flip_x), sign(self.flip_y))
            * Affine::translate(Vec2::ZERO - center)
    }
}

/// Many small rounding errors would add up to numbers like 89.99999999999999.
fn round(value: f64) -> f64 {
    (value * 1e9).round() / 1e9
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(actual: Point, expected: (f64, f64)) {
        let distance = actual.distance(expected.into());
        assert!(distance < 1e-9, "{actual:?} is not {expected:?}");
    }

    #[test]
    fn a_plain_layer_starts_at_its_position() {
        let affine = Transform::at(Point::new(10.0, 20.0)).to_affine(Size::new(100.0, 40.0));
        assert_near(affine * Point::ZERO, (10.0, 20.0));
        assert_near(affine * Point::new(100.0, 40.0), (110.0, 60.0));
    }

    #[test]
    fn rotation_turns_around_the_center() {
        let transform = Transform {
            rotation: 90.0,
            ..Transform::at(Point::new(10.0, 20.0))
        };
        let affine = transform.to_affine(Size::new(100.0, 40.0));
        assert_near(affine * Point::new(50.0, 20.0), (60.0, 40.0));
        // Turned clockwise, the top left corner is now at the top right.
        assert_near(affine * Point::ZERO, (80.0, -10.0));
        assert_near(affine * Point::new(100.0, 0.0), (80.0, 90.0));
    }

    #[test]
    fn with_affine_reverses_to_affine() {
        let size = Size::new(100.0, 40.0);
        for rotation in [0.0, 30.0, 90.0, -170.0] {
            for (flip_x, flip_y) in [(false, false), (true, false), (false, true), (true, true)] {
                let transform = Transform {
                    position: Point::new(10.0, 20.0),
                    rotation,
                    flip_x,
                    flip_y,
                };
                let affine = transform.to_affine(size);
                assert_eq!(transform.with_affine(affine, size), transform);
            }
        }
    }

    #[test]
    fn four_quarter_turns_lead_back() {
        let size = Size::new(100.0, 40.0);
        let start = Transform::at(Point::new(10.5, 20.0));
        for step in [90.0, 45.0, -30.0] {
            let mut transform = start;
            for _ in 0..(360.0_f64 / step).abs() as usize {
                transform = transform.with_rotation(transform.rotation + step);
                assert!((-180.0..=180.0).contains(&transform.rotation));
                let corner = transform.corner(size);
                assert_near(transform.to_affine(size) * Point::ZERO, corner.into());
                let back = transform.with_corner((5.0, 6.0).into(), size).corner(size);
                assert_near(back, (5.0, 6.0));
            }
            assert_eq!(transform, start);
        }
        assert_eq!(start.with_rotation(270.0).rotation, -90.0);
        assert_eq!(start.with_rotation(-180.0).rotation, 180.0);
        assert_eq!(start.corner(size), start.position);
    }

    #[test]
    fn a_flip_happens_before_the_rotation() {
        let transform = Transform {
            rotation: 90.0,
            flip_x: true,
            ..Transform::at(Point::ZERO)
        };
        let affine = transform.to_affine(Size::new(100.0, 100.0));
        assert_near(affine * Point::ZERO, (100.0, 100.0));
    }
}
