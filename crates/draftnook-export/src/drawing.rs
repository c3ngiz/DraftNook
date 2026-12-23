//! A scene as a tree of simple parts, which all vector formats share. What a layer needs is
//! decided once here, and each format only has to write the parts down.

use std::collections::BTreeSet;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, BezPath, Rect, Shape as _, Size};
use draftnook_doc::{
    BlendMode, Color, Fill, FillRule, GradientKind, GradientStop, ImageMode, LineCap, LineJoin,
    MaskMode, Paint, Stroke,
};
use draftnook_render::render;
use draftnook_scene::{Scene, SceneItem, ShapeKind, Siblings, StrokePart};
use draftnook_text::TextLayout;

use crate::fallback::Picture;

/// All coordinates start at the top left corner of the file.
pub struct Drawing {
    pub size: Size,
    pub parts: Vec<Part>,
    /// What had to be left out.
    pub notes: BTreeSet<&'static str>,
}

pub enum Part {
    Group(Group),
    Shape(Shape),
    Picture(Picture),
    Text(Text),
}

/// What a format can do.
#[derive(Clone, Copy)]
pub struct Abilities {
    /// Text with letters instead of shapes.
    pub text: bool,
}

/// One layer with everything inside it, or something that is cut.
pub struct Group {
    pub name: String,
    pub opacity: f64,
    /// `None` draws the parts directly on what is behind them.
    pub blend: Option<BlendMode>,
    /// Only what is inside one of these shapes is visible.
    pub clip: Vec<(BezPath, FillRule)>,
    pub mask: Option<Mask>,
    pub parts: Vec<Part>,
}

pub struct Mask {
    pub parts: Vec<Part>,
    pub mode: MaskMode,
    pub area: Rect,
}

pub struct Shape {
    pub path: BezPath,
    /// The same as the path, if there is an easier way to say it.
    pub simple: Option<Simple>,
    pub fill_rule: FillRule,
    pub ink: Ink,
    /// Without a line, the path is filled.
    pub line: Option<Line>,
    pub blend: BlendMode,
}

#[derive(Clone)]
pub enum Ink {
    Solid(Color),
    Gradient(Ramp),
}

/// A gradient. It goes from (0, 0) to (1, 0), or from the center to the edge of a circle with
/// the radius 1.
#[derive(Clone)]
pub struct Ramp {
    pub is_radial: bool,
    /// Sorted, and already with the opacity of the fill.
    pub stops: Vec<GradientStop>,
    /// Leads to the file.
    pub place: Affine,
}

pub struct Text {
    pub layout: Arc<TextLayout>,
    /// Leads from the layer to the file.
    pub place: Affine,
    pub ink: Ink,
}

#[derive(Clone, Copy)]
pub enum Simple {
    Rectangle { rect: Rect, radius: f64 },
    Ellipse(Rect),
}

pub struct Line {
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub dashes: Option<[f64; 2]>,
}

impl Group {
    fn plain(parts: Vec<Part>) -> Self {
        Self {
            name: String::new(),
            opacity: 1.0,
            blend: None,
            clip: vec![],
            mask: None,
            parts,
        }
    }
}

/// `None` if there is nothing to see.
pub fn drawing(scene: &Scene, can: Abilities) -> Option<Drawing> {
    let area = scene.bounds().filter(|area| !area.is_zero_area())?;
    let mut drawer = Drawer {
        scene,
        can,
        to_file: Affine::translate(-area.origin().to_vec2()),
        notes: BTreeSet::new(),
    };
    Some(Drawing {
        size: area.size(),
        parts: drawer.siblings(scene.top_items()),
        notes: drawer.notes,
    })
}

struct Drawer<'a> {
    scene: &'a Scene,
    can: Abilities,
    /// Leads from the page to the file.
    to_file: Affine,
    notes: BTreeSet<&'static str>,
}

