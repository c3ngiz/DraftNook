//! Reads files that become layers, without stopping the window meanwhile.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use draftnook_doc::Document;
use draftnook_import::{Import, ImportError, MAX_FILE_BYTES};
use eframe::egui::{ColorImage, Context, Pos2};

pub struct Importer {
    sender: Sender<Imported>,
    results: Receiver<Imported>,
}

pub struct Imported {
    pub documents: Vec<Document>,
    /// The files that could not be read, or only in part, with the reasons.
    pub errors: Vec<String>,
    /// Where the files were dropped on the screen.
    pub position: Option<Pos2>,
}

impl Importer {
    pub fn new() -> Self {
        let (sender, results) = channel();
        Self { sender, results }
    }

    pub fn next(&self) -> Option<Imported> {
        self.results.try_recv().ok()
    }

    pub fn read_files(&self, ctx: &Context, paths: Vec<PathBuf>, position: Option<Pos2>) {
        self.start(ctx, position, move || {
            let read = |path: PathBuf| (file_name(&path), read_file(&path));
            paths.into_iter().map(read).collect()
        });
    }

    pub fn read_pixels(&self, ctx: &Context, image: &ColorImage) {
        let size = image.resolution().map(|side| side as u32);
        let colors = image.pixels().iter();
        let rgba = colors.flat_map(|color| color.to_srgba_unmultiplied());
        let rgba: Vec<_> = rgba.collect();
        self.start(ctx, None, move || {
            let name = "Image".to_owned();
            let unsupported = BTreeSet::new();
            let import = draftnook_import::pixels(&name, size, rgba).map(|document| Import {
                document,
                unsupported,
            });
            vec![(name, import)]
        });
    }

    fn start(
        &self,
        ctx: &Context,
        position: Option<Pos2>,
        read: impl FnOnce() -> Vec<(String, Result<Import, ImportError>)> + Send + 'static,
    ) {
        let (ctx, sender) = (ctx.clone(), self.sender.clone());
        thread::spawn(move || {
            let mut imported = Imported {
                documents: vec![],
                errors: vec![],
                position,
            };
            for (name, result) in read() {
                match result {
                    Ok(import) => {
                        if !import.unsupported.is_empty() {
                            let parts = Vec::from_iter(import.unsupported).join(", ");
                            let message =
                                format!("{name}: Not everything could be read. Missing: {parts}.");
                            imported.errors.push(message);
                        }
                        imported.documents.push(import.document);
                    }
                    Err(error) => imported.errors.push(format!("{name}: {error}")),
                }
            }
            // Fails only if the window was closed meanwhile.
            let _ = sender.send(imported);
            ctx.request_repaint();
        });
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn read_file(path: &Path) -> Result<Import, ImportError> {
    if fs::metadata(path)?.len() > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge);
    }
    let name = path.file_stem().unwrap_or(path.as_os_str());
    draftnook_import::read(&name.to_string_lossy(), fs::read(path)?)
}
