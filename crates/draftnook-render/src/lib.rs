//! Draws a scene into pixels.

use draftnook_doc::kurbo::{Affine, Point, Rect, Size};
use draftnook_doc::{Color, Fill};
use draftnook_scene::{Scene, Shape};
use tiny_skia::{FillRule, Paint, Path, PathBuilder, Transform};

/// The picture type. Its colors are already multiplied by their alpha.
pub use tiny_skia::Pixmap;

/// Draws the part of the page that `view` moves into a picture of this size, on a
/// transparent background. Returns `None` if the picture would have no pixels or is too
/// large for the memory.
pub fn render(scene: &Scene, view: Affine, width: u32, height: u32) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    let visible = Rect::new(0.0, 0.0, width.into(), height.into());
    for item in &scene.items {
        if !view.transform_rect_bbox(item.bounds()).overlaps(visible) {
            continue;
        }
        let Some(path) = outline(item.shape, view * item.transform) else {
            continue;
        };
        for Fill::Solid(color) in &item.fills {
            let Some(paint) = solid(*color) else {
                continue;
            };
            // The corners are already in pixels, so there is nothing left to transform.
            let transform = Transform::identity();
            pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
        }
    }
    Some(pixmap)
}

/// kurbo calculates with f64 and tiny-skia with f32. Transforming first keeps layers
/// sharp that are far away from the origin and zoomed in.
fn outline(shape: Shape, transform: Affine) -> Option<Path> {
    let Shape::Rectangle(Size { width, height }) = shape;
    let corner = |x, y| {
        let point = transform * Point::new(x, y);
        (point.x as f32, point.y as f32)
    };
    let mut path = PathBuilder::new();
    let (x, y) = corner(0.0, 0.0);
    path.move_to(x, y);
    for (x, y) in [
        corner(width, 0.0),
        corner(width, height),
        corner(0.0, height),
    ] {
        path.line_to(x, y);
    }
    path.close();
    path.finish()
}

fn solid(color: Color) -> Option<Paint<'static>> {
    let part = |value: f32| value.clamp(0.0, 1.0);
    let color = tiny_skia::Color::from_rgba(
        part(color.red),
        part(color.green),
        part(color.blue),
        part(color.alpha),
    )?;
    let mut paint = Paint::default();
    paint.set_color(color);
    Some(paint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Document, Node, Parent};

    fn draw(rect: Rect, view: Affine) -> Pixmap {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let color = Color::hex(0xFF0000);
        let node = Node::rectangle(Parent::Page(page), "Rectangle", rect, color);
        document.add_node(node).unwrap();
        render(&draftnook_scene::build(&document, page), view, 100, 100).unwrap()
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
    fn a_picture_without_pixels_is_refused() {
        assert!(render(&Scene::default(), Affine::IDENTITY, 0, 100).is_none());
    }
}
