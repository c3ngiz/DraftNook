//! Decodes images, and keeps smaller versions of them.
//!
//! Drawing a photo at a tenth of its size would use only a few of its pixels and flicker.
//! So there are versions with half the width, a quarter and so on. The next larger one of
//! what is needed is always close enough.

use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};

use draftnook_doc::{Asset, AssetId, MAX_IMAGE_PIXELS};
use image::{DynamicImage, ImageDecoder, ImageReader};
use tiny_skia::{IntSize, Pixmap};

use crate::cache::Cache;

/// One photo of 24 megapixels takes almost 100 MB.
const MAX_BYTES: usize = 600_000_000;

/// A picture never changes, because its name depends on its content. So everything that
/// draws can share one memory, and nobody has to pass it around.
static CACHE: Mutex<Pictures> = Mutex::new(Cache::new(MAX_BYTES));

/// By image and how often it was halved. `None` remembers that it cannot be decoded.
type Pictures = Cache<(AssetId, u32), Option<Arc<Pixmap>>>;

/// The smallest version that has enough pixels to be drawn at this scale. 1 is the
/// original size, and 0.1 a tenth of it.
pub fn picture(id: AssetId, asset: &Asset, scale: f64) -> Option<Arc<Pixmap>> {
    let halvings = (1.0 / scale).log2().floor();
    let smallest = asset.width.min(asset.height).max(1).ilog2();
    let wanted = (halvings.max(0.0) as u32).min(smallest);

    // Starts at the closest version that exists, or else at the original.
    let mut level = wanted;
    let mut found = with_cache(|cache| cache.get((id, level)));
    while found.is_none() && level > 0 {
        level -= 1;
        found = with_cache(|cache| cache.get((id, level)));
    }
    // Decoding takes long, so the memory is not locked meanwhile.
    let mut picture = match found {
        Some(picture) => picture,
        None => keep((id, 0), decode(&asset.bytes)),
    }?;
    while level < wanted {
        level += 1;
        picture = keep((id, level), halve(&picture))?;
    }
    Some(picture)
}

fn with_cache<T>(action: impl FnOnce(&mut Pictures) -> T) -> T {
    // A crash of another thread leaves the memory in a usable state.
    action(&mut CACHE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn keep(key: (AssetId, u32), picture: Option<Pixmap>) -> Option<Arc<Pixmap>> {
    let picture = picture.map(Arc::new);
    // Also remembers that an image cannot be decoded.
    let bytes = picture.as_ref().map_or(0, |picture| picture.data().len());
    with_cache(|cache| cache.insert(key, picture.clone(), bytes));
    picture
}

/// `None` for damaged files.
pub fn decode(bytes: &[u8]) -> Option<Pixmap> {
    if is_avif(bytes) {
        return decode_avif(bytes);
    }
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    let mut decoder = reader.ok()?.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return None;
    }
    // Cameras do not turn the picture itself, but write down how to do it.
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let image = image.into_rgba8();
    let size = IntSize::from_wh(image.width(), image.height())?;
    let mut data = image.into_raw();
    premultiply_rgba(&mut data);
    Pixmap::from_vec(data, size)
}

fn is_avif(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[4..8] == b"ftyp"
}

fn decode_avif(bytes: &[u8]) -> Option<Pixmap> {
    let still = avif_turbo::read(bytes, avif_turbo::DecodeLimits::default()).ok()?;
    let (width, height) = (still.width(), still.height());
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return None;
    }
    let size = IntSize::from_wh(width, height)?;
    let mut data = still.to_rgba8(avif_turbo::AlphaOutput::Straight).ok()?;
    premultiply_rgba(&mut data);
    Pixmap::from_vec(data, size)
}

fn premultiply_rgba(data: &mut [u8]) {
    for pixel in data.as_chunks_mut::<4>().0 {
        let [red, green, blue, alpha] = *pixel;
        let multiply = |part: u8| ((u16::from(part) * u16::from(alpha) + 127) / 255) as u8;
        *pixel = [multiply(red), multiply(green), multiply(blue), alpha];
    }
}

/// Every new pixel is the average of four old ones.
fn halve(picture: &Pixmap) -> Option<Pixmap> {
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let size = IntSize::from_wh(
        picture.width().div_ceil(2).max(1),
        picture.height().div_ceil(2).max(1),
    )?;
    let old = picture.data().as_chunks::<4>().0;
    let mut data = Vec::with_capacity(size.width() as usize * size.height() as usize * 4);
    for y in 0..size.height() as usize {
        // An odd size has no partner for its last row, which then counts twice.
        let rows = [2 * y, (2 * y + 1).min(height - 1)].map(|y| &old[y * width..][..width]);
        for x in 0..size.width() as usize {
            let columns = [2 * x, (2 * x + 1).min(width - 1)];
            for part in 0..4 {
                let four = rows.map(|row| columns.map(|x| u16::from(row[x][part])));
                let sum: u16 = four.iter().flatten().sum();
                data.push(((sum + 2) / 4) as u8);
            }
        }
    }
    Pixmap::from_vec(data, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Document, ImageFormat};

    /// Black and white stripes, one pixel wide.
    fn stripes(document: &mut Document, width: u32, height: u32) -> (AssetId, Asset) {
        let mut pixmap = Pixmap::new(width, height).unwrap();
        for (index, pixel) in pixmap
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let value = if (index as u32 % width).is_multiple_of(2) {
                0
            } else {
                255
            };
            *pixel = [value, value, value, 255];
        }
        let asset = Asset {
            format: ImageFormat::Png,
            width,
            height,
            bytes: pixmap.encode_png().unwrap().into(),
        };
        (document.add_asset(asset.clone()), asset)
    }

    #[test]
    fn a_smaller_version_is_the_average() {
        let (id, asset) = stripes(&mut Document::new(), 65, 32);
        let original = picture(id, &asset, 0.6).unwrap();
        assert_eq!((original.width(), original.height()), (65, 32));
        let small = picture(id, &asset, 0.1).unwrap();
        assert_eq!((small.width(), small.height()), (9, 4));
        assert_eq!(small.pixel(0, 0).unwrap().red(), 128);
        // One pixel is the smallest version.
        assert_eq!(picture(id, &asset, 1e-9).unwrap().height(), 1);
    }

    #[test]
    fn an_avif_image_is_decoded() {
        let rgba = [40, 120, 220, 255].repeat(16 * 12);
        let bytes = avif_turbo::encode_rgba8(&rgba, 16, 12, &avif_turbo::EncodeOptions::new(8, 80))
            .unwrap();
        let mut document = Document::new();
        let asset = Asset {
            format: ImageFormat::Avif,
            width: 16,
            height: 12,
            bytes: bytes.into(),
        };
        let id = document.add_asset(asset.clone());
        let decoded = picture(id, &asset, 1.0).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (16, 12));
        let pixel = decoded.pixel(8, 6).unwrap();
        assert!((i16::from(pixel.blue()) - 220).abs() <= 4);
    }

    #[test]
    fn a_damaged_image_is_no_picture() {
        let mut document = Document::new();
        let (_, mut asset) = stripes(&mut document, 65, 32);
        asset.bytes = asset.bytes[..asset.bytes.len() / 2].into();
        let id = document.add_asset(asset.clone());
        assert!(picture(id, &asset, 1.0).is_none());
        assert!(picture(id, &asset, 0.1).is_none());
    }
}