impl Drawer<'_> {
    fn siblings(&mut self, mut items: Siblings) -> Vec<Part> {
        let mut parts = vec![];
        while let Some((index, item)) = items.next() {
            let Some(mode) = item.mask else {
                parts.extend(self.layer(index, item).map(Part::Group));
                continue;
            };
            let mut group = Group::plain(self.siblings(items));
            if mode == MaskMode::Outline {
                self.outlines(index, item, &mut group.clip);
            } else {
                group.mask = Some(Mask {
                    parts: self
                        .layer(index, item)
                        .map(Part::Group)
                        .into_iter()
                        .collect(),
                    mode,
                    area: self.to_file.transform_rect_bbox(item.extent),
                });
            }
            parts.push(Part::Group(group));
            break;
        }
        parts
    }

    /// The shapes of a layer and of everything inside it.
    fn outlines(&self, index: usize, item: &SceneItem, shapes: &mut Vec<(BezPath, FillRule)>) {
        let path = self.to_file * item.transform * item.painted();
        shapes.push((path, item.fill_rule));
        if !item.clip && !item.is_combined {
            for (index, child) in self.scene.children(index) {
                self.outlines(index, child, shapes);
            }
        }
    }

    fn layer(&mut self, index: usize, item: &SceneItem) -> Option<Group> {
        if item.opacity <= 0.0 {
            return None;
        }
        let mut parts = self.own(item);
        if !item.is_combined {
            parts.extend(self.content(index, item));
        }
        (!parts.is_empty()).then(|| Group {
            name: item.name.clone(),
            opacity: item.opacity,
            blend: item.blend,
            ..Group::plain(parts)
        })
    }

    fn content(&mut self, index: usize, item: &SceneItem) -> Vec<Part> {
        let children = self.scene.children(index);
        let sticks_out = |extent: Rect| !item.surrounds(extent);
        let is_cut = item.clip && children.clone().any(|(_, child)| sticks_out(child.extent));
        let parts = self.siblings(children);
        if !is_cut || parts.is_empty() {
            return parts;
        }
        let path = self.to_file * item.transform * &item.path;
        vec![Part::Group(Group {
            clip: vec![(path, item.fill_rule)],
            ..Group::plain(parts)
        })]
    }

    /// Everything but what lies inside the layer.
    fn own(&mut self, item: &SceneItem) -> Vec<Part> {
        let mut parts = vec![];
        let to_file = self.to_file * item.transform;
        for fill in item.fills.iter().filter(|fill| fill.visible) {
            let shape = Shape {
                path: to_file * item.painted(),
                simple: simple(item, to_file),
                fill_rule: item.fill_rule,
                ink: Ink::Solid(Color::hex(0)),
                line: None,
                blend: fill.blend,
            };
            self.paint(item, shape, fill, &mut parts);
        }
        for stroke in item.strokes.iter().filter(|stroke| stroke.fill.visible) {
            self.stroke(item, stroke, to_file, &mut parts);
        }
        let colored = item.text.iter().flat_map(|text| &text.colored);
        // As text, an emoji is one of the letters.
        for (path, color) in colored.filter(|_| !self.can.text) {
            parts.push(Part::Shape(Shape {
                path: to_file * path,
                simple: None,
                fill_rule: FillRule::NonZero,
                ink: Ink::Solid(*color),
                line: None,
                blend: BlendMode::Normal,
            }));
        }
        if item.effects.iter().any(|effect| effect.visible) {
            self.notes.insert("effects are missing");
        }
        parts
    }

    /// Fills `shape`, whose own color does not matter.
    fn paint(&mut self, item: &SceneItem, shape: Shape, fill: &Fill, parts: &mut Vec<Part>) {
        if shape.path.is_empty() || fill.opacity <= 0.0 {
            return;
        }
        let to_file = self.to_file * item.transform;
        if let Some(ink) = ink(fill, item.size, to_file) {
            let text = item.text.as_ref().filter(|_| self.can.text);
            let Some(layout) = text.filter(|_| shape.line.is_none()) else {
                parts.push(Part::Shape(Shape { ink, ..shape }));
                return;
            };
            let mut text = vec![Part::Text(Text {
                layout: Arc::clone(layout),
                place: to_file,
                ink: ink.clone(),
            })];
            let lines = layout.decoration();
            if !lines.is_empty() {
                text.push(Part::Shape(Shape {
                    path: to_file * lines,
                    simple: None,
                    ink,
                    blend: BlendMode::Normal,
                    ..shape
                }));
            }
            parts.push(Part::Group(Group {
                blend: Some(fill.blend).filter(|blend| !blend.is_normal()),
                ..Group::plain(text)
            }));
            return;
        }
        let blend = Some(fill.blend).filter(|blend| !blend.is_normal());
        let picture = match &fill.paint {
            Paint::Image { asset, mode } if shape.line.is_none() => {
                let Some(asset) = self.scene.assets.get(asset) else {
                    return;
                };
                let size = Size::new(asset.width.into(), asset.height.into());
                let area = mode.area(size, item.size);
                match mode {
                    ImageMode::Tile { .. } => None,
                    _ if area.is_zero_area() => return,
                    _ => Picture::of_asset(asset, area, to_file),
                }
            }
            _ => None,
        };
        if let Some(picture) = picture {
            parts.push(Part::Group(Group {
                opacity: fill.opacity,
                blend,
                clip: vec![(shape.path, shape.fill_rule)],
                ..Group::plain(vec![Part::Picture(picture)])
            }));
            return;
        }
        self.notes.extend(match &fill.paint {
            Paint::Solid(_) => None,
            Paint::Gradient(gradient) => match gradient.kind {
                GradientKind::Angular => Some("angular gradients are pictures"),
                GradientKind::Diamond => Some("diamond gradients are pictures"),
                GradientKind::Linear | GradientKind::Radial => None,
            },
            Paint::Image { .. } => Some("repeated images and images in strokes are one picture"),
            Paint::Pattern { .. } => Some("patterns are pictures"),
        });
        let mut only = item.clone();
        only.effects.clear();
        only.strokes
            .retain(|stroke| shape.line.is_some() && stroke.fill == *fill);
        only.fills
            .retain(|other| shape.line.is_none() && other == fill);
        for fill in only.strokes.iter_mut().map(|stroke| &mut stroke.fill) {
            fill.blend = BlendMode::Normal;
        }
        only.fills
            .iter_mut()
            .for_each(|fill| fill.blend = BlendMode::Normal);
        if let Some(picture) = self.picture(only) {
            parts.push(Part::Group(Group {
                blend,
                ..Group::plain(vec![Part::Picture(picture)])
            }));
        }
    }

    /// One layer without what lies inside it, drawn like on the canvas.
    fn picture(&self, item: SceneItem) -> Option<Picture> {
        let reach = item.outwards();
        let painted = item.painted().bounding_box().inflate(reach, reach);
        let extent = item.transform.transform_rect_bbox(painted);
        let scene = Scene {
            background: None,
            items: vec![SceneItem {
                opacity: 1.0,
                blend: None,
                mask: None,
                is_combined: true,
                end: 1,
                extent,
                text: item.text.map(|text| {
                    Arc::new(TextLayout {
                        colored: vec![],
                        ..Arc::unwrap_or_clone(text)
                    })
                }),
                ..item
            }],
            assets: self.scene.assets.clone(),
            patterns: self.scene.patterns.clone(),
        };
        let area = self.to_file.transform_rect_bbox(extent);
        Picture::drawn(area, |view, width, height| {
            render(&scene, view * self.to_file, width, height)
        })
    }

    fn stroke(
        &mut self,
        item: &SceneItem,
        stroke: &Stroke,
        to_file: Affine,
        parts: &mut Vec<Part>,
    ) {
        let shape = item.stroke_shape(stroke);
        let mut fill_rule = FillRule::NonZero;
        let (path, line) = match shape.part {
            StrokePart::All => {
                let line = Line {
                    width: shape.width,
                    cap: stroke.cap,
                    join: stroke.join,
                    dashes: stroke.dashes.map(|dashes| [dashes.length, dashes.gap]),
                };
                (shape.path.into_owned(), Some(line))
            }
            StrokePart::Area => {
                fill_rule = FillRule::EvenOdd;
                (shape.path.into_owned(), None)
            }
            // Vector formats only know lines in the center, so the area is filled instead.
            StrokePart::Inside | StrokePart::Outside => match item.stroke_area(stroke) {
                Some(area) => (area, None),
                None => {
                    self.notes.insert("some strokes are missing");
                    return;
                }
            },
        };
        let shape = Shape {
            path: to_file * path,
            simple: None,
            fill_rule,
            ink: Ink::Solid(Color::hex(0)),
            line,
            blend: stroke.fill.blend,
        };
        self.paint(item, shape, &stroke.fill, parts);
    }
}

