//! Draws pictures on a second thread, so the window never waits for them.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use draftnook_doc::kurbo::{Affine, Rect};
use draftnook_scene::{Scene, ShapeKind};
use eframe::egui::{ColorImage, Context};

use crate::previews::image;

pub struct Request {
    /// Both threads read the same scene. That is safe because nobody can change it.
    pub scene: Arc<Scene>,
    pub target: Target,
    /// The scene already in the texture, with exactly this target.
    pub base: Option<Arc<Scene>>,
}

/// The part of the page a picture shows, and its size in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub view: Affine,
    pub size: [u32; 2],
}

pub struct Picture {
    pub update: Option<Update>,
    pub target: Target,
    pub scene: Arc<Scene>,
}

pub enum Update {
    Full(ColorImage),
    Partial {
        origin: [usize; 2],
        image: ColorImage,
    },
    Unchanged,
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
                let picture = Picture {
                    update: draw(&request),
                    target: request.target,
                    scene: request.scene,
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

    pub fn request(&self, request: Request) -> bool {
        // Sending fails only if the thread is gone. The last picture then stays visible.
        self.requests.send(request).is_ok()
    }

    pub fn picture(&self) -> Option<Picture> {
        self.pictures.try_recv().ok()
    }
}

fn draw(request: &Request) -> Option<Update> {
    let target = request.target;
    if let Some(base) = &request.base {
        match changed_region(base, &request.scene, target) {
            Region::Unchanged => return Some(Update::Unchanged),
            Region::Partial(rect) => {
                let view = Affine::translate(-rect.origin().to_vec2()) * target.view;
                let size = [rect.width() as u32, rect.height() as u32];
                if let Some(image) = render(&request.scene, view, size) {
                    return Some(Update::Partial {
                        origin: [rect.x0 as usize, rect.y0 as usize],
                        image,
                    });
                }
            }
            Region::Full => {}
        }
    }
    render(&request.scene, target.view, target.size).map(Update::Full)
}

fn render(scene: &Scene, view: Affine, [width, height]: [u32; 2]) -> Option<ColorImage> {
    draftnook_render::render_page(scene, view, width, height)
        .as_ref()
        .map(image)
}

enum Region {
    Full,
    Partial(Rect),
    Unchanged,
}

fn changed_region(before: &Scene, after: &Scene, target: Target) -> Region {
    if before.background != after.background
        || before.items.len() != after.items.len()
        || before.assets != after.assets
        || before.patterns != after.patterns
    {
        return Region::Full;
    }

    let pairs = before.items.iter().zip(&after.items).enumerate();
    let Some((index, (old, new))) = pairs
        .clone()
        .find(|(_, (old, new))| old.transform != new.transform)
    else {
        return if before.items == after.items {
            Region::Unchanged
        } else {
            Region::Full
        };
    };
    if !matches!(old.kind, ShapeKind::Rectangle(_))
        || old.end != index + 1
        || after
            .items
            .iter()
            .any(|item| item.mask.is_some() || item.visible_effects().next().is_some())
    {
        return Region::Full;
    }

    // A view change is handled by the caller. Here the rectangle may only translate.
    let mut translated = old.clone();
    translated.transform = old.transform.with_translation(new.transform.translation());
    translated.extent = new.extent;
    if &translated != new {
        return Region::Full;
    }
    for (other, (old, new)) in pairs {
        if other == index || old == new {
            continue;
        }
        // Moving a child may change the bounds used to cull its ancestors.
        if other < index && index < old.end {
            let mut bounded = old.clone();
            bounded.extent = new.extent;
            if &bounded == new {
                continue;
            }
        }
        return Region::Full;
    }

    let [width, height] = target.size.map(f64::from);
    let texture = Rect::new(0.0, 0.0, width, height);
    // Round outwards and leave two pixels for antialiasing at both positions.
    let affected = target
        .view
        .transform_rect_bbox(old.extent)
        .union(target.view.transform_rect_bbox(new.extent));
    if !affected.is_finite() {
        return Region::Full;
    }
    let rect = affected.inflate(2.0, 2.0).expand().intersect(texture);
    if rect.area() == 0.0 {
        Region::Unchanged
    } else if rect.area() >= texture.area() / 2.0 {
        Region::Full
    } else {
        Region::Partial(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{
        Blur, Color, Document, Effect, EffectKind, Node, Op, Parent, Prop, Stroke, Transform,
    };
    use draftnook_text::Fonts;
    use std::time::Duration;

    const TARGET: Target = Target {
        view: Affine::scale(1.25),
        size: [320, 240],
    };

    fn scenes(positions: &[(f64, f64)], in_frame: bool) -> Vec<Arc<Scene>> {
        let mut document = Document::new();
        let page = document.add_page("Canvas");
        let parent = Parent::Page(page);
        document.add_node(Node::rectangle(
            parent,
            "Behind",
            Rect::new(0.0, 0.0, 160.0, 75.0),
            Color::hex(0x4477AA),
        ));
        let container = if in_frame {
            Parent::Node(
                document
                    .add_node(Node::frame(
                        parent,
                        "Frame",
                        Rect::new(0.0, 0.0, 90.0, 95.0),
                    ))
                    .unwrap(),
            )
        } else {
            parent
        };
        let mut rectangle = Node::rectangle(
            container,
            "Moving",
            Rect::new(0.0, 0.0, 42.0, 25.0),
            Color::hex(0xFF9955).with_alpha(0.6),
        );
        rectangle
            .strokes
            .push(Stroke::solid(Color::hex(0x993311), 3.0));
        let moving = document.add_node(rectangle).unwrap();
        document.add_node(Node::rectangle(
            parent,
            "In front",
            Rect::new(55.0, 55.0, 110.0, 85.0),
            Color::hex(0x77AA44).with_alpha(0.8),
        ));
        let fonts = Fonts::new();
        positions
            .iter()
            .map(|&(x, y)| {
                document
                    .apply(Op::Set {
                        node: moving,
                        prop: Prop::Transform(Transform::at((x, y).into())),
                    })
                    .unwrap();
                Arc::new(draftnook_scene::build(&document, page, &fonts))
            })
            .collect()
    }

    #[test]
    fn rectangle_patches_match_full_renders_through_reversals_and_cancellation() {
        let positions = [
            (25.25, 45.0),
            (63.0, 50.25),
            (22.5, 40.0),
            (-15.0, 35.25),
            (25.25, 45.0),
        ];
        for in_frame in [false, true] {
            check_patches(&scenes(&positions, in_frame));
        }
    }

    fn check_patches(scenes: &[Arc<Scene>]) {
        let full = render(&scenes[0], TARGET.view, TARGET.size).unwrap();
        let texture_width = full.resolution()[0];
        let mut texture = full.pixels().to_vec();
        for pair in scenes.windows(2) {
            let update = draw(&Request {
                target: TARGET,
                scene: Arc::clone(&pair[1]),
                base: Some(Arc::clone(&pair[0])),
            });
            let Some(Update::Partial {
                origin: [x, y],
                image,
            }) = update
            else {
                panic!("expected a regional texture update");
            };
            assert!(image.pixels().len() < texture.len() / 4);
            for (row, pixels) in image
                .pixels()
                .chunks_exact(image.resolution()[0])
                .enumerate()
            {
                let start = (y + row) * texture_width + x;
                texture[start..start + pixels.len()].copy_from_slice(pixels);
            }
            let expected = render(&pair[1], TARGET.view, TARGET.size).unwrap();
            let mismatch = texture
                .iter()
                .zip(expected.pixels())
                .enumerate()
                .find(|(_, (patched, full))| patched != full);
            assert_eq!(mismatch, None);
        }
    }

    #[test]
    fn settling_an_identical_scene_leaves_the_texture_in_place() {
        let scenes = scenes(&[(15.0, 15.0), (15.0, 15.0)], false);
        assert!(matches!(
            changed_region(&scenes[0], &scenes[1], TARGET),
            Region::Unchanged
        ));
    }

    #[test]
    fn changes_that_cannot_use_the_cached_pixels_render_in_full() {
        let scenes = scenes(&[(25.0, 45.0), (35.0, 45.0)], false);
        let mut masked = (*scenes[1]).clone();
        masked.items[0].mask = Some(draftnook_doc::MaskMode::Alpha);
        let mut before = (*scenes[0]).clone();
        before.items[0].mask = masked.items[0].mask;
        assert!(matches!(
            changed_region(&before, &masked, TARGET),
            Region::Full
        ));

        let mut before = (*scenes[0]).clone();
        let mut after = (*scenes[1]).clone();
        let blur = Effect::new(EffectKind::BackgroundBlur(Blur::new(10.0)));
        before.items[2].effects.push(blur.clone());
        after.items[2].effects.push(blur);
        assert!(matches!(
            changed_region(&before, &after, TARGET),
            Region::Full
        ));

        let mut shorter = (*scenes[1]).clone();
        shorter.items.pop();
        assert!(matches!(
            changed_region(&scenes[0], &shorter, TARGET),
            Region::Full
        ));

        for target in [
            Target {
                view: Affine::scale(2.0),
                ..TARGET
            },
            Target {
                size: [400, 300],
                ..TARGET
            },
        ] {
            assert!(matches!(
                draw(&Request {
                    target,
                    scene: Arc::clone(&scenes[1]),
                    base: None
                }),
                Some(Update::Full(_))
            ));
        }
    }

    #[test]
    fn a_failed_render_still_finishes_the_request() {
        let renderer = Renderer::start(Context::default());
        let target = Target {
            size: [0, 8],
            ..TARGET
        };
        let wait = Duration::from_secs(10);
        assert!(renderer.request(Request {
            scene: Arc::default(),
            target,
            base: None
        }));
        let finished = renderer.pictures.recv_timeout(wait).unwrap();
        assert_eq!(finished.target, target);
        assert!(finished.update.is_none());
    }
}
