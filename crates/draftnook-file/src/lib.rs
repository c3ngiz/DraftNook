//! Reads and writes .dnk files, including upgrades and recovery.

mod disk;
mod error;
mod lock;
mod recovery;
mod tokens;

use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use draftnook_doc::{AssetId, Document, Library};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zip::CompressionMethod::Stored;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

pub use disk::{
    Stamp, library_info, open, open_library, save, save_copy, save_json, save_library, stamp,
    thumbnail,
};
pub use error::FileError;
pub use lock::{InUse, Lock, is_in_use};
pub use recovery::{Leftover, Recovery};
pub use tokens::{TokenError, TokenFile, TokenImport, export_tokens, import_tokens};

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
const THUMBNAIL: &str = "thumbnail.png";
/// Only in published libraries.
const LIBRARY: &str = "library.json";

#[derive(Serialize, Deserialize)]
struct Manifest {
    format_version: u32,
    app_version: String,
    /// In a recovery copy, the file that was open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original: Option<PathBuf>,
}

/// Writes a zip archive with JSON files inside.
pub fn write(document: &Document, target: impl Write + Seek) -> Result<(), FileError> {
    write_with(document, &Extras::default(), target)
}

/// What a file can contain besides its document.
#[derive(Default)]
struct Extras<'a> {
    thumbnail: Option<&'a [u8]>,
    /// See `Manifest::original`.
    original: Option<&'a Path>,
    library: Option<&'a Library>,
}

fn write_with(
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
    if let Some(png) = extras.thumbnail {
        zip.start_file(THUMBNAIL, compressed_already())?;
        zip.write_all(png)?;
    }
    if let Some(library) = extras.library {
        write_json(&mut zip, LIBRARY, library)?;
    }
    let mut document = document.clone();
    document.remove_unused_items();
    document.remove_unused_assets();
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

/// JSON with line breaks. The archive is compressed anyway, and people can read it.
fn write_json(
    zip: &mut ZipWriter<impl Write + Seek>,
    name: &str,
    value: &impl Serialize,
) -> Result<(), FileError> {
    zip.start_file(name, SimpleFileOptions::default())?;
    let json = serde_json::to_vec_pretty(value).map_err(|error| FileError::Io(error.into()))?;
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

fn read_manifest(zip: &mut ZipArchive<impl Read + Seek>) -> Result<Manifest, FileError> {
    Ok(serde_json::from_slice(&read_entry(zip, MANIFEST)?)?)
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
fn read_entry(zip: &mut ZipArchive<impl Read + Seek>, name: &str) -> Result<Vec<u8>, FileError> {
    let mut content = vec![];
    let mut entry = zip.by_name(name)?.take(MAX_ENTRY_BYTES + 1);
    entry.read_to_end(&mut content)?;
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

    pub fn bytes(document: &Document) -> Vec<u8> {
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