/// Only for layers that are not turned.
fn simple(item: &SceneItem, to_file: Affine) -> Option<Simple> {
    let offset = to_file.translation();
    if to_file != Affine::translate(offset) {
        return None;
    }
    let rect = item.size.to_rect() + offset;
    match item.kind {
        _ if item.text.is_some() => None,
        ShapeKind::Rectangle(corners) => {
            let radius = corners.even_radius()?;
            Some(Simple::Rectangle { rect, radius })
        }
        ShapeKind::Ellipse => Some(Simple::Ellipse(rect)),
        _ => None,
    }
}

/// `None` for what is no simple color or gradient.
fn ink(fill: &Fill, layer: Size, to_file: Affine) -> Option<Ink> {
    let faded = |color: Color| color.with_alpha(color.alpha * fill.opacity as f32);
    let gradient = match &fill.paint {
        Paint::Solid(color) => return Some(Ink::Solid(faded(*color))),
        Paint::Gradient(gradient) => gradient,
        _ => return None,
    };
    let is_radial = match gradient.kind {
        GradientKind::Linear => false,
        GradientKind::Radial => true,
        GradientKind::Angular | GradientKind::Diamond => return None,
    };
    let place = to_file * gradient.to_layer(layer);
    let stops = gradient.stops.iter().map(|stop| GradientStop {
        color: faded(stop.color),
        ..*stop
    });
    let stops = Vec::from_iter(stops);
    // Without a length, everything lies behind its end.
    if place.determinant().abs() < 1e-9 {
        return stops.last().map(|stop| Ink::Solid(stop.color));
    }
    Some(Ink::Gradient(Ramp {
        is_radial,
        stops,
        place,
    }))
}
