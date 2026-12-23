//! Draws a scene into pixels.

mod blur;
mod cache;
mod glass;
mod gradient;
mod grain;
mod image;
mod merge;
mod pattern;
mod shadow;

use blur::{Outside, blurred_part, draw_blurred, reach};
use draftnook_doc::kurbo::{Affine, BezPath, Line, PathEl, Point, Rect, Shape, Size};
use draftnook_doc::{
    Blur, Color, EffectKind, Fill, GradientKind, ImageMode, LineCap, LineJoin, MaskMode, Paint,
    Stroke,
};
use draftnook_scene::{Scene, SceneItem, Siblings, StrokePart, StrokeShape};
use merge::{Merge, draw_apart, draw_cut};
use tiny_skia::{
    FillRule, FilterQuality, Mask, MaskType, Path, PathBuilder, Pattern, PixmapPaint, SpreadMode,
    Transform,
};

/// The picture type. Its colors are already multiplied by their alpha.
pub use tiny_skia::{Pixmap, PremultipliedColorU8};

/// Puts a picture in front of one color.
pub fn on_color(picture: &Pixmap, background: Color) -> Option<Pixmap> {
    let mut result = Pixmap::new(picture.width(), picture.height())?;
    result.fill(color(background, 1.0)?);
    let paint = tiny_skia::PixmapPaint::default();
    result.draw_pixmap(0, 0, picture.as_ref(), &paint, Transform::identity(), None);
    Some(result)
}

/// tiny-skia panics if an outline is much farther outside of the picture than this.
const MAX_PIXELS: f64 = 1e8;
/// The length of a dash and its gap, in pixels.
const MIN_DASHES: f64 = 0.5;

/// Larger strokes would take seconds, and this already covers every picture.
const MAX_STROKE: f64 = 1e5;

/// Like `render`, but in front of the color of the page. Blend modes need it.
pub fn render_page(scene: &Scene, view: Affine, width: u32, height: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    if let Some(background) = scene.background {
        pixmap.fill(color(background, 1.0)?);
    }
    draw(&mut pixmap, scene, scene.top_items(), view);
    Some(pixmap)
}

/// Draws the part of the page that `view` moves into a picture of this size, on a
/// transparent background. Returns `None` if the picture would have no pixels or is too
/// large for the memory.
pub fn render(scene: &Scene, view: Affine, width: u32, height: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    draw(&mut pixmap, scene, scene.top_items(), view);
    Some(pixmap)
}

/// `view` converts page coordinates into pixels of this picture.
fn draw(pixmap: &mut Pixmap, scene: &Scene, mut items: Siblings, view: Affine) {
    while let Some((index, item)) = items.next() {
        let Some(mode) = item.mask else {
            draw_layer(pixmap, scene, index, item, view);
            continue;
        };
        // All others are drawn into a picture of their own. If there is another mask among
        // them, they are cut by both.
        let extent = view.transform_rect_bbox(item.extent);
        draw_cut(pixmap, extent, view, |layer, view| {
            draw(layer, scene, items, view);
            mask(layer, scene, index, item, mode, view)
        });
        return;
    }
}

/// How much of each pixel in `layer` stays visible.
fn mask(
    layer: &Pixmap,
    scene: &Scene,
    index: usize,
    item: &SceneItem,
    mode: MaskMode,
    view: Affine,
) -> Option<Mask> {
    let (width, height) = (layer.width(), layer.height());
    let kind = match mode {
        MaskMode::Outline => {
            let mut mask = Mask::new(width, height)?;
            add_shapes(&mut mask, scene, index, item, view);
            return Some(mask);
        }
        MaskMode::Alpha => MaskType::Alpha,
        MaskMode::Brightness => MaskType::Luminance,
    };
    let mut picture = Pixmap::new(width, height)?;
    draw_layer(&mut picture, scene, index, item, view);
    Some(Mask::from_pixmap(picture.as_ref(), kind))
}

fn add_shapes(mask: &mut Mask, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    if let Some(path) = outline(item.painted(), view * item.transform) {
        mask.fill_path(&path, fill_rule(item), true, Transform::identity());
    }
    if !item.clip && !item.is_combined {
        for (index, child) in scene.children(index) {
            add_shapes(mask, scene, index, child, view);
        }
    }
}

