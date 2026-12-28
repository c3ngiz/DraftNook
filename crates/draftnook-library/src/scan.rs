//! Finds the designs in the library folder.

use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Everything in the library folder and the folders inside of it.
#[derive(Debug, Default)]
pub struct Listing {
    pub files: Vec<Entry>,
    pub folders: Vec<PathBuf>,
    /// What could not be read, and why. The rest is still complete.
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub modified: SystemTime,
    /// In bytes.
    pub size: u64,
    /// False while the content is only in the cloud.
    pub is_local: bool,
}

impl Entry {
    pub fn name(&self) -> String {
        name(&self.path)
    }
}

/// The name of a file or folder without its ending.
pub fn name(path: &Path) -> String {
    let name = match is_design(path) {
        true => path.file_stem(),
        false => path.file_name(),
    };
    name.unwrap_or_default().to_string_lossy().into_owned()
}

fn is_design(path: &Path) -> bool {
    let ending = path.extension();
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case("dnk"))
}

/// Reads names and dates only. With OneDrive, opening a file could start a download.
pub fn scan(root: &Path) -> io::Result<Listing> {
    let mut listing = Listing::default();
    let mut open = vec![];
    for entry in fs::read_dir(root)? {
        open.push((root.to_owned(), entry));
    }
    while let Some((folder, entry)) = open.pop() {
        let result = entry.and_then(|entry| listing.add(&entry));
        match result {
            Ok(Some(folder)) => match fs::read_dir(&folder) {
                Ok(entries) => open.extend(entries.map(|entry| (folder.clone(), entry))),
                Err(error) => listing.problem(&folder, &error),
            },
            Ok(None) => {}
            Err(error) => listing.problem(&folder, &error),
        }
    }
    listing.folders.sort();
    listing.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(listing)
}

/// OneDrive marks files that it would download when a program reads them.
#[cfg(windows)]
fn is_local(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    // FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    metadata.file_attributes() & 0x0040_0000 == 0
}

/// macOS marks placeholders for files whose contents are only in the cloud.
#[cfg(target_os = "macos")]
fn is_local(metadata: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;

    // SF_DATALESS
    metadata.st_flags() & 0x4000_0000 == 0
}

#[cfg(not(any(windows, target_os = "macos")))]
fn is_local(_: &Metadata) -> bool {
    true
}

impl Listing {
    fn problem(&mut self, path: &Path, error: &io::Error) {
        self.problems.push(format!("{}: {error}", path.display()));
    }

    /// Returns the path of a folder that must be read, too.
    fn add(&mut self, entry: &DirEntry) -> io::Result<Option<PathBuf>> {
        let path = entry.path();
        // Links are not followed, because they can lead back to where they are.
        let kind = entry.file_type()?;
        // Our own trash, and folders of other tools such as `.git`.
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            return Ok(None);
        }
        if kind.is_dir() {
            self.folders.push(path.clone());
            return Ok(Some(path));
        }
        if kind.is_file() && is_design(&path) {
            let metadata = entry.metadata()?;
            self.files.push(Entry {
                path,
                modified: metadata.modified()?,
                size: metadata.len(),
                is_local: is_local(&metadata),
            });
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn finds_designs_in_all_folders() {
        let folder = Folder::new("scan");
        assert!(scan(&folder.path).unwrap().files.is_empty());
        for path in [
            "B.dnk",
            "Bank/A.DNK",
            "Bank/Old/C.v2.dnk",
            "Bank/notes.txt",
            ".trash/1/D.dnk",
        ] {
            folder.write(path);
        }
        let listing = scan(&folder.path).unwrap();
        // A damaged file is listed as well. Only opening it shows what is wrong.
        let names: Vec<_> = listing.files.iter().map(Entry::name).collect();
        assert_eq!(names, ["B", "A", "C.v2"]);
        assert_eq!(listing.files[0].size, 4);
        assert!(listing.files.iter().all(|entry| entry.is_local));
        let folders: Vec<_> = listing.folders.iter().map(|path| name(path)).collect();
        assert_eq!(folders, ["Bank", "Old"]);
        assert!(listing.problems.is_empty());
        assert!(scan(&folder.path.join("Missing")).is_err());
    }
}
