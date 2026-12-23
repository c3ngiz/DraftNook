//! The small pictures of the library, read on another thread.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::SystemTime;

use draftnook_library::Entry;
use draftnook_render::Pixmap;
use eframe::egui::{ColorImage, Context, TextureHandle};

pub struct Thumbnails {
    wanted: Sender<PathBuf>,
    loaded: Receiver<(PathBuf, Option<ColorImage>)>,
    /// With the date of the file, so a changed file is read again.
    known: HashMap<PathBuf, (SystemTime, Option<TextureHandle>)>,
}

impl Thumbnails {
    pub fn new(ctx: &Context) -> Self {
        let (wanted, next) = channel::<PathBuf>();
        let (send, loaded) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            for path in next {
                let image = draftnook_file::thumbnail(&path).and_then(|png| decode(&png));
                if send.send((path, image)).is_err() {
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

    /// `None` while it is read, and for files that have none.
    pub fn get(&mut self, ctx: &Context, entry: &Entry) -> Option<&TextureHandle> {
        for (path, image) in self.loaded.try_iter() {
            if let Some((_, texture)) = self.known.get_mut(&path) {
                *texture =
                    image.map(|image| ctx.load_texture("thumbnail", image, Default::default()));
            }
        }
        let is_known = |(date, _): &(SystemTime, _)| *date == entry.modified;
        // Reading a file that is only in the cloud would download all of it.
        if !self.known.get(&entry.path).is_some_and(is_known) && entry.is_local {
            // Keeps the old picture until the new one is there.
            let old = self.known.remove(&entry.path).and_then(|(_, old)| old);
            self.known.insert(entry.path.clone(), (entry.modified, old));
            // Without the thread, there are only no pictures.
            let _ = self.wanted.send(entry.path.clone());
        }
        self.known.get(&entry.path)?.1.as_ref()
    }
}

fn decode(png: &[u8]) -> Option<ColorImage> {
    let picture = Pixmap::decode_png(png).ok()?;
    let size = [picture.width() as usize, picture.height() as usize];
    Some(ColorImage::from_rgba_premultiplied(size, picture.data()))
}