fn draw_layer(pixmap: &mut Pixmap, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    let extent = view.transform_rect_bbox(item.extent);
    if !extent.overlaps(visible(pixmap)) || item.opacity <= 0.0 {
        return;
    }
    draw_behind(pixmap, item, view);
    let blur = item.layer_blur();
    if item.opacity >= 1.0 && item.blend.is_none() && blur.is_none() {
        return draw_item(pixmap, scene, index, item, view);
    }
    // Everything becomes transparent together. Otherwise, the back of the layer would
    // shine through its front.
    let merge = Merge {
        opacity: item.opacity,
        blend: item.blend.unwrap_or_default(),
    };
    draw_apart(pixmap, extent, merge, view, |layer, view| {
        let Some(blur) = blur else {
            return draw_item(layer, scene, index, item, view);
        };
        let extent = view.transform_rect_bbox(item.extent);
        let deviation = blur.deviation() * view.determinant().abs().sqrt();
        let strength = (deviation, blur_line(item, &blur, view));
        draw_blurred(layer, extent, strength, view, |picture, view| {
            draw_item(picture, scene, index, item, view);
        });
    });
}

/// Blurs what is already in the picture, but only inside of the shape of the layer.
fn draw_behind(pixmap: &mut Pixmap, item: &SceneItem, view: Affine) {
    let effects = item.effects.iter().filter(|effect| effect.visible);
    let blurs = effects.filter_map(|effect| match effect.kind {
        EffectKind::BackgroundBlur(blur) if blur.blur > 0.0 => Some((blur, None)),
        EffectKind::Glass(glass) => Some((glass.blur, Some(glass))),
        _ => None,
    });
    for (blur, glass) in blurs {
        let shape = (view * item.transform).transform_rect_bbox(item.painted().bounding_box());
        let area = shape.intersect(visible(pixmap));
        let scale = view.determinant().abs().sqrt();
        let deviation = blur.deviation() * scale;
        let reach = reach(deviation);
        let around = area.inflate(reach, reach);
        let around = around.intersect(visible(pixmap)).expand();
        let line = blur_line(item, &blur, view);
        let part = blurred_part(pixmap, around, deviation, line, Outside::Unknown);
        let Some(mut blurred) = part else {
            continue;
        };
        if let Some(glass) = glass.filter(|glass| glass.strength > 0.0 && glass.depth > 0.0)
            && let Some(path) = outline(item.painted(), view * item.transform)
            && let Some(bent) =
                glass::bend(&blurred, around, (&path, fill_rule(item)), &glass, scale)
        {
            blurred = bent;
        }
        draw_cut(pixmap, area, view, |layer, view| {
            let to_layer =
                (view * item.transform).transform_rect_bbox(item.painted().bounding_box());
            let offset = (to_layer.origin() - shape.origin()).round();
            let paint = PixmapPaint {
                blend_mode: tiny_skia::BlendMode::Source,
                ..Default::default()
            };
            let transform = Transform::identity();
            let place = around.origin() + offset;
            let (x, y) = (place.x as i32, place.y as i32);
            layer.draw_pixmap(x, y, blurred.as_ref(), &paint, transform, None);
            let path = outline(item.painted(), view * item.transform)?;
            let mut mask = Mask::new(layer.width(), layer.height())?;
            mask.fill_path(&path, fill_rule(item), true, transform);
            for value in mask.data_mut() {
                *value = (f64::from(*value) * item.opacity).round() as u8;
            }
            Some(mask)
        });
    }
}

/// Where a progressive blur starts and ends, in pixels.
fn blur_line(item: &SceneItem, blur: &Blur, view: Affine) -> Option<Line> {
    let progress = blur.progress?;
    let to_pixels = view * item.transform;
    let size = item.size;
    let place = to_pixels * Affine::scale_non_uniform(size.width, size.height);
    Some(Line::new(place * progress.start, place * progress.end))
}

fn visible(pixmap: &Pixmap) -> Rect {
    Rect::new(0.0, 0.0, pixmap.width().into(), pixmap.height().into())
}

