//! Decodes images, and keeps smaller versions of them.
//!
//! Drawing a photo at a tenth of its size would use only a few of its pixels and flicker.
//! So there are versions with half the width, a quarter and so on. The next larger one of
//! what is needed is always close enough.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};

use draftnook_doc::{Asset, AssetId, MAX_IMAGE_PIXELS};
use image::{DynamicImage, ImageDecoder, ImageReader};
use tiny_skia::{IntSize, Pixmap};

/// One photo of 24 megapixels takes almost 100 MB.
const MAX_BYTES: usize = 600_000_000;

/// A picture never changes, because its name depends on its content. So everything that
/// draws can share one memory, and nobody has to pass it around.
static CACHE: Mutex<Cache> = Mutex::new(Cache {
    pictures: BTreeMap::new(),
    bytes: 0,
    time: 0,
});

struct Cache {
    /// `None` remembers that an image cannot be decoded.
    pictures: BTreeMap<(AssetId, u32), Entry>,
    bytes: usize,
    /// Counts up with every use.
    time: u64,
}

struct Entry {
    picture: Option<Arc<Pixmap>>,
    last_use: u64,
}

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

fn with_cache<T>(action: impl FnOnce(&mut Cache) -> T) -> T {
    // A crash of another thread leaves the memory in a usable state.
    action(&mut CACHE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn keep(key: (AssetId, u32), picture: Option<Pixmap>) -> Option<Arc<Pixmap>> {
    let picture = picture.map(Arc::new);
    with_cache(|cache| cache.insert(key, picture.clone(), MAX_BYTES));
    picture
}

impl Cache {
    fn get(&mut self, key: (AssetId, u32)) -> Option<Option<Arc<Pixmap>>> {
        self.time += 1;
        let entry = self.pictures.get_mut(&key)?;
        entry.last_use = self.time;
        Some(entry.picture.clone())
    }

    /// Forgets what was not used for the longest time, until everything fits.
    fn insert(&mut self, key: (AssetId, u32), picture: Option<Arc<Pixmap>>, max_bytes: usize) {
        self.time += 1;
        self.remove(key);
        self.bytes += size(&picture);
        let last_use = self.time;
        self.pictures.insert(key, Entry { picture, last_use });
        while self.bytes > max_bytes
            && let Some((oldest, _)) = self.pictures.iter().min_by_key(|(_, entry)| entry.last_use)
        {
            self.remove(*oldest);
        }
    }

    fn remove(&mut self, key: (AssetId, u32)) {
        if let Some(entry) = self.pictures.remove(&key) {
            self.bytes -= size(&entry.picture);
        }
    }
}

fn size(picture: &Option<Arc<Pixmap>>) -> usize {
    picture.as_ref().map_or(0, |picture| picture.data().len())
}

/// `None` for damaged files.
fn decode(bytes: &[u8]) -> Option<Pixmap> {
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
    for pixel in data.as_chunks_mut::<4>().0 {
        let [red, green, blue, alpha] = *pixel;
        let multiply = |part: u8| ((u16::from(part) * u16::from(alpha) + 127) / 255) as u8;
        *pixel = [multiply(red), multiply(green), multiply(blue), alpha];
    }
    Pixmap::from_vec(data, size)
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
    fn a_damaged_image_is_no_picture() {
        let mut document = Document::new();
        let (_, mut asset) = stripes(&mut document, 65, 32);
        asset.bytes = asset.bytes[..asset.bytes.len() / 2].into();
        let id = document.add_asset(asset.clone());
        assert!(picture(id, &asset, 1.0).is_none());
        assert!(picture(id, &asset, 0.1).is_none());
    }

    #[test]
    fn the_oldest_pictures_are_forgotten() {
        let mut document = Document::new();
        let (id, _) = stripes(&mut document, 4, 4);
        let mut cache = Cache {
            pictures: BTreeMap::new(),
            bytes: 0,
            time: 0,
        };
        let picture = || Some(Arc::new(Pixmap::new(5, 5).unwrap()));
        for level in 0..3 {
            cache.insert((id, level), picture(), 300);
        }
        assert!(cache.get((id, 0)).is_some());
        cache.insert((id, 3), picture(), 300);
        let kept: Vec<_> = cache.pictures.keys().map(|(_, level)| *level).collect();
        assert_eq!(kept, [0, 2, 3]);
        assert_eq!(cache.bytes, 300);
    }
}
