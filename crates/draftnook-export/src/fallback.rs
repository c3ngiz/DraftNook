//! Pictures inside of vector files: images of the document, and layers that a format
//! cannot describe.

use std::io::Cursor;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, Rect, Size};
use draftnook_doc::{Asset, ImageFormat};
use draftnook_render::Pixmap;
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::MAX_SIDE;

/// Pixels for each unit of the page. Sharp on most screens, and still small files.
const RESOLUTION: f64 = 2.0;
const QUALITY: u8 = 92;

pub struct Picture {
    pub bytes: Arc<[u8]>,
    pub format: ImageFormat,
    /// In pixels.
    pub size: Size,
    /// Leads from the pixels to the file.
    pub place: Affine,
}

impl Picture {
    /// `area` is where the image lies in the coordinates that `to_file` starts from.
    pub fn of_asset(asset: &Asset, area: Rect, to_file: Affine) -> Option<Self> {
        let size = Size::new(asset.width.into(), asset.height.into());
        let scale =
            Affine::scale_non_uniform(area.width() / size.width, area.height() / size.height);
        Some(Self {
            bytes: upright(asset)?,
            format: asset.format,
            size,
            place: to_file * Affine::translate(area.origin().to_vec2()) * scale,
        })
    }

    /// Lets `draw` fill an area of the file. It gets what leads from the file to its pixels.
    pub fn drawn(
        area: Rect,
        draw: impl FnOnce(Affine, u32, u32) -> Option<Pixmap>,
    ) -> Option<Self> {
        // Whole units, so that the pixels of the picture and of the screen match.
        let area = area.expand();
        let largest = area.width().max(area.height());
        let scale = RESOLUTION.min(f64::from(MAX_SIDE) / largest);
        let view = Affine::scale(scale) * Affine::translate(-area.origin().to_vec2());
        let size = (area.size() * scale).ceil();
        let pixmap = draw(view, size.width as u32, size.height as u32)?;
        Some(Self {
            bytes: pixmap.encode_png().ok()?.into(),
            format: ImageFormat::Png,
            size,
            place: view.inverse(),
        })
    }
}

/// Cameras do not turn a photo, but only write down how it was held. Not every program
/// reads that, so such photos are turned here.
fn upright(asset: &Asset) -> Option<Arc<[u8]>> {
    if asset.format == ImageFormat::Avif {
        return Some(Arc::clone(&asset.bytes));
    }
    let reader = ImageReader::new(Cursor::new(&asset.bytes)).with_guessed_format();
    let mut decoder = reader.ok()?.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    if orientation == Orientation::NoTransforms {
        return Some(Arc::clone(&asset.bytes));
    }
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let mut bytes = Cursor::new(vec![]);
    let result = match asset.format {
        ImageFormat::Jpeg => {
            image.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, QUALITY))
        }
        ImageFormat::Png => image.write_to(&mut bytes, image::ImageFormat::Png),
        ImageFormat::WebP => image.write_to(&mut bytes, image::ImageFormat::WebP),
        ImageFormat::Avif => return Some(Arc::clone(&asset.bytes)),
    };
    result.ok()?;
    Some(bytes.into_inner().into())
}
