//! Draws pictures on a second thread, so the window never waits for them.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use draftnook_doc::kurbo::Affine;
use draftnook_scene::Scene;
use eframe::egui::{ColorImage, Context};

use crate::previews::image;

#[derive(Clone)]
pub struct Request {
    /// Both threads read the same scene. That is safe because nobody can change it.
    pub scene: Arc<Scene>,
    pub target: Target,
}

/// The part of the page a picture shows, and its size in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub view: Affine,
    pub size: [u32; 2],
}

pub struct Picture {
    pub image: ColorImage,
    pub target: Target,
    pub scene: Arc<Scene>,
}

pub struct Renderer {
    requests: Sender<Request>,
    pictures: Receiver<Picture>,
}

impl Renderer {
    /// The thread ends by itself when the `Renderer` is dropped, because the channel
    /// closes then.
    pub fn start(ctx: Context) -> Self {
        let (requests, incoming) = channel();
        let (outgoing, pictures) = channel();
        thread::spawn(move || {
            while let Ok(request) = incoming.recv() {
                let Some(picture) = draw(&newest(request, &incoming)) else {
                    continue;
                };
                if outgoing.send(picture).is_err() {
                    break;
                }
                // Without this, the window would show the picture only at its next event.
                ctx.request_repaint();
            }
        });
        Self { requests, pictures }
    }

    pub fn request(&self, request: Request) {
        // Sending fails only if the thread is gone. The last picture then stays visible.
        let _ = self.requests.send(request);
    }

    /// The newest finished picture since the last call.
    pub fn picture(&self) -> Option<Picture> {
        self.pictures.try_iter().last()
    }
}

/// Skips to the last request that is waiting. Drawing the ones before it would only
/// delay the picture that is needed now.
fn newest<T>(first: T, waiting: &Receiver<T>) -> T {
    waiting.try_iter().last().unwrap_or(first)
}

fn draw(request: &Request) -> Option<Picture> {
    let target = request.target;
    let [width, height] = target.size;
    let pixmap = draftnook_render::render_page(&request.scene, target.view, width, height)?;
    Some(Picture {
        image: image(&pixmap),
        target,
        scene: Arc::clone(&request.scene),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_newest_request_wins() {
        let (sender, waiting) = channel();
        for number in [2, 3] {
            sender.send(number).unwrap();
        }
        assert_eq!(newest(1, &waiting), 3);
        assert_eq!(newest(4, &waiting), 4);
    }

    #[test]
    fn the_last_picture_belongs_to_the_last_request() {
        let renderer = Renderer::start(Context::default());
        let target = |zoom| Target {
            view: Affine::scale(zoom),
            size: [8, 8],
        };
        for zoom in [1.0, 2.0, 3.0] {
            renderer.request(Request {
                scene: Arc::default(),
                target: target(zoom),
            });
        }
        // How many of the first two are skipped depends on the speed of the thread.
        let wait = Duration::from_secs(10);
        while renderer.pictures.recv_timeout(wait).unwrap().target != target(3.0) {}
        assert!(renderer.picture().is_none());
    }
}
