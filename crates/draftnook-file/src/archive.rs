//! The format itself: a zip archive with JSON files and pictures inside.

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use draftnook_doc::{AssetId, Document, DocumentKind, Library};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::CompressionMethod::{Stored, Xz};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::{FileError, compress};

/// Increase this when old versions of DraftNook could misunderstand new files, and add a
/// step to `UPGRADES`.
const FORMAT_VERSION: u32 = UPGRADES.len() as u32 + 1;

/// Each step turns the JSON of one version into that of the next. The first one starts
/// at version 1. They work on JSON, because the structs only know the newest version.
const UPGRADES: &[fn(&mut Value)] = &[];

/// A normal file is far below this. It stops a small file that unpacks to something huge.
const MAX_ENTRY_BYTES: u64 = 200_000_000;

const MANIFEST: &str = "manifest.json";
const DOCUMENT: &str = "document.json";
pub(crate) const THUMBNAIL: &str = "thumbnail.png";
pub(crate) const THUMBNAIL_AVIF: &str = "thumbnail.avif";
/// Only in published libraries.
pub(crate) const LIBRARY: &str = "library.json";

#[derive(Serialize, Deserialize)]
pub(crate) struct Manifest {
    format_version: u32,
    app_version: String,
    /// In a recovery copy, the file that was open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<PathBuf>,
}

/// Writes a zip archive with JSON files inside.
pub fn write(document: &Document, target: impl Write + Seek) -> Result<(), FileError> {
    write_with(document, &Extras::default(), target)
}

/// What a file can contain besides its document.
#[derive(Default)]
pub(crate) struct Extras<'a> {
    pub thumbnail: Option<&'a [u8]>,
    /// See `Manifest::original`.
    pub original: Option<&'a Path>,
    pub library: Option<&'a Library>,
}

pub(crate) fn write_with(
    document: &Document,
    extras: &Extras,
    target: impl Write + Seek,
) -> Result<(), FileError> {
    let manifest = Manifest {
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        original: extras.original.map(Path::to_owned),
    };
    let mut zip = ZipWriter::new(target);
    write_json(&mut zip, MANIFEST, &manifest)?;
    // Before the document, so it is found without reading far.
    if let Some(bytes) = extras.thumbnail {
        if let Some(avif) = compress::compress_thumbnail(bytes) {
            zip.start_file(THUMBNAIL_AVIF, compressed_already())?;
            zip.write_all(&avif)?;
        } else {
            let name = if compress::is_avif(bytes) {
                THUMBNAIL_AVIF
            } else {
                THUMBNAIL
            };
            zip.start_file(name, compressed_already())?;
            zip.write_all(bytes)?;
        }
    }
    if let Some(library) = extras.library {
        write_json(&mut zip, LIBRARY, library)?;
    }
    let mut document = document.clone();
    document.remove_unused_items();
    document.remove_unused_assets();
    compress::compress_document_assets(&mut document);
    write_json(&mut zip, DOCUMENT, &document)?;
    for id in document.used_assets() {
        if let Some(asset) = document.asset(id) {
            zip.start_file(asset_name(id), compressed_already())?;
            zip.write_all(&asset.bytes)?;
        }
    }
    zip.finish()?;
    Ok(())
}

/// Trying to compress a picture again would only cost time.
fn compressed_already() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(Stored)
}

fn asset_name(id: AssetId) -> String {
    format!("assets/{id}")
}

/// Compact JSON with XZ (LZMA2) compression (falling back to Deflate for tiny manifests
/// where XZ's header would cost more). Retains 100% of the document while minimizing `.dnk`
/// file and Google Drive sync size.
fn write_json(
    zip: &mut ZipWriter<impl Write + Seek>,
    name: &str,
    value: &impl Serialize,
) -> Result<(), FileError> {
    let json = serde_json::to_vec(value).map_err(|error| FileError::Io(error.into()))?;
    let options = if json.len() >= 256 {
        SimpleFileOptions::default()
            .compression_method(Xz)
            .compression_level(Some(6))
    } else {
        SimpleFileOptions::default().compression_level(Some(9))
    };
    zip.start_file(name, options)?;
    zip.write_all(&json)?;
    Ok(())
}

pub fn read(source: impl Read + Seek) -> Result<Document, FileError> {
    let mut zip = ZipArchive::new(source)?;
    let manifest = read_manifest(&mut zip)?;
    if manifest.format_version > FORMAT_VERSION {
        return Err(FileError::TooNew);
    }
    let json = read_entry(&mut zip, DOCUMENT)?;
    let mut document = parse(&json, manifest.format_version)?;
    document.validate()?;
    document.load_assets(|id| read_entry(&mut zip, &asset_name(id)))?;
    Ok(document)
}

