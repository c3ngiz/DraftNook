//! Draws a scene into pixels.
//!
//! `render` goes through the layers from back to front. `layer` draws one of them, with
//! `behind`, `blur`, `glass`, `grain` and `shadow` for its effects, and `paint` draws its
//! fills and strokes, with `gradient`, `image` and `pattern`.

mod behind;
mod blur;
mod cache;
mod contrast;
mod fade;
mod glass;
mod gradient;
mod grain;
mod image;
mod layer;
mod merge;
mod paint;
mod path;
mod pattern;
mod shadow;

use draftnook_doc::kurbo::{Affine, Rect};
use draftnook_doc::{Color, Shadow};
use draftnook_scene::{Scene, Siblings};
use layer::{draw_layer, mask};
use merge::draw_cut;
use paint::color;
use tiny_skia::Transform;

pub use contrast::{TextContrast, needed_contrast, text_contrasts};
pub use image::decode as decode_image;
pub use shadow::Caster;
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

/// Only one drop shadow of an item, for files that cannot describe it in another way.
pub fn render_drop_shadow(
    scene: &Scene,
    index: usize,
    shadow: &Shadow,
    view: Affine,
    [width, height]: [u32; 2],
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(width, height)?;
    shadow::drop_shadow(&mut pixmap, scene, index, shadow, view);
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

fn visible(pixmap: &Pixmap) -> Rect {
    Rect::new(0.0, 0.0, pixmap.width().into(), pixmap.height().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Point;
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
