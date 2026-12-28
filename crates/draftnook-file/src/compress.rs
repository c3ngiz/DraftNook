//! Modern AVIF (AV1) image compression for `.dnk` archives.
//!
//! Converts embedded PNG/JPEG/WebP assets and thumbnails into compact YCbCr 4:2:0 AVIF stills
//! at their original pixel dimensions while preserving transparency. Assets that are already
//! AVIF are never re-encoded, and results are cached by original `AssetId` so repeated saves
//! are instantaneous.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;

use avif_turbo::{Cicp, EncodeOptions, InputPlane, Layout, PlanarImage, Samples, encode_planes};
use draftnook_doc::{Asset, AssetId, Document, ImageFormat, MAX_IMAGE_PIXELS};
use image::{DynamicImage, ImageDecoder, ImageReader};

/// Deep AV1 coding search (speed 4) with high perceptual quality at dramatic size savings.
const ASSET_SPEED: u8 = 4;
const ASSET_QUALITY: u8 = 50;

/// Thumbnails are small previews in the library grid, so they can encode faster and tighter.
const THUMBNAIL_SPEED: u8 = 6;
const THUMBNAIL_QUALITY: u8 = 45;

/// BT.601 luma coefficients matching `Cicp::SRGB` and `avif-turbo`.
const KR: f32 = 0.2990;
const KG: f32 = 0.5870;
const KB: f32 = 0.1140;

type CacheMap = HashMap<AssetId, Option<Asset>>;

fn cache() -> &'static Mutex<CacheMap> {
    static CACHE: OnceLock<Mutex<CacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn is_avif(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[4..8] == b"ftyp"
}

/// Re-encodes non-AVIF used assets in `document` into AVIF whenever smaller, and remaps all
/// document references to the compressed assets.
pub(crate) fn compress_document_assets(document: &mut Document) {
    let candidates: Vec<(AssetId, Asset)> = document
        .used_assets()
        .into_iter()
        .filter_map(|id| {
            let asset = document.asset(id)?;
            if asset.format == ImageFormat::Avif || is_avif(&asset.bytes) {
                return None;
            }
            Some((id, asset.clone()))
        })
        .collect();

    if candidates.is_empty() {
        return;
    }

    let mut replacements = BTreeMap::new();
    let mut to_encode = Vec::new();

    {
        let guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        for (id, asset) in candidates {
            match guard.get(&id) {
                Some(Some(cached)) => {
                    replacements.insert(id, cached.clone());
                }
                Some(None) => {}
                None => to_encode.push((id, asset)),
            }
        }
    }

    if !to_encode.is_empty() {
        let encoded = encode_batch(to_encode);
        let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        for (id, result) in encoded {
            if let Some(ref compressed) = result {
                replacements.insert(id, compressed.clone());
            }
            guard.insert(id, result);
        }
    }

    document.replace_assets(replacements);
}

/// Compresses a PNG/JPEG/WebP thumbnail into AVIF if the result is strictly smaller.
pub(crate) fn compress_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    if is_avif(bytes) {
        return None;
    }
    let (avif, _, _) = encode_to_avif(bytes, THUMBNAIL_SPEED, THUMBNAIL_QUALITY, 1)?;
    (avif.len() < bytes.len()).then_some(avif)
}

fn encode_batch(items: Vec<(AssetId, Asset)>) -> Vec<(AssetId, Option<Asset>)> {
    if items.len() == 1 {
        let threads = thread::available_parallelism().map_or(1, |count| count.get().min(4) as u16);
        return items
            .into_iter()
            .map(|(id, asset)| (id, compress_asset(&asset, threads)))
            .collect();
    }

    let workers =
        thread::available_parallelism().map_or(2, |count| count.get().min(items.len()).max(1));
    let queue = Mutex::new(items.into_iter());
    let results = Mutex::new(Vec::new());

    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let next = { queue.lock().unwrap_or_else(PoisonError::into_inner).next() };
                    let Some((id, asset)) = next else {
                        break;
                    };
                    let compressed = compress_asset(&asset, 1);
                    results
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((id, compressed));
                }
            });
        }
    });

    results.into_inner().unwrap_or_else(PoisonError::into_inner)
}