fn draw_item(pixmap: &mut Pixmap, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    for effect in item.effects.iter().filter(|effect| effect.visible) {
        if let EffectKind::DropShadow(shadow) = &effect.kind {
            shadow::drop_shadow(pixmap, scene, index, shadow, view);
        }
    }
    draw_content(pixmap, scene, index, item, view);
}

/// Everything but the drop shadows of the layer.
fn draw_content(pixmap: &mut Pixmap, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    let path = outline(item.painted(), view * item.transform);
    if let Some(texture) = item.texture() {
        let extent = view.transform_rect_bbox(item.extent);
        let views = (view, item.transform);
        grain::draw_rough(pixmap, extent, &texture, views, |layer, view| {
            if let Some(path) = outline(item.painted(), view * item.transform) {
                draw_paint(layer, scene, item, &path, view);
            }
        });
    } else if let Some(path) = &path {
        draw_paint(pixmap, scene, item, path, view);
    }
    for (shape, color) in item.text.iter().flat_map(|text| &text.colored) {
        if let Some(path) = outline(shape, view * item.transform)
            && let Some(paint) = solid(*color, 1.0)
        {
            let transform = Transform::identity();
            pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
        }
    }
    if item.is_combined {
        return;
    }
    let children = scene.children(index);
    if !item.clip || !needs_clip(item, children.clone(), view, visible(pixmap)) {
        draw(pixmap, scene, children, view);
    } else if let Some(path) = path {
        let extent = view.transform_rect_bbox(item.extent);
        draw_cut(pixmap, extent, view, |layer, layer_view| {
            draw(layer, scene, children, layer_view);
            // Cuts away what is outside of the frame.
            let to_layer = (layer_view * view.inverse()).translation();
            let to_layer = Transform::from_translate(to_layer.x as f32, to_layer.y as f32);
            let mut mask = Mask::new(layer.width(), layer.height())?;
            mask.fill_path(&path, FillRule::Winding, true, to_layer);
            Some(mask)
        });
    }
}

fn draw_paint(pixmap: &mut Pixmap, scene: &Scene, item: &SceneItem, path: &Path, view: Affine) {
    // The points are already in pixels, so nothing is left to transform.
    let transform = Transform::identity();
    let extent = view.transform_rect_bbox(item.extent);
    let rule = fill_rule(item);
    let merge = |fill: &Fill| Merge {
        blend: fill.blend,
        ..Merge::ON_TOP
    };
    for fill in item.fills.iter().filter(|fill| fill.visible) {
        if fill.blend.is_normal() {
            draw_fill(pixmap, scene, item, fill, path, view);
            continue;
        }
        draw_apart(pixmap, extent, merge(fill), view, |layer, view| {
            if let Some(path) = outline(item.painted(), view * item.transform) {
                draw_fill(layer, scene, item, fill, &path, view);
            }
        });
    }
    for effect in item.effects.iter().filter(|effect| effect.visible) {
        match &effect.kind {
            EffectKind::InnerShadow(shadow) => shadow::inner_shadow(pixmap, item, shadow, view),
            EffectKind::Noise(noise) => {
                draw_apart(pixmap, extent, Merge::ON_TOP, view, |layer, view| {
                    let to_pixels = view * item.transform;
                    grain::noise(layer, noise, to_pixels);
                    let path = outline(item.painted(), to_pixels);
                    let mask = Mask::new(layer.width(), layer.height());
                    if let (Some(path), Some(mut mask)) = (path, mask) {
                        mask.fill_path(&path, rule, true, transform);
                        layer.apply_mask(&mask);
                    }
                });
            }
            _ => {}
        }
    }
    for stroke in item.strokes.iter().filter(|stroke| stroke.fill.visible) {
        let shape = item.stroke_shape(stroke);
        let is_whole = matches!(shape.part, StrokePart::All | StrokePart::Area);
        if is_whole && stroke.fill.blend.is_normal() {
            draw_stroke(pixmap, scene, item, stroke, &shape, view);
            continue;
        }
        draw_apart(pixmap, extent, merge(&stroke.fill), view, |layer, view| {
            draw_stroke(layer, scene, item, stroke, &shape, view);
            if is_whole {
                return;
            }
            let path = outline(item.painted(), view * item.transform);
            let mask = Mask::new(layer.width(), layer.height());
            if let (Some(path), Some(mut mask)) = (path, mask) {
                mask.fill_path(&path, rule, true, transform);
                if shape.part == StrokePart::Outside {
                    mask.invert();
                }
                layer.apply_mask(&mask);
            }
        });
    }
}

