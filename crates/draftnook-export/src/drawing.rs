//! A scene as a tree of simple parts, which all vector formats share. What a layer needs is
//! decided once here, and each format only has to write the parts down.

use std::collections::BTreeSet;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, BezPath, Rect, Shape as _, Size};
use draftnook_doc::{
    BlendMode, Blur, Color, Effect, EffectKind, Fill, FillRule, Glass, GradientKind, GradientStop,
    ImageMode, LineCap, LineJoin, MaskMode, Paint, Shadow, Stroke,
};
use draftnook_render::{Caster, Pixmap, render, render_drop_shadow};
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
pub struct Abilities<'a> {
    /// Whether this text can have letters instead of shapes.
    pub letters: &'a dyn Fn(&TextLayout) -> bool,
    /// Emoji are letters, too. Otherwise, only these become shapes.
    pub emoji: bool,
    /// Blurry groups. Otherwise, these become pictures.
    pub blurs: bool,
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
    /// Before it is cut and becomes transparent.
    pub blur: Option<Softness>,
    pub parts: Vec<Part>,
}

/// A blur, and everything that it can reach.
pub struct Softness {
    pub deviation: f64,
    pub area: Rect,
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
            blur: None,
            parts,
        }
    }
}

/// `None` if there is nothing to see.
pub fn drawing(scene: &Scene, can: Abilities<'_>) -> Option<Drawing> {
    let area = scene.bounds().filter(|area| !area.is_zero_area())?;
    let mut drawer = Drawer {
        scene,
        can,
        size: area.size(),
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
    can: Abilities<'a>,
    size: Size,
    /// Leads from the page to the file.
    to_file: Affine,
    notes: BTreeSet<&'static str>,
}

impl Drawer<'_> {
    fn siblings(&mut self, mut items: Siblings) -> Vec<Part> {
        let mut parts = vec![];
        while let Some((index, item)) = items.next() {
            let Some(mode) = item.mask else {
                self.layer(index, item, &mut parts);
                continue;
            };
            self.note_blends(items.clone().map(|(_, item)| item));
            let mut group = Group::plain(self.siblings(items));
            if mode == MaskMode::Outline {
                self.outlines(index, item, &mut group.clip);
            } else {
                let mut mask = vec![];
                self.layer(index, item, &mut mask);
                group.mask = Some(Mask {
                    parts: mask,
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

    fn layer(&mut self, index: usize, item: &SceneItem, parts: &mut Vec<Part>) {
        if item.opacity <= 0.0 {
            return;
        }
        parts.extend(self.behind(index, item));
        let blur = item.layer_blur();
        let has_fade = item.mask_fades().next().is_some();
        let can_blur = self.can.blurs;
        let is_soft = |blur: &Blur| can_blur && blur.progress.is_none();
        let inside = if has_fade {
            self.notes.insert("layers with a mask fade are pictures");
            let picture = self.whole(index, item);
            picture.map(Part::Picture).into_iter().collect()
        } else {
            match blur {
                Some(blur) if !is_soft(&blur) => {
                    self.notes.insert("blurred layers are pictures");
                    let picture = self.whole(index, item);
                    picture.map(Part::Picture).into_iter().collect()
                }
                _ => {
                    let mut inside = self.shadows(index, item);
                    inside.extend(self.own(item));
                    if !item.is_combined {
                        inside.extend(self.content(index, item));
                    }
                    inside
                }
            }
        };
        if inside.is_empty() {
            return;
        }
        let blur = (!has_fade)
            .then_some(blur)
            .flatten()
            .filter(is_soft)
            .map(|blur| Softness {
                deviation: blur.deviation(),
                area: self.to_file.transform_rect_bbox(item.extent),
            });
        parts.push(Part::Group(Group {
            name: item.name.clone(),
            opacity: item.opacity,
            blend: item.blend.map(|mode| self.blend(mode)),
            blur,
            ..Group::plain(inside)
        }));
    }

    /// The closest one that all formats know.
    fn blend(&mut self, mode: BlendMode) -> BlendMode {
        match mode {
            BlendMode::LinearBurn => {
                self.notes.insert("linear burn is multiply");
                BlendMode::Multiply
            }
            BlendMode::LinearDodge => {
                self.notes.insert("linear dodge is screen");
                BlendMode::Screen
            }
            mode => mode,
        }
    }

    /// What glass and a background blur make of everything behind the layer.
    ///
    /// shortcut: the picture lies on top of the sharp original, which is still visible where
    /// nothing opaque is behind the layer. Cut a hole into the original if that matters.
    fn behind(&mut self, index: usize, item: &SceneItem) -> Option<Part> {
        let changes = |effect: &Effect| {
            effect.visible
                && matches!(
                    &effect.kind,
                    EffectKind::BackgroundBlur(_) | EffectKind::Glass(_)
                )
        };
        let blurs = item.effects.iter().filter(|effect| changes(effect));
        let reach = blurs.filter_map(|effect| match &effect.kind {
            EffectKind::BackgroundBlur(blur) | EffectKind::Glass(Glass { blur, .. }) => {
                Some(blur.reach())
            }
            _ => None,
        });
        let reach = reach.reduce(f64::max)?;
        let mut items = self.scene.items[..=index].to_vec();
        for around in items.iter_mut().filter(|around| around.end > index) {
            around.end = index + 1;
            // The picture lies inside of these layers, so they change it later.
            around.opacity = 1.0;
            around.blend = None;
            let is_blur = |effect: &Effect| matches!(effect.kind, EffectKind::LayerBlur(_));
            around.effects.retain(|effect| !is_blur(effect));
        }
        let last = items.last_mut()?;
        last.opacity = item.opacity;
        last.fills.clear();
        last.strokes.clear();
        last.mask = None;
        last.effects.retain(changes);
        last.text = item.text.as_ref().map(|text| without_emoji(text));
        let shape = item.painted().bounding_box();
        let area = item.transform.transform_rect_bbox(shape);
        // The blur also needs what is around the layer.
        let picture = self.rendered(items, area.inflate(reach, reach))?;
        self.notes
            .insert("what is behind glass and background blurs is a picture");
        let path = self.to_file * item.transform * item.painted();
        Some(Part::Group(Group {
            clip: vec![(path, item.fill_rule)],
            ..Group::plain(vec![Part::Picture(picture)])
        }))
    }

    /// A picture of a layer together with everything inside it.
    fn whole(&self, index: usize, item: &SceneItem) -> Option<Picture> {
        let mut items = self.scene.items[index..item.end].to_vec();
        for item in &mut items {
            item.end -= index;
        }
        let first = items.first_mut()?;
        first.opacity = 1.0;
        first.blend = None;
        first.mask = None;
        self.rendered(items, item.extent)
    }

    fn shadows(&mut self, index: usize, item: &SceneItem) -> Vec<Part> {
        let mut parts = vec![];
        for effect in item.visible_effects() {
            let EffectKind::DropShadow(shadow) = &effect.kind else {
                continue;
            };
            let soft = self.can.blurs.then(|| self.soft_shadow(item, shadow));
            if let Some(group) = soft.flatten() {
                parts.push(Part::Group(group));
                continue;
            }
            let picture = self.drawn(item.extent, |view, width, height| {
                render_drop_shadow(self.scene, index, shadow, view, [width, height])
            });
            parts.extend(picture.map(Part::Picture));
            self.notes.insert("some shadows are pictures");
        }
        parts
    }

    /// The blurred shape of the layer. `None` if the shadow needs more than that.
    fn soft_shadow(&self, item: &SceneItem, shadow: &Shadow) -> Option<Group> {
        let caster = Caster::of(item);
        if caster == Caster::Content {
            return None;
        }
        let to_file = self.to_file * item.transform;
        let grown = |distance: f64| match distance {
            0.0 => Some(item.painted().clone()),
            distance => item.grown(distance, LineJoin::Miter),
        };
        let outwards = item.outwards();
        let distance = outwards + shadow.spread;
        let place = to_file * Affine::translate(shadow.offset);
        let shape = |path: BezPath, line| {
            Part::Shape(Shape {
                path: place * path,
                simple: None,
                fill_rule: item.fill_rule,
                ink: Ink::Solid(shadow.color.with_alpha(1.0)),
                line,
                blend: BlendMode::Normal,
            })
        };
        let parts = match grown(distance) {
            Some(path) => vec![shape(path, None)],
            None if distance > 0.0 => {
                let edge = Line {
                    width: 2.0 * distance,
                    cap: LineCap::Round,
                    join: LineJoin::Round,
                    dashes: None,
                };
                let path = item.painted();
                vec![shape(path.clone(), None), shape(path.clone(), Some(edge))]
            }
            None => return None,
        };
        let reach = distance.max(0.0) + shadow.reach() - shadow.spread + 1.0;
        let area = item.painted().bounding_box().inflate(reach, reach);
        let area = place.transform_rect_bbox(area);
        let mut clip = vec![];
        if caster == Caster::Transparent {
            // Everything but the layer, through which the shadow would be visible.
            let mut around = area.to_path(0.1);
            around.extend(to_file * grown(outwards)?);
            clip.push((around, FillRule::EvenOdd));
        }
        let deviation = shadow.deviation();
        Some(Group {
            opacity: shadow.color.alpha.into(),
            clip,
            blur: (deviation > 0.0).then_some(Softness { deviation, area }),
            ..Group::plain(parts)
        })
    }

    /// A blend mode only mixes with what is in the same group, and a cut makes a group.
    fn note_blends<'b>(&mut self, mut items: impl Iterator<Item = &'b SceneItem>) -> bool {
        let is_mixed = |mode: BlendMode| !mode.is_normal();
        let mixes = items.any(|item| {
            let strokes = item.strokes.iter().map(|stroke| &stroke.fill);
            item.blend.is_some_and(is_mixed)
                || item
                    .fills
                    .iter()
                    .chain(strokes)
                    .any(|fill| is_mixed(fill.blend))
        });
        if mixes {
            self.notes
                .insert("blend modes do not mix with what is behind a mask or a clipped frame");
        }
        mixes
    }

    fn content(&mut self, index: usize, item: &SceneItem) -> Vec<Part> {
        let children = self.scene.children(index);
        let sticks_out = |extent: Rect| !item.surrounds(extent);
        let is_cut = item.clip && children.clone().any(|(_, child)| sticks_out(child.extent));
        let mut parts = self.siblings(children);
        if !is_cut || parts.is_empty() {
            return parts;
        }
        if self.note_blends(self.scene.items[index + 1..item.end].iter()) {
            // At least the frame itself is there to mix with.
            let mut all = vec![];
            self.fills(item, &mut all);
            all.append(&mut parts);
            parts = all;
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
        if item.texture().is_some() {
            self.notes.insert("layers with a texture are pictures");
            let mut only = item.clone();
            let is_shadow = |effect: &Effect| matches!(effect.kind, EffectKind::DropShadow(_));
            only.effects.retain(|effect| !is_shadow(effect));
            parts.extend(self.picture(only).map(Part::Picture));
        } else {
            self.fills(item, &mut parts);
            self.inner_effects(item, &mut parts);
            for stroke in item.strokes.iter().filter(|stroke| stroke.fill.visible) {
                self.stroke(item, stroke, to_file, &mut parts);
            }
        }
        let shapes = item
            .text
            .iter()
            .filter(|text| !self.can.emoji || !(self.can.letters)(text));
        for (path, color) in shapes.flat_map(|text| &text.colored) {
            parts.push(Part::Shape(Shape {
                path: to_file * path,
                simple: None,
                fill_rule: FillRule::NonZero,
                ink: Ink::Solid(*color),
                line: None,
                blend: BlendMode::Normal,
            }));
        }
        parts
    }

    /// Inner shadows and noise.
    fn inner_effects(&mut self, item: &SceneItem, parts: &mut Vec<Part>) {
        for effect in item.visible_effects() {
            self.notes.insert(match effect.kind {
                EffectKind::InnerShadow(_) => "inner shadows are pictures",
                EffectKind::Noise(_) => "noise is a picture",
                _ => continue,
            });
            let mut only = item.clone();
            only.fills.clear();
            only.strokes.clear();
            only.effects = vec![effect.clone()];
            parts.extend(self.picture(only).map(Part::Picture));
        }
    }

    fn fills(&mut self, item: &SceneItem, parts: &mut Vec<Part>) {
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
            self.paint(item, shape, fill, parts);
        }
    }

    /// Fills `shape`, whose own color does not matter.
    fn paint(&mut self, item: &SceneItem, shape: Shape, fill: &Fill, parts: &mut Vec<Part>) {
        if shape.path.is_empty() || fill.opacity <= 0.0 {
            return;
        }
        let to_file = self.to_file * item.transform;
        let mode = self.blend(fill.blend);
        let blend = Some(mode).filter(|mode| !mode.is_normal());
        if let Some(ink) = ink(fill, item.size, to_file) {
            let text = item.text.as_ref();
            let text = text.filter(|text| (self.can.letters)(text));
            let Some(layout) = text.filter(|_| shape.line.is_none()) else {
                parts.push(Part::Shape(Shape {
                    ink,
                    blend: mode,
                    ..shape
                }));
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
                blend,
                ..Group::plain(text)
            }));
            return;
        }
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
        let is_line = shape.line.is_some();
        only.strokes
            .retain(|stroke| is_line && stroke.fill == *fill);
        only.fills.retain(|other| !is_line && other == fill);
        let strokes = only.strokes.iter_mut().map(|stroke| &mut stroke.fill);
        for fill in strokes.chain(&mut only.fills) {
            fill.blend = BlendMode::Normal;
        }
        if let Some(picture) = self.picture(only) {
            parts.push(Part::Group(Group {
                blend,
                ..Group::plain(vec![Part::Picture(picture)])
            }));
        }
    }

    /// One layer without what lies inside it, drawn like on the canvas.
    fn picture(&self, item: SceneItem) -> Option<Picture> {
        let reach = item.outwards() + item.texture().map_or(0.0, |texture| texture.depth);
        let painted = item.painted().bounding_box().inflate(reach, reach);
        let extent = item.transform.transform_rect_bbox(painted);
        let only = SceneItem {
            opacity: 1.0,
            blend: None,
            mask: None,
            is_combined: true,
            end: 1,
            extent,
            text: item.text.as_ref().map(|text| without_emoji(text)),
            ..item
        };
        self.rendered(vec![only], extent)
    }

    /// Only these items, like on the canvas. `area` is on the page.
    fn rendered(&self, items: Vec<SceneItem>, area: Rect) -> Option<Picture> {
        let scene = Scene {
            background: None,
            items,
            assets: self.scene.assets.clone(),
            patterns: self.scene.patterns.clone(),
        };
        self.drawn(area, |view, width, height| {
            render(&scene, view, width, height)
        })
    }

    /// `area` is on the page, and so is what `draw` draws.
    fn drawn(
        &self,
        area: Rect,
        draw: impl FnOnce(Affine, u32, u32) -> Option<Pixmap>,
    ) -> Option<Picture> {
        // Nothing outside of the file is visible.
        let area = self
            .to_file
            .transform_rect_bbox(area)
            .intersect(self.size.to_rect());
        Picture::drawn(area, |view, width, height| {
            draw(view * self.to_file, width, height)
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

/// The colored parts are added on their own.
fn without_emoji(text: &TextLayout) -> Arc<TextLayout> {
    Arc::new(TextLayout {
        colored: vec![],
        ..text.clone()
    })
}