pub(crate) fn read_manifest(zip: &mut ZipArchive<impl Read + Seek>) -> Result<Manifest, FileError> {
    Ok(serde_json::from_slice(&read_entry(zip, MANIFEST)?)?)
}

/// Reads only the start of the document, because it can be large. The kind is its first
/// field, and designs leave it out.
pub(crate) fn read_kind(zip: &mut ZipArchive<impl Read + Seek>) -> Result<DocumentKind, FileError> {
    let mut start = vec![];
    zip.by_name(DOCUMENT)?.take(64).read_to_end(&mut start)?;
    let start = String::from_utf8_lossy(&start);
    // The texts between quotes: the name of the first field, and its value.
    let mut texts = start.split('"').skip(1).step_by(2);
    match (texts.next(), texts.next()) {
        (Some("kind"), Some(kind)) => Ok(serde_json::from_value(kind.into())?),
        _ => Ok(DocumentKind::Design),
    }
}

fn parse(json: &[u8], version: u32) -> Result<Document, FileError> {
    if version == FORMAT_VERSION {
        return Ok(serde_json::from_slice(json)?);
    }
    let mut json: Value = serde_json::from_slice(json)?;
    for upgrade in UPGRADES.iter().skip(version.saturating_sub(1) as usize) {
        upgrade(&mut json);
    }
    Ok(serde_json::from_value(json)?)
}

