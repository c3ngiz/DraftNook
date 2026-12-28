//! Files on the disk. Saving never leaves half of a file behind.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use draftnook_doc::{Document, DocumentKind, Library};
use serde::Serialize;
use zip::ZipArchive;

use crate::FileError;
use crate::archive::{
    Extras, LIBRARY, THUMBNAIL, THUMBNAIL_AVIF, read, read_entry, read_kind, read_manifest,
    write_with,
};

pub fn open(path: &Path) -> Result<Document, FileError> {
    read(BufReader::new(File::open(path)?))
}

/// `thumbnail` is a small PNG that the library shows.
pub fn save(document: &Document, thumbnail: Option<&[u8]>, path: &Path) -> Result<(), FileError> {
    let extras = Extras {
        thumbnail,
        ..Extras::default()
    };
    replace(path, |file| write_with(document, &extras, file))
}

/// For small files next to the designs, with the same safety as saving a design.
pub fn save_json(value: &impl Serialize, path: &Path) -> Result<(), FileError> {
    replace(path, |file| {
        let json = serde_json::to_vec_pretty(value).map_err(io::Error::from)?;
        Ok(file.write_all(&json)?)
    })
}

/// Saves a recovery copy, which remembers the file that it belongs to.
pub fn save_copy(
    document: &Document,
    original: Option<&Path>,
    path: &Path,
) -> Result<(), FileError> {
    let extras = Extras {
        original,
        ..Extras::default()
    };
    replace(path, |file| write_with(document, &extras, file))
}

/// A published library is a design with a list of what it offers.
pub fn save_library(library: &Library, path: &Path) -> Result<(), FileError> {
    let extras = Extras {
        library: Some(library),
        ..Extras::default()
    };
    replace(path, |file| write_with(&library.document, &extras, file))
}

pub fn open_library(path: &Path) -> Result<Library, FileError> {
    Ok(Library {
        document: open(path)?,
        ..library_info(path)?
    })
}

fn archive(path: &Path) -> Result<ZipArchive<BufReader<File>>, FileError> {
    Ok(ZipArchive::new(BufReader::new(File::open(path)?))?)
}

/// Everything except for the document, which stays empty. Fast enough for a list.
pub fn library_info(path: &Path) -> Result<Library, FileError> {
    let mut zip = archive(path)?;
    Ok(serde_json::from_slice(&read_entry(&mut zip, LIBRARY)?)?)
}

/// What the library shows of a file, without reading all of it: its kind, and the small
/// picture that was saved with it. Older files have no picture.
pub fn preview(path: &Path) -> Result<(DocumentKind, Option<Vec<u8>>), FileError> {
    let mut zip = archive(path)?;
    // The picture is still good if only a newer version knows the kind.
    let kind = read_kind(&mut zip).unwrap_or_default();
    let thumbnail = read_entry(&mut zip, THUMBNAIL_AVIF)
        .or_else(|_| read_entry(&mut zip, THUMBNAIL))
        .ok();
    Ok((kind, thumbnail))
}

/// The file that a recovery copy belongs to.
pub(crate) fn original(copy: &Path) -> Option<PathBuf> {
    let mut zip = archive(copy).ok()?;
    read_manifest(&mut zip).ok()?.original
}

/// The time and size of a file. If they change, another program has written to it.
pub type Stamp = (SystemTime, u64);

pub fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// Writes next to the file first and then puts the result in its place. At any moment,
/// a crash leaves either the complete old file or the complete new one.
fn replace(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), FileError>,
) -> Result<(), FileError> {
    // In the same folder, because a rename to another drive is a slow copy.
    let mut temporary = OsString::from(path);
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);
    let result = write_new(temporary, write).and_then(|()| Ok(rename(temporary, path)?));
    if result.is_err() {
        // The first error is the interesting one.
        let _ = fs::remove_file(temporary);
    }
    result
}

fn write_new(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), FileError>,
) -> Result<(), FileError> {
    let mut file = BufWriter::new(File::create(path)?);
    write(&mut file)?;
    file.flush()?;
    // Until here, Windows may keep the content in memory only.
    file.get_ref().sync_all()?;
    Ok(())
}

/// OneDrive or a virus scanner can lock a file for a moment.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..5 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(150));
    }
    fs::rename(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;

    /// An empty folder that only this test uses.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("draftnook-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn files(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn a_kind_from_a_newer_version_still_has_its_picture() {
        let folder = folder("new-kind");
        let path = folder.join("New.dnk");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        let entries = [
            (THUMBNAIL, "png"),
            ("document.json", r#"{"kind": "Booklet"}"#),
        ];
        for (name, text) in entries {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let expected = (DocumentKind::Design, Some(b"png".to_vec()));
        assert_eq!(preview(&path).unwrap(), expected);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn saving_replaces_the_old_file() {
        let folder = folder("replace");
        let path = folder.join("Entwürfe 1.dnk");
        save(&sample::cards(5), None, &path).unwrap();
        assert_eq!(preview(&path).unwrap().1, None);
        save(&sample::cards(10), Some(b"png"), &path).unwrap();
        assert_eq!(preview(&path).unwrap().1, Some(b"png".to_vec()));
        let opened = open(&path).unwrap();
        assert_eq!(opened.pages(), sample::cards(10).pages());
        assert_eq!(files(&folder), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_failed_save_leaves_the_old_file() {
        let folder = folder("failed");
        let path = folder.join("a.dnk");
        save(&sample::cards(5), None, &path).unwrap();
        let before = fs::read(&path).unwrap();
        let result = replace(&path, |file| {
            file.write_all(b"half of the con")?;
            Err(io::Error::from(io::ErrorKind::StorageFull).into())
        });
        assert!(matches!(result, Err(FileError::Io(_))));
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(files(&folder), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
