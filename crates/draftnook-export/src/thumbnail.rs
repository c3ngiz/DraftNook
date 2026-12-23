use draftnook_doc::Document;
use draftnook_doc::kurbo::Affine;
use draftnook_render::{on_color, render};
use draftnook_scene::{build, laid_out};
use draftnook_text::Fonts;

const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;
/// The free space around the layers, in pixels.
const MARGIN: f64 = 16.0;

/// A small PNG of the first page, for the library. `None` if the page is empty.
pub fn thumbnail(document: &Document, fonts: &Fonts) -> Option<Vec<u8>> {
    let page = document.pages().first()?;
    let scene = build(&laid_out(document, fonts), page.id, fonts);
    let bounds = scene.bounds()?;
    let [width, height] = [WIDTH, HEIGHT].map(f64::from);
    // Small designs keep their size. Enlarged, they would look rough.
    let zoom = ((width - 2.0 * MARGIN) / bounds.width())
        .min((height - 2.0 * MARGIN) / bounds.height())
        .min(1.0);
    let view = Affine::translate((width / 2.0, height / 2.0))
        * Affine::scale(zoom)
        * Affine::translate(-bounds.center().to_vec2());
    let picture = render(&scene, view, WIDTH, HEIGHT)?;
    on_color(&picture, page.background)?.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;

    #[test]
    fn shows_the_whole_page_in_a_small_picture() {
        let fonts = Fonts::new();
        let png = thumbnail(&sample::cards(1000), &fonts).unwrap();
        let picture = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(picture.dimensions(), (WIDTH, HEIGHT));
        let is_drawn = |pixel: &&image::Rgba<u8>| **pixel != picture[(0, 0)];
        assert!(picture.pixels().filter(is_drawn).count() > 1000);
        let mut empty = Document::new();
        empty.add_page("Page 1");
        assert_eq!(thumbnail(&empty, &fonts), None);
    }
}