/// `path` is the outline of the layer in pixels.
fn draw_fill(
    pixmap: &mut Pixmap,
    scene: &Scene,
    item: &SceneItem,
    fill: &Fill,
    path: &Path,
    view: Affine,
) {
    let transform = Transform::identity();
    let rule = fill_rule(item);
    let place = Place::new(pixmap, item, view);
    with_paint(scene, item, fill, &place, |paint, area| {
        let Some(area) = area.filter(|area| !covers(*area, item)) else {
            pixmap.fill_path(path, paint, rule, transform, None);
            return;
        };
        // The picture is smaller than the layer. Only where both are is something drawn.
        let area = outline(&area.to_path(0.1), view * item.transform);
        let mask = Mask::new(pixmap.width(), pixmap.height());
        if let (Some(area), Some(mut mask)) = (area, mask) {
            mask.fill_path(path, rule, true, transform);
            pixmap.fill_path(&area, paint, FillRule::Winding, transform, Some(&mask));
        }
    });
}

fn draw_stroke(
    pixmap: &mut Pixmap,
    scene: &Scene,
    item: &SceneItem,
    stroke: &Stroke,
    shape: &StrokeShape,
    view: Affine,
) {
    let Some(path) = outline(&shape.path, view * item.transform) else {
        return;
    };
    let place = Place::new(pixmap, item, view);
    let transform = Transform::identity();
    if shape.part == StrokePart::Area {
        with_paint(scene, item, &stroke.fill, &place, |paint, _| {
            pixmap.fill_path(&path, paint, FillRule::EvenOdd, transform, None);
        });
        return;
    }
    let scale = view.determinant().abs().sqrt();
    let width = shape.width * scale;
    // Nobody can see dashes this small, but there would be millions of them.
    let dashes = stroke
        .dashes
        .map(|dashes| [dashes.length * scale, dashes.gap * scale]);
    let dashes = dashes.filter(|[length, gap]| length + gap >= MIN_DASHES);
    let line = tiny_skia::Stroke {
        width: width.min(MAX_STROKE) as f32,
        line_cap: cap(stroke.cap),
        line_join: match stroke.join {
            LineJoin::Miter => tiny_skia::LineJoin::Miter,
            LineJoin::Round => tiny_skia::LineJoin::Round,
            LineJoin::Bevel => tiny_skia::LineJoin::Bevel,
        },
        dash: dashes
            .and_then(|dashes| tiny_skia::StrokeDash::new(dashes.map(|x| x as f32).to_vec(), 0.0)),
        ..Default::default()
    };
    with_paint(scene, item, &stroke.fill, &place, |paint, _| {
        pixmap.stroke_path(&path, paint, &line, transform, None);
    });
}

fn cap(cap: LineCap) -> tiny_skia::LineCap {
    match cap {
        LineCap::Butt => tiny_skia::LineCap::Butt,
        LineCap::Round => tiny_skia::LineCap::Round,
        LineCap::Square => tiny_skia::LineCap::Square,
    }
}

