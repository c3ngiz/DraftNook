//! A scene as a tree of simple parts, which all vector formats share. What a layer needs is
//! decided once here, and each format only has to write the parts down.

use std::collections::BTreeSet;

use draftnook_doc::kurbo::{Affine, BezPath, Rect, Size};
use draftnook_doc::{BlendMode, Color, Fill, FillRule, LineCap, LineJoin, MaskMode, Paint, Stroke};
use draftnook_scene::{Scene, SceneItem, ShapeKind, Siblings, StrokePart};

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
    pub color: Color,
    /// Without a line, the path is filled.
    pub line: Option<Line>,
    pub blend: BlendMode,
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
pub fn drawing(scene: &Scene) -> Option<Drawing> {
    let area = scene.bounds().filter(|area| !area.is_zero_area())?;
    let mut drawer = Drawer {
        scene,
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
                color: Color::hex(0),
                line: None,
                blend: fill.blend,
            };
            parts.extend(self.painted(shape, fill));
        }
        for stroke in item.strokes.iter().filter(|stroke| stroke.fill.visible) {
            parts.extend(self.stroke(item, stroke, to_file));
        }
        for (path, color) in item.text.iter().flat_map(|text| &text.colored) {
            parts.push(Part::Shape(Shape {
                path: to_file * path,
                simple: None,
                fill_rule: FillRule::NonZero,
                color: *color,
                line: None,
                blend: BlendMode::Normal,
            }));
        }
        if item.effects.iter().any(|effect| effect.visible) {
            self.notes.insert("effects");
        }
        parts
    }

    fn painted(&mut self, shape: Shape, fill: &Fill) -> Option<Part> {
        let Paint::Solid(color) = fill.paint else {
            self.notes.insert("gradients and images");
            return None;
        };
        let color = color.with_alpha(color.alpha * fill.opacity as f32);
        let is_empty = shape.path.is_empty() || color.alpha <= 0.0;
        (!is_empty).then_some(Part::Shape(Shape { color, ..shape }))
    }

    fn stroke(&mut self, item: &SceneItem, stroke: &Stroke, to_file: Affine) -> Option<Part> {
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
                    self.notes.insert("some strokes");
                    return None;
                }
            },
        };
        let shape = Shape {
            path: to_file * path,
            simple: None,
            fill_rule,
            color: Color::hex(0),
            line,
            blend: stroke.fill.blend,
        };
        self.painted(shape, &stroke.fill)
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