fn compress_asset(asset: &Asset, threads: u16) -> Option<Asset> {
    let (avif, width, height) = encode_to_avif(&asset.bytes, ASSET_SPEED, ASSET_QUALITY, threads)?;
    if avif.len() >= asset.bytes.len() {
        return None;
    }
    Some(Asset {
        format: ImageFormat::Avif,
        width,
        height,
        bytes: avif.into(),
    })
}

fn encode_to_avif(
    bytes: &[u8],
    speed: u8,
    quality: u8,
    threads: u16,
) -> Option<(Vec<u8>, u32, u32)> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (raw_w, raw_h) = decoder.dimensions();
    if raw_w == 0 || raw_h == 0 || u64::from(raw_w) * u64::from(raw_h) > MAX_IMAGE_PIXELS {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let rgba = image.into_rgba8();
    let (width, height) = rgba.dimensions();
    let encoded = encode_rgba_i420(rgba.as_raw(), width, height, speed, quality, threads)?;
    Some((encoded, width, height))
}

/// Converts RGBA8 into full-range BT.601 YCbCr 4:2:0 planes (preserving an optional alpha plane)
/// and encodes them with AV1.
fn encode_rgba_i420(
    rgba: &[u8],
    width: u32,
    height: u32,
    speed: u8,
    quality: u8,
    threads: u16,
) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let pixels = rgba.as_chunks::<4>().0;
    if pixels.len() != w * h {
        return None;
    }

    let mut y_plane = vec![0u8; w * h];
    let mut cb_plane = vec![128u8; cw * ch];
    let mut cr_plane = vec![128u8; cw * ch];
    let has_alpha = pixels.iter().any(|pixel| pixel[3] < 255);
    let mut alpha_plane = if has_alpha {
        vec![255u8; w * h]
    } else {
        Vec::new()
    };

    for (index, pixel) in pixels.iter().enumerate() {
        let [r, g, b, a] = *pixel;
        let y = KB.mul_add(f32::from(b), KR.mul_add(f32::from(r), KG * f32::from(g)));
        y_plane[index] = y.round().clamp(0.0, 255.0) as u8;
        if has_alpha {
            alpha_plane[index] = a;
        }
    }

    for cy in 0..ch {
        let py0 = cy * 2;
        let py1 = (py0 + 1).min(h - 1);
        for cx in 0..cw {
            let px0 = cx * 2;
            let px1 = (px0 + 1).min(w - 1);
            let block = [
                pixels[py0 * w + px0],
                pixels[py0 * w + px1],
                pixels[py1 * w + px0],
                pixels[py1 * w + px1],
            ];
            let mut r_sum = 0.0f32;
            let mut g_sum = 0.0f32;
            let mut b_sum = 0.0f32;
            let mut weight = 0.0f32;
            for [r, g, b, a] in block {
                let w_px = if has_alpha { f32::from(a) } else { 1.0 };
                r_sum += f32::from(r) * w_px;
                g_sum += f32::from(g) * w_px;
                b_sum += f32::from(b) * w_px;
                weight += w_px;
            }
            let (r, g, b) = if weight > 0.0 {
                (r_sum / weight, g_sum / weight, b_sum / weight)
            } else {
                (0.0, 0.0, 0.0)
            };
            let y = KB.mul_add(b, KR.mul_add(r, KG * g));
            let cb = (b - y).mul_add(0.5 / (1.0 - KB), 128.0);
            let cr = (r - y).mul_add(0.5 / (1.0 - KR), 128.0);
            let out_idx = cy * cw + cx;
            cb_plane[out_idx] = cb.round().clamp(0.0, 255.0) as u8;
            cr_plane[out_idx] = cr.round().clamp(0.0, 255.0) as u8;
        }
    }

    let planes = [
        InputPlane::new(Samples::U8(&y_plane), w),
        InputPlane::new(Samples::U8(&cb_plane), cw),
        InputPlane::new(Samples::U8(&cr_plane), cw),
    ];
    let mut image = PlanarImage::new(width, height, Layout::I420, 8, Cicp::SRGB, &planes);
    if has_alpha {
        image = image.with_alpha(InputPlane::new(Samples::U8(&alpha_plane), w));
    }
    let options = EncodeOptions::new(speed, quality).with_threads(threads);
    encode_planes(&image, &options).ok()
}
