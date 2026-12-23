//! Draws a scene into pixels.

use draftnook_doc::kurbo::{Affine, BezPath, PathEl, Point, Rect};
use draftnook_doc::{Fill, Paint};
use draftnook_scene::{Scene, SceneItem, Siblings};
use tiny_skia::{FillRule, Mask, Path, PathBuilder, PixmapPaint, Transform};

/// The picture type. Its colors are already multiplied by their alpha.
pub use tiny_skia::Pixmap;

/// tiny-skia panics if an outline is much farther outside of the picture than this.
const MAX_PIXELS: f64 = 1e8;
/// Larger strokes would take seconds, and this already covers every picture.
const MAX_STROKE: f64 = 1e5;

/// Draws the part of the page that `view` moves into a picture of this size, on a
/// transparent background. Returns `None` if the picture would have no pixels or is too
/// large for the memory.
pub fn render(scene: &Scene, view: Affine, width: u32, height: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    draw(&mut pixmap, scene, scene.top_items(), view);
    Some(pixmap)
}

/// `view` converts page coordinates into pixels of this picture.
fn draw(pixmap: &mut Pixmap, scene: &Scene, items: Siblings, view: Affine) {
    let visible = visible(pixmap);
    for (index, item) in items {
        let extent = view.transform_rect_bbox(item.extent);
        if !extent.overlaps(visible) || item.opacity <= 0.0 {
            continue;
        }
        if item.opacity >= 1.0 {
            draw_item(pixmap, scene, index, item, view);
            continue;
        }
        // Everything becomes transparent together. Otherwise, the back of the layer would
        // shine through its front.
        draw_apart(pixmap, extent, item.opacity, view, |layer, view| {
            draw_item(layer, scene, index, item, view);
        });
    }
}

fn visible(pixmap: &Pixmap) -> Rect {
    Rect::new(0.0, 0.0, pixmap.width().into(), pixmap.height().into())
}

fn draw_item(pixmap: &mut Pixmap, scene: &Scene, index: usize, item: &SceneItem, view: Affine) {
    let path = outline(item.painted(), view * item.transform);
    if let Some(path) = &path {
        draw_paint(pixmap, item, path, view);
    }
    for (shape, color) in item.text.iter().flat_map(|text| &text.colored) {
        if let Some(path) = outline(shape, view * item.transform)
            && let Some(paint) = paint(&Fill::solid(*color))
        {
            let transform = Transform::identity();
            pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
        }
    }
    let children = scene.children(index);
    if !item.clip || !needs_clip(item, children.clone(), view, visible(pixmap)) {
        draw(pixmap, scene, children, view);
    } else if let Some(path) = path {
        let extent = view.transform_rect_bbox(item.extent);
        draw_apart(pixmap, extent, 1.0, view, |layer, layer_view| {
            draw(layer, scene, children, layer_view);
            // Cuts away what is outside of the frame.
            let to_layer = (layer_view * view.inverse()).translation();
            let to_layer = Transform::from_translate(to_layer.x as f32, to_layer.y as f32);
            if let Some(mut mask) = Mask::new(layer.width(), layer.height()) {
                mask.fill_path(&path, FillRule::Winding, true, to_layer);
                layer.apply_mask(&mask);
            }
        });
    }
}

fn draw_paint(pixmap: &mut Pixmap, item: &SceneItem, path: &Path, view: Affine) {
    // The points are already in pixels, so nothing is left to transform.
    let transform = Transform::identity();
    let rule = match item.fill_rule {
        draftnook_doc::FillRule::NonZero => FillRule::Winding,
        draftnook_doc::FillRule::EvenOdd => FillRule::EvenOdd,
    };
    for paint in item.fills.iter().filter_map(paint) {
        pixmap.fill_path(path, &paint, rule, transform, None);
    }
    for stroke in &item.strokes {
        if let Some(paint) = paint(&stroke.fill) {
            let width = stroke.width * view.determinant().abs().sqrt();
            let stroke = tiny_skia::Stroke {
                width: width.min(MAX_STROKE) as f32,
                ..Default::default()
            };
            pixmap.stroke_path(path, &paint, &stroke, transform, None);
        }
    }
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

/// Draws into a new picture that covers `area`, as far as it is visible, and puts the
/// result on top of `pixmap`. The new picture has its own view.
fn draw_apart(
    pixmap: &mut Pixmap,
    area: Rect,
    opacity: f64,
    view: Affine,
    draw: impl FnOnce(&mut Pixmap, Affine),
) {
    let area = area.intersect(visible(pixmap)).expand();
    let offset = area.origin().to_vec2();
    let Some(mut layer) = Pixmap::new(area.width() as u32, area.height() as u32) else {
        return;
    };
    draw(&mut layer, Affine::translate(-offset) * view);
    let paint = PixmapPaint {
        opacity: opacity as f32,
        ..Default::default()
    };
    let transform = Transform::identity();
    let (x, y) = (offset.x as i32, offset.y as i32);
    pixmap.draw_pixmap(x, y, layer.as_ref(), &paint, transform, None);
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

/// `None` for a fill that cannot be seen.
fn paint(fill: &Fill) -> Option<tiny_skia::Paint<'static>> {
    if !fill.visible || fill.opacity <= 0.0 {
        return None;
    }
    let Paint::Solid(color) = &fill.paint else {
        return None;
    };
    let part = |value: f32| value.clamp(0.0, 1.0);
    let color = tiny_skia::Color::from_rgba(
        part(color.red),
        part(color.green),
        part(color.blue),
        part(color.alpha * fill.opacity as f32),
    )?;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(color);
    Some(paint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Color, Document, Fill, Node, Parent, Stroke};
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
            node.strokes = vec![Stroke {
                fill: Fill::solid(Color::hex(0)),
                width: 1e7,
            }];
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
