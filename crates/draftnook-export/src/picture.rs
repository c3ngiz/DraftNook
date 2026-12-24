//! Pixels: PNG and JPG.

use draftnook_doc::kurbo::{Affine, Rect, Size};
use draftnook_render::{Pixmap, PremultipliedColorU8, render_page};
use draftnook_scene::Scene;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};

use crate::{ExportError, MAX_SIDE};

/// Everything in the scene, on a transparent background. The scale 2 gives twice as many
/// pixels as the layer is wide.
pub fn png(scene: &Scene, scale: f64) -> Result<Vec<u8>, ExportError> {
    encoded(&picture(scene, scale)?)
}

/// A part of the scene, given in its coordinates, in front of its background if it has one.
pub fn png_of(scene: &Scene, area: Rect, scale: f64) -> Result<Vec<u8>, ExportError> {
    encoded(&drawn(scene, area, scale)?)
}

fn encoded(picture: &Pixmap) -> Result<Vec<u8>, ExportError> {
    let bytes = picture.encode_png();
    bytes.map_err(|error| ExportError::Encoding(error.to_string()))
}

/// On white, because this format knows no transparency.
pub fn jpg(scene: &Scene, scale: f64, quality: u8) -> Result<Vec<u8>, ExportError> {
    let picture = picture(scene, scale)?;
    // The colors are already multiplied by their alpha. The rest of the light comes from
    // the white background.
    let rgb = |pixel: &PremultipliedColorU8| {
        let light = 255 - pixel.alpha();
        [pixel.red(), pixel.green(), pixel.blue()].map(|part| part + light)
    };
    let data: Vec<u8> = picture.pixels().iter().flat_map(rgb).collect();
    let mut bytes = vec![];
    let encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
    let (width, height) = (picture.width(), picture.height());
    let result = encoder.write_image(&data, width, height, ExtendedColorType::Rgb8);
    result.map_err(|error| ExportError::Encoding(error.to_string()))?;
    Ok(bytes)
}

/// The same function draws the canvas, so both always look the same.
pub fn picture(scene: &Scene, scale: f64) -> Result<Pixmap, ExportError> {
    drawn(scene, scene.bounds().ok_or(ExportError::Empty)?, scale)
}

fn drawn(scene: &Scene, area: Rect, scale: f64) -> Result<Pixmap, ExportError> {
    // Starts exactly at the layer, even if that lies between two pixels of the page.
    let view = Affine::scale(scale) * Affine::translate(-area.origin().to_vec2());
    let [width, height] = pixels_of(area.size(), scale)?;
    render_page(scene, view, width, height).ok_or(ExportError::TooLarge {
        width: width.into(),
        height: height.into(),
    })
}

/// The size of the picture. A started pixel counts.
pub fn pixels(scene: &Scene, scale: f64) -> Result<[u32; 2], ExportError> {
    pixels_of(scene.bounds().ok_or(ExportError::Empty)?.size(), scale)
}

fn pixels_of(size: Size, scale: f64) -> Result<[u32; 2], ExportError> {
    // Rounding errors of the calculation must not add a pixel.
    let [width, height] = [size.width, size.height].map(|side| (side * scale - 1e-6).ceil());
    if width < 1.0 || height < 1.0 {
        return Err(ExportError::Empty);
    }
    if width.max(height) > f64::from(MAX_SIDE) {
        let (width, height) = (width as u64, height as u64);
        return Err(ExportError::TooLarge { width, height });
    }
    Ok([width as u32, height as u32])
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Rect, Vec2};
    use draftnook_doc::{
        Color, Document, Effect, EffectKind, ExportFormat, ExportScale, ExportSetting, Node,
        NodeId, NodeKind, Op, Parent, Prop, Shadow,
    };
    use draftnook_render::render;
    use draftnook_scene::{build, build_layers};
    use draftnook_text::Fonts;

    /// A frame at a fraction of a pixel, with a turned layer that sticks out of it.
    fn document() -> (Document, NodeId, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(20.25, 30.5, 60.25, 60.5));
        frame.kind = NodeKind::Frame { clip: false };
        let frame = document.add_node(frame).unwrap();
        let rect = Rect::new(30.0, 10.0, 50.0, 20.0);
        let mut child = Node::rectangle(Parent::Node(frame), "Child", rect, Color::hex(0));
        child.transform.rotation = 30.0;
        child.effects = vec![Effect::new(EffectKind::DropShadow(Shadow {
            offset: Vec2::new(0.0, 4.0),
            blur: 4.0,
            spread: 0.0,
            color: Color::hex(0xFF0000),
        }))];
        let child = document.add_node(child).unwrap();
        (document, frame, child)
    }

    #[test]
    fn a_frame_is_cut_and_has_exactly_its_size() {
        let (document, frame, _) = document();
        let scene = build_layers(&document, &[frame], &Fonts::new());
        assert_eq!(pixels(&scene, 1.0), Ok([40, 30]));
        assert_eq!(pixels(&scene, 0.33), Ok([14, 10]));
        let picture = picture(&scene, 2.0).unwrap();
        assert_eq!((picture.width(), picture.height()), (80, 60));
        // No soft edge, although the frame lies between two pixels.
        assert_eq!(picture.pixel(0, 59).unwrap().red(), 255);
        let png = png(&scene, 2.0).unwrap();
        assert_eq!(Pixmap::decode_png(&png).unwrap().data(), picture.data());
    }

    #[test]
    fn a_layer_looks_like_on_the_canvas() {
        let (mut document, frame, child) = document();
        // Without the frame, the canvas shows nothing but the layer.
        let fonts = Fonts::new();
        let layer = build_layers(&document, &[child], &fonts);
        let area = layer.bounds().unwrap();
        assert!(area.width() > 30.0, "the shadow is missing: {area:?}");
        let exported = picture(&layer, 2.0).unwrap();

        let (node, prop) = (frame, Prop::Fills(vec![]));
        document.apply(Op::Set { node, prop }).unwrap();
        let page = document.pages()[0].id;
        let canvas = build(&document, page, &fonts);
        let view = Affine::scale(2.0) * Affine::translate(-area.origin().to_vec2());
        let canvas = render(&canvas, view, exported.width(), exported.height()).unwrap();
        assert_eq!(exported.data(), canvas.data());
    }

    #[test]
    fn a_jpg_has_a_white_background() {
        let (document, _, child) = document();
        let scene = build_layers(&document, &[child], &Fonts::new());
        let setting = ExportSetting {
            format: ExportFormat::Jpg { quality: 90 },
            scale: ExportScale::Width(200.0),
            suffix: String::new(),
        };
        let bytes = crate::file(&[scene], &setting, &Fonts::new())
            .unwrap()
            .bytes;
        let picture = image::load_from_memory(&bytes).unwrap().into_rgb8();
        assert_eq!(picture.width(), 200);
        assert!(picture.get_pixel(0, 0).0.iter().all(|part| *part > 250));
        let middle = picture.get_pixel(100, picture.height() / 2);
        assert!(middle.0[1] < 10, "{middle:?}");
    }

    #[test]
    fn impossible_sizes_are_errors() {
        let (document, frame, _) = document();
        let scene = build_layers(&document, &[frame], &Fonts::new());
        let error = png(&scene, 1000.0).unwrap_err();
        let (width, height) = (40_000, 30_000);
        assert_eq!(error, ExportError::TooLarge { width, height });
        assert_eq!(png(&Scene::default(), 1.0), Err(ExportError::Empty));
    }
}