fn fill_rule(item: &SceneItem) -> FillRule {
    match item.fill_rule {
        draftnook_doc::FillRule::NonZero => FillRule::Winding,
        draftnook_doc::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

fn covers(area: Rect, item: &SceneItem) -> bool {
    let shape = item.painted().bounding_box();
    // Rounding errors are not worth a mask.
    area.inflate(1e-6, 1e-6).union(shape) == area.inflate(1e-6, 1e-6)
}

/// Clipping costs time, and usually nothing sticks out of the frame, or its edges are
/// not visible.
fn needs_clip(item: &SceneItem, children: Siblings, view: Affine, visible: Rect) -> bool {
    let extents = children.map(|(_, child)| child.extent);
    let Some(content) = extents.reduce(|all, child| all.union(child)) else {
        return false;
    };
    let on_page = view.inverse().transform_rect_bbox(visible);
    !item.surrounds(content.intersect(on_page))
}

/// kurbo calculates with f64 and tiny-skia with f32. Transforming first keeps layers
/// sharp that are far away from the origin and zoomed in.
fn outline(shape: &BezPath, transform: Affine) -> Option<Path> {
    let pixel = |point: Point| {
        let point = transform * point;
        let limit = |value: f64| value.clamp(-MAX_PIXELS, MAX_PIXELS) as f32;
        (limit(point.x), limit(point.y))
    };
    let mut path = PathBuilder::new();
    for element in shape.elements() {
        match *element {
            PathEl::MoveTo(to) => {
                let (x, y) = pixel(to);
                path.move_to(x, y);
            }
            PathEl::LineTo(to) => {
                let (x, y) = pixel(to);
                path.line_to(x, y);
            }
            PathEl::QuadTo(control, to) => {
                let ((x1, y1), (x, y)) = (pixel(control), pixel(to));
                path.quad_to(x1, y1, x, y);
            }
            PathEl::CurveTo(first, second, to) => {
                let ((x1, y1), (x2, y2), (x, y)) = (pixel(first), pixel(second), pixel(to));
                path.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathEl::ClosePath => path.close(),
        }
    }
    path.finish()
}

/// Where a layer appears in the picture.
struct Place {
    /// Leads from the page to the pixels.
    view: Affine,
    /// The visible part of what the layer can cover, in whole pixels.
    covered: Rect,
}

impl Place {
    fn new(pixmap: &Pixmap, item: &SceneItem, view: Affine) -> Self {
        let extent = view.transform_rect_bbox(item.extent);
        let covered = extent.intersect(visible(pixmap)).expand();
        Self { view, covered }
    }
}

/// Calls `draw` with the paint, unless it cannot be seen. For a picture that is not
/// repeated, also with the area of the layer that it covers. A closure, because the paint
/// borrows the picture, which is only kept until the end.
fn with_paint(
    scene: &Scene,
    item: &SceneItem,
    fill: &Fill,
    place: &Place,
    draw: impl FnOnce(&tiny_skia::Paint, Option<Rect>),
) {
    let to_pixels = place.view * item.transform;
    let (asset, mode) = match &fill.paint {
        Paint::Solid(color) => {
            if let Some(paint) = solid(*color, fill.opacity) {
                draw(&paint, None);
            }
            return;
        }
        Paint::Gradient(gradient) if gradient.kind == GradientKind::Diamond => {
            let area = place.covered;
            if let Some(picture) = gradient::diamond(gradient, item.size, to_pixels, area) {
                let transform = Affine::translate(area.origin().to_vec2());
                let spread = SpreadMode::Pad;
                draw(
                    &picture_paint(&picture, spread, fill.opacity, transform),
                    None,
                );
            }
            return;
        }
        Paint::Gradient(gradient) => {
            let paint = gradient::paint(gradient, fill.opacity, item.size, to_pixels);
            if let Some(paint) = paint {
                draw(&paint, None);
            }
            return;
        }
        Paint::Pattern {
            source,
            spacing,
            scale,
        } => {
            let zoom = to_pixels.determinant().abs().sqrt() * scale;
            let source = scene.patterns.get(source);
            let tile = source.and_then(|source| pattern::tile(source, *spacing, zoom));
            if let Some((tile, to_source)) = tile {
                let transform = to_pixels * Affine::scale(*scale) * to_source;
                let spread = SpreadMode::Repeat;
                draw(&picture_paint(&tile, spread, fill.opacity, transform), None);
            }
            return;
        }
        Paint::Image { asset, mode } => (*asset, *mode),
    };
    let Some(info) = scene.assets.get(&asset) else {
        return;
    };
    let size = Size::new(info.width.into(), info.height.into());
    let area = mode.area(size, item.size);
    // A flat layer has no room for a picture.
    if area.is_zero_area() || fill.opacity <= 0.0 {
        return;
    }
    let zoom = to_pixels.determinant().abs().sqrt();
    let scale = f64::max(area.width() / size.width, area.height() / size.height) * zoom;
    let Some(picture) = image::picture(asset, info, scale) else {
        return;
    };
    let transform = to_pixels
        * Affine::translate(area.origin().to_vec2())
        * Affine::scale_non_uniform(
            area.width() / f64::from(picture.width()),
            area.height() / f64::from(picture.height()),
        );
    let is_repeated = matches!(mode, ImageMode::Tile { .. });
    let spread = if is_repeated {
        SpreadMode::Repeat
    } else {
        SpreadMode::Pad
    };
    let paint = picture_paint(&picture, spread, fill.opacity, transform);
    draw(&paint, (!is_repeated).then_some(area));
}

fn picture_paint(
    picture: &Pixmap,
    spread: SpreadMode,
    opacity: f64,
    transform: Affine,
) -> tiny_skia::Paint<'_> {
    let [a, b, c, d, e, f] = transform.as_coeffs().map(|value| value as f32);
    tiny_skia::Paint {
        shader: Pattern::new(
            picture.as_ref(),
            spread,
            FilterQuality::Bilinear,
            opacity as f32,
            Transform::from_row(a, b, c, d, e, f),
        ),
        ..Default::default()
    }
}

/// `None` for a color that cannot be seen.
fn solid(color: Color, opacity: f64) -> Option<tiny_skia::Paint<'static>> {
    let color = self::color(color, opacity)?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(color);
    (color.alpha() > 0.0).then_some(paint)
}

fn color(color: Color, opacity: f64) -> Option<tiny_skia::Color> {
    let part = |value: f32| value.clamp(0.0, 1.0);
    let alpha = part(color.alpha * opacity as f32);
    let (red, green, blue) = (part(color.red), part(color.green), part(color.blue));
    tiny_skia::Color::from_rgba(red, green, blue, alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Node, Parent, Stroke};
    use draftnook_text::Fonts;

    fn draw(rect: Rect, view: Affine) -> Pixmap {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let color = Color::hex(0xFF0000);
        let node = Node::rectangle(Parent::Page(page), "Rectangle", rect, color);
        document.add_node(node).unwrap();
        render(
            &draftnook_scene::build(&document, page, &Fonts::new()),
            view,
            100,
            100,
        )
        .unwrap()
    }

    fn alpha(pixmap: &Pixmap, x: u32, y: u32) -> u8 {
        pixmap.pixel(x, y).unwrap().alpha()
    }

    #[test]
    fn edges_stay_sharp_far_away_and_zoomed_in() {
        // One million points from the origin, at the largest zoom of 6400%.
        let origin = Point::new(1_000_000.0, 1_000_000.0);
        let rect = Rect::from_origin_size(origin, (1.0, 1.0));
        let view = Affine::translate((10.0, 10.0))
            * Affine::scale(64.0)
            * Affine::translate(-origin.to_vec2());
        let pixmap = draw(rect, view);
        assert_eq!(alpha(&pixmap, 9, 50), 0);
        assert_eq!(alpha(&pixmap, 10, 50), 255);
        assert_eq!(alpha(&pixmap, 73, 50), 255);
        assert_eq!(alpha(&pixmap, 74, 50), 0);
    }

    #[test]
    fn a_layer_much_larger_than_the_picture_fills_it() {
        let rect = Rect::new(-50_000.0, -50_000.0, 50_000.0, 50_000.0);
        let pixmap = draw(rect, Affine::scale(64.0));
        assert_eq!(alpha(&pixmap, 0, 0), 255);
        assert_eq!(alpha(&pixmap, 99, 99), 255);
    }

    #[test]
    fn the_largest_layers_can_be_drawn() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut parent = Parent::Page(page);
        // Each one moves the next one farther away.
        for _ in 0..20 {
            let rect = Rect::new(-1e7, -1e7, 0.0, 0.0);
            let mut node = Node::rectangle(parent, "Rectangle", rect, Color::hex(0));
            node.transform.rotation = 30.0;
            node.corner_radii = [1e7; 4];
            node.strokes = vec![Stroke::solid(Color::hex(0), 1e7)];
            parent = Parent::Node(document.add_node(node).unwrap());
        }
        let scene = draftnook_scene::build(&document, page, &Fonts::new());
        for zoom in [0.02, 1.0, 64.0] {
            assert!(render(&scene, Affine::scale(zoom), 100, 100).is_some());
        }
    }

    #[test]
    fn a_picture_without_pixels_is_refused() {
        assert!(render(&Scene::default(), Affine::IDENTITY, 0, 100).is_none());
    }
}
