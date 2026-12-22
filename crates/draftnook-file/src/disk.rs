use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use draftnook_doc::Document;

use crate::{FileError, read, write};

pub fn open(path: &Path) -> Result<Document, FileError> {
    read(BufReader::new(File::open(path)?))
}

pub fn save(document: &Document, path: &Path) -> Result<(), FileError> {
    replace(path, |file| write(document, file))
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
    use std::path::PathBuf;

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
    fn saving_replaces_the_old_file() {
        let folder = folder("replace");
        let path = folder.join("Entwürfe 1.dnk");
        save(&sample::cards(5), &path).unwrap();
        save(&sample::cards(10), &path).unwrap();
        let opened = open(&path).unwrap();
        assert_eq!(opened.pages(), sample::cards(10).pages());
        assert_eq!(files(&folder), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_failed_save_leaves_the_old_file() {
        let folder = folder("failed");
        let path = folder.join("a.dnk");
        save(&sample::cards(5), &path).unwrap();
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
