//! Reads PNG, JPG, WebP and AVIF.

use std::io::Cursor;

use draftnook_doc::kurbo::Rect;
use draftnook_doc::{
    Asset, AssetId, Color, Document, Fill, ImageFormat, ImageMode, MAX_IMAGE_PIXELS, Node, Paint,
    Parent,
};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageReader, RgbaImage};

use crate::ImportError;

pub fn read(name: &str, bytes: Vec<u8>) -> Result<Document, ImportError> {
    Ok(document(name, asset(bytes)?))
}

/// Keeps the file as it is, so nothing gets lost by converting it.
pub fn asset(bytes: Vec<u8>) -> Result<Asset, ImportError> {
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return avif_asset(bytes);
    }
    let reader = ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
    let format = match reader.format() {
        Some(image::ImageFormat::Png) => ImageFormat::Png,
        Some(image::ImageFormat::Jpeg) => ImageFormat::Jpeg,
        Some(image::ImageFormat::WebP) => ImageFormat::WebP,
        _ => return Err(ImportError::Unsupported),
    };
    let mut decoder = reader.into_decoder().map_err(damaged)?;
    let (mut width, mut height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(ImportError::TooLarge);
    }
    if is_turned(decoder.orientation().map_err(damaged)?) {
        (width, height) = (height, width);
    }
    // The start of a file can be fine while the rest is missing.
    DynamicImage::from_decoder(decoder).map_err(damaged)?;
    Ok(Asset {
        format,
        width,
        height,
        bytes: bytes.into(),
    })
}

/// For pictures that are not a file yet, such as a screenshot on the clipboard. `rgba` has
/// four bytes for each pixel.
pub fn pixels(
    name: &str,
    [width, height]: [u32; 2],
    rgba: Vec<u8>,
) -> Result<Document, ImportError> {
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(ImportError::TooLarge);
    }
    let picture = RgbaImage::from_raw(width, height, rgba);
    let picture = picture.ok_or(ImportError::Damaged("pixels are missing".to_owned()))?;
    let mut file = Cursor::new(vec![]);
    let format = image::ImageFormat::WebP;
    picture.write_to(&mut file, format).map_err(damaged)?;
    let asset = Asset {
        format: ImageFormat::WebP,
        width,
        height,
        bytes: file.into_inner().into(),
    };
    Ok(document(name, asset))
}

/// The picture on the whole layer.
pub fn fill(asset: AssetId) -> Fill {
    let paint = Paint::Image {
        asset,
        mode: ImageMode::Fill,
    };
    Fill::new(paint)
}

fn document(name: &str, asset: Asset) -> Document {
    let mut document = Document::new();
    let page = Parent::Page(document.add_page("Page 1"));
    let rect = Rect::new(0.0, 0.0, asset.width.into(), asset.height.into());
    let asset = document.add_asset(asset);
    let mut node = Node::rectangle(page, name, rect, Color::hex(0));
    node.fills = vec![fill(asset)];
    document.add_node(node);
    document
}

fn avif_asset(bytes: Vec<u8>) -> Result<Asset, ImportError> {
    let still =
        avif_turbo::read(&bytes, avif_turbo::DecodeLimits::default()).map_err(
            |error| match error {
                avif_turbo::DecodeError::TooLarge { .. }
                | avif_turbo::DecodeError::TooMany(_)
                | avif_turbo::DecodeError::TooMuchMemory { .. } => ImportError::TooLarge,
                avif_turbo::DecodeError::NotAvif | avif_turbo::DecodeError::Unsupported(_) => {
                    ImportError::Unsupported
                }
                error => ImportError::Damaged(error.to_string()),
            },
        )?;
    let (width, height) = (still.width(), still.height());
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(ImportError::TooLarge);
    }
    // The start of a file can be fine while the rest is missing.
    still
        .to_rgba8(avif_turbo::AlphaOutput::Straight)
        .map_err(|error| ImportError::Damaged(error.to_string()))?;
    Ok(Asset {
        format: ImageFormat::Avif,
        width,
        height,
        bytes: bytes.into(),
    })
}

fn is_turned(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

fn damaged(error: ImageError) -> ImportError {
    match error {
        ImageError::Limits(_) => ImportError::TooLarge,
        ImageError::Unsupported(_) => ImportError::Unsupported,
        error => ImportError::Damaged(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(format: image::ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(vec![]);
        let picture = DynamicImage::new_rgb8(30, 20);
        picture.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    #[test]
    fn a_picture_becomes_a_layer_of_its_size() {
        for format in [
            image::ImageFormat::Png,
            image::ImageFormat::Jpeg,
            image::ImageFormat::WebP,
        ] {
            let bytes = file(format);
            let document = read("Photo", bytes.clone()).unwrap();
            let id = document.pages()[0].children[0];
            let node = document.node(id).unwrap();
            assert_eq!((node.size.width, node.size.height), (30.0, 20.0));
            assert_eq!(node.name, "Photo");
            let asset = document.asset(node.assets().next().unwrap()).unwrap();
            assert_eq!(*asset.bytes, bytes);
        }
    }

    #[test]
    fn an_avif_picture_becomes_a_layer_of_its_size() {
        let rgba = [180, 90, 40, 255].repeat(30 * 20);
        let bytes = avif_turbo::encode_rgba8(&rgba, 30, 20, &avif_turbo::EncodeOptions::new(8, 80))
            .unwrap();
        let document = read("AvifPhoto", bytes.clone()).unwrap();
        let id = document.pages()[0].children[0];
        let node = document.node(id).unwrap();
        assert_eq!((node.size.width, node.size.height), (30.0, 20.0));
        let asset = document.asset(node.assets().next().unwrap()).unwrap();
        assert_eq!(asset.format, ImageFormat::Avif);
        assert_eq!(*asset.bytes, bytes);
    }

    #[test]
    fn a_photo_of_a_turned_camera_is_upright() {
        // A block with one entry behind the first two bytes: the orientation (0x112) is 6.
        let mut bytes = file(image::ImageFormat::Jpeg);
        let exif = [
            b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08".as_slice(),
            b"\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0",
        ];
        bytes.splice(2..2, exif.concat());
        let document = read("Photo", bytes).unwrap();
        let node = document.node(document.pages()[0].children[0]).unwrap();
        assert_eq!((node.size.width, node.size.height), (20.0, 30.0));
    }

    #[test]
    fn unusable_files_are_refused() {
        let png = file(image::ImageFormat::Png);
        let half = png[..png.len() / 2].to_vec();
        assert!(matches!(read("", half), Err(ImportError::Damaged(_))));
        let text = b"This is no picture.".to_vec();
        assert!(matches!(read("", text), Err(ImportError::Unsupported)));
        // Claims to be 50,000 pixels wide and high. The size is at the bytes 16 to 23,
        // and the checksum behind it no longer fits, so correct that as well.
        let mut huge = png;
        huge[16..24].copy_from_slice(&[0, 0, 0xC3, 0x50, 0, 0, 0xC3, 0x50]);
        let checksum = crc(&huge[12..29]).to_be_bytes();
        huge[29..33].copy_from_slice(&checksum);
        assert!(matches!(read("", huge), Err(ImportError::TooLarge)));
        assert!(pixels("", [2, 2], vec![0; 15]).is_err());
    }

    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
            })
        })
    }
}