/// Entries are only found by names that we know, and are never written to the disk. So
/// a manipulated path inside the archive has no effect. The limit counts what really
/// comes out, because the size that the archive states can be a lie.
pub(crate) fn read_entry(
    zip: &mut ZipArchive<impl Read + Seek>,
    name: &str,
) -> Result<Vec<u8>, FileError> {
    let mut content = vec![];
    let mut entry = zip.by_name(name)?.take(MAX_ENTRY_BYTES + 1);
    entry.read_to_end(&mut content).map_err(|error| {
        if error.raw_os_error().is_none() {
            FileError::Damaged(error.to_string())
        } else {
            FileError::from(error)
        }
    })?;
    if content.len() as u64 > MAX_ENTRY_BYTES {
        return Err(FileError::Damaged("it is too large".to_owned()));
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{
        Asset, Color, Component, DocumentKind, ImageFormat, ImageMode, Instance, Node, NodeKind,
        Op, Page, PageId, Paint, Parent, Prop, sample,
    };
    use std::io::Cursor;

    fn bytes(document: &Document) -> Vec<u8> {
        let mut file = Cursor::new(vec![]);
        write(document, &mut file).unwrap();
        file.into_inner()
    }

    #[test]
    fn a_saved_document_is_equal_when_it_is_read() {
        let original = read(Cursor::new(bytes(&sample::cards(60)))).unwrap();
        // The first time, colors were rounded to 256 steps. Now everything must be exact.
        let again = read(Cursor::new(bytes(&original))).unwrap();
        assert_eq!(again, original);
        assert_eq!(original.pages(), sample::cards(60).pages());
    }

    #[test]
    fn compact_json_with_max_deflate_is_smaller_than_pretty_json() {
        let document = sample::cards(60);
        let compressed = bytes(&document);

        let mut pretty_buf = Cursor::new(vec![]);
        let mut zip = ZipWriter::new(&mut pretty_buf);
        zip.start_file(DOCUMENT, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec_pretty(&document).unwrap())
            .unwrap();
        zip.finish().unwrap();

        assert!(compressed.len() < pretty_buf.into_inner().len());
    }

    #[test]
    fn the_notes_of_a_deck_are_saved() {
        let mut deck = Document::of_kind(DocumentKind::Deck);
        deck.add_page("Page 1");
        deck.tidy_slides().unwrap();
        let node = deck.slides()[0];
        let prop = Prop::Notes("Say \"hello\"\nand go on".to_owned());
        deck.apply(Op::Set { node, prop }).unwrap();
        let opened = read(Cursor::new(bytes(&deck))).unwrap();
        assert_eq!(opened.slides(), [node]);
        assert_eq!(opened.node(node), deck.node(node));
    }

    #[test]
    fn the_kind_is_known_without_reading_the_document() {
        for kind in [
            DocumentKind::Design,
            DocumentKind::Board,
            DocumentKind::Deck,
        ] {
            let mut document = Document::of_kind(kind);
            document.add_page("kind");
            let mut zip = ZipArchive::new(Cursor::new(bytes(&document))).unwrap();
            assert_eq!(read_kind(&mut zip).unwrap(), kind);
        }
    }

    /// Two layers with the same picture, and a picture without a layer.
    fn with_images() -> Document {
        let mut document = sample::cards(2);
        let page = Parent::Page(document.pages()[0].id);
        let [used, _] = [b"used", b"none"].map(|content| {
            document.add_asset(Asset {
                format: ImageFormat::Png,
                width: 4,
                height: 2,
                bytes: content.as_slice().into(),
            })
        });
        for _ in 0..2 {
            let rect = Rect::new(0.0, 0.0, 40.0, 20.0);
            let mut node = Node::rectangle(page, "Image", rect, Color::hex(0));
            node.fills[0].paint = Paint::Image {
                asset: used,
                mode: ImageMode::Fit,
            };
            document.add_node(node).unwrap();
        }
        document
    }

    #[test]
    fn used_images_are_saved_once() {
        let document = with_images();
        let bytes = bytes(&document);
        let zip = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(zip.len(), 3);
        let opened = read(Cursor::new(&bytes)).unwrap();
        let used = document.used_assets().pop_first().unwrap();
        assert_eq!(opened.asset(used), document.asset(used));
    }

    #[test]
    fn deleted_components_are_saved_while_instances_need_them() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let removed = Page::new(PageId::REMOVED, "Removed components");
        let insert = Op::InsertPage {
            page: removed,
            index: 1,
        };
        document.apply(insert).unwrap();
        let [needed, _] = [(); 2].map(|()| {
            let parent = Parent::Page(PageId::REMOVED);
            let mut node = Node::frame(parent, "Button", Rect::new(0.0, 0.0, 10.0, 10.0));
            node.component = Some(Component::default());
            document.add_node(node).unwrap()
        });
        let kind = NodeKind::Instance(Instance::new(needed));
        let node = Node::new(page, "Button", Rect::ZERO, kind);
        document.add_node(node).unwrap();
        let opened = read(Cursor::new(bytes(&document))).unwrap();
        let removed = opened.children(Parent::Page(PageId::REMOVED));
        assert_eq!(removed, Some(&[needed][..]));
        assert_eq!(opened.pages().len(), 1);
    }

    #[test]
    fn real_png_assets_are_compressed_to_avif_and_round_trip() {
        let mut img = image::RgbaImage::new(128, 128);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            *pixel = image::Rgba([(x * 2) as u8, (y * 2) as u8, ((x + y) % 255) as u8, 255]);
        }
        let mut png = Cursor::new(vec![]);
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();

        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let id = document.add_asset(Asset {
            format: ImageFormat::Png,
            width: 128,
            height: 128,
            bytes: png.clone().into(),
        });
        let mut node = Node::rectangle(
            page,
            "Photo",
            Rect::new(0.0, 0.0, 128.0, 128.0),
            Color::hex(0),
        );
        node.fills[0].paint = Paint::Image {
            asset: id,
            mode: ImageMode::Fill,
        };
        document.add_node(node).unwrap();

        let saved = bytes(&document);
        let opened = read(Cursor::new(&saved)).unwrap();
        let new_id = opened.used_assets().pop_first().unwrap();
        let asset = opened.asset(new_id).unwrap();
        assert_eq!(asset.format, ImageFormat::Avif);
        assert_eq!((asset.width, asset.height), (128, 128));
        assert!(asset.bytes.len() < png.len());

        // Re-saving an already-AVIF document must not re-encode the asset.
        let resaved = read(Cursor::new(bytes(&opened))).unwrap();
        assert_eq!(resaved, opened);
    }

    #[test]
    fn a_changed_image_is_noticed() {
        let mut bytes = bytes(&with_images());
        let place = bytes.windows(4).position(|part| part == b"used").unwrap();
        bytes[place] = b'U';
        assert!(matches!(
            read(Cursor::new(bytes)),
            Err(FileError::Damaged(_))
        ));
    }

    #[test]
    fn a_newer_version_is_refused() {
        let mut file = Cursor::new(vec![]);
        let mut zip = ZipWriter::new(&mut file);
        let manifest = Manifest {
            format_version: FORMAT_VERSION + 1,
            app_version: String::new(),
            original: None,
        };
        write_json(&mut zip, MANIFEST, &manifest).unwrap();
        zip.finish().unwrap();
        assert!(matches!(read(file), Err(FileError::TooNew)));
    }

    #[test]
    fn something_else_is_refused() {
        let text = Cursor::new(b"This is not a zip archive.");
        assert!(matches!(read(text), Err(FileError::Damaged(_))));
    }
}
