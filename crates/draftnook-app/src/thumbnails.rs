//! The small pictures and the kinds of the files in the library, read on another thread.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::SystemTime;

use draftnook_doc::DocumentKind;
use draftnook_library::Entry;
use draftnook_render::Pixmap;
use eframe::egui::{ColorImage, Context, TextureHandle};

use crate::previews::image;

pub struct Thumbnails {
    wanted: Sender<PathBuf>,
    loaded: Receiver<(PathBuf, DocumentKind, Option<ColorImage>)>,
    /// With the date of the file, so a changed file is read again.
    known: HashMap<PathBuf, (SystemTime, Preview)>,
}

/// Until a file is read, it counts as a design without a picture. The same is true for
/// damaged files, and for those that are only in the cloud.
#[derive(Default)]
pub struct Preview {
    pub kind: DocumentKind,
    pub picture: Option<TextureHandle>,
}

impl Thumbnails {
    pub fn new(ctx: &Context) -> Self {
        let (wanted, next) = channel::<PathBuf>();
        let (send, loaded) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            for path in next {
                let (kind, png) = draftnook_file::preview(&path).unwrap_or_default();
                let image = png.and_then(|png| decode(&png));
                if send.send((path, kind, image)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            wanted,
            loaded,
            known: HashMap::new(),
        }
    }

    /// `None` for files that are only in the cloud.
    pub fn get(&mut self, ctx: &Context, entry: &Entry) -> Option<&Preview> {
        for (path, kind, image) in self.loaded.try_iter() {
            if let Some((_, preview)) = self.known.get_mut(&path) {
                let load = |image| ctx.load_texture("thumbnail", image, Default::default());
                let picture = image.map(load);
                *preview = Preview { kind, picture };
            }
        }
        let is_known = |(date, _): &(SystemTime, _)| *date == entry.modified;
        // Reading a file that is only in the cloud would download all of it.
        if !self.known.get(&entry.path).is_some_and(is_known) && entry.is_local {
            // Keeps the old picture until the new one is there.
            let old = self.known.remove(&entry.path).map(|(_, old)| old);
            let old = old.unwrap_or_default();
            self.known.insert(entry.path.clone(), (entry.modified, old));
            // Without the thread, there are only no pictures.
            let _ = self.wanted.send(entry.path.clone());
        }
        self.known.get(&entry.path).map(|(_, preview)| preview)
    }
}

fn decode(png: &[u8]) -> Option<ColorImage> {
    Some(image(&Pixmap::decode_png(png).ok()?))
}
