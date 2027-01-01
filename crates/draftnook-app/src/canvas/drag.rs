//! Prepare a frame once. Its pixels then follow the same snapped position as the handles.
use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use draftnook_doc::kurbo::{Affine, Vec2};
use draftnook_doc::{BlendMode, EffectKind, NodeId};
use draftnook_scene::Scene;
use eframe::egui::{Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions, Ui};

use super::{Target, WHOLE, position};
use crate::previews::image;

struct Key {
    scene: Arc<Scene>,
    frame: NodeId,
    target: Target,
}

impl Key {
    fn matches(&self, other: &Self) -> bool {
        self.frame == other.frame
            && self.target == other.target
            && Arc::ptr_eq(&self.scene, &other.scene)
    }

    // The last pointer event can move the frame again before anything paints it.
    // Use the committed root transform, independent of rounding inside the subtree.
    fn rebase(&mut self, crop: &mut Target, committed: &Arc<Scene>) {
        let root = |scene: &Scene| {
            scene
                .top_items()
                .find(|(_, item)| item.node == self.frame)
                .map(|(index, item)| (index, item.end, item.size, item.transform))
        };
        let (Some((index, end, size, from)), Some((next, next_end, next_size, to))) =
            (root(&self.scene), root(committed))
        else {
            return;
        };
        if (index, end, size) != (next, next_end, next_size) || !super::same_linear(from, to) {
            return;
        }
        let delta = to.translation() - from.translation();
        crop.view *= Affine::translate(-delta);
        self.scene = Arc::clone(committed);
    }
}

struct Layers<T> {
    behind: T,
    moving: T,
    front: Option<T>,
    crop: Target,
}

impl Layers<ColorImage> {
    fn upload(self, ctx: &Context) -> Layers<TextureHandle> {
        let load = |pixels| ctx.load_texture("frame drag", pixels, TextureOptions::LINEAR);
        Layers {
            behind: load(self.behind),
            moving: load(self.moving),
            front: self.front.map(load),
            crop: self.crop,
        }
    }
}

impl Layers<TextureHandle> {
    fn paint(&self, ui: &Ui, area: Rect, view: Affine, target: Target, delta: Vec2) {
        let painter = ui.painter().with_clip_rect(area);
        let draw = |texture: &TextureHandle, target: Target, view: Affine| {
            let pixels = position(&target, view);
            let scale = ui.pixels_per_point();
            let rect = Rect::from_min_max(pixels.min / scale, pixels.max / scale);
            painter.image(
                texture.id(),
                rect.translate(area.min.to_vec2()),
                WHOLE,
                Color32::WHITE,
            );
        };
        draw(&self.behind, target, view);
        draw(&self.moving, self.crop, view * Affine::translate(delta));
        if let Some(front) = &self.front {
            draw(front, target, view);
        }
    }
}

#[derive(Default)]
pub(super) struct Drag {
    pending: Option<Receiver<(Key, Option<Layers<ColorImage>>)>>,
    // Remember failed preparations too, so unsupported scenes don't start a worker per frame.
    ready: Option<(Key, Option<Layers<TextureHandle>>)>,
    // Wait for panning and zooming to settle before preparing an idle selection.
    stationary: Option<(Target, f64)>,
}

impl Drag {
    pub(super) fn released(&mut self, base: &Arc<Scene>, frame: NodeId, committed: &Arc<Scene>) {
        if let Some((key, Some(layers))) = &mut self.ready
            && key.frame == frame
            && Arc::ptr_eq(&key.scene, base)
        {
            key.rebase(&mut layers.crop, committed);
        }
    }

    /// Returns true if the ordinary canvas should be hidden this frame.
    pub(super) fn show(
        &mut self,
        ui: &Ui,
        area: Rect,
        target: Target,
        scene: &Arc<Scene>,
        candidate: Option<(&Arc<Scene>, NodeId, Vec2)>,
        current: bool,
    ) -> bool {
        let now = ui.input(|input| input.time);
        if self
            .stationary
            .is_none_or(|(previous, _)| previous != target)
        {
            self.stationary = Some((target, now));
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((key, layers)) => {
                    self.pending = None;
                    if candidate.is_some_and(|(scene, frame, _)| {
                        key.target == target && frame == key.frame && Arc::ptr_eq(scene, &key.scene)
                    }) {
                        self.ready = Some((key, layers.map(|images| images.upload(ui.ctx()))));
                    }
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        // A release rebases the cached picture onto the committed scene. Keep it
        // visible while the normal renderer finishes, even across a stale reply.
        // Cancellation rebuilds the original scene without changing its contents.
        if !current
            && let Some((key, Some(layers))) = &self.ready
            && key.target == target
            && (Arc::ptr_eq(&key.scene, scene)
                || (candidate.is_none_or(|(base, ..)| Arc::ptr_eq(base, scene))
                    && *key.scene == **scene))
        {
            layers.paint(ui, area, target.view, target, Vec2::ZERO);
            return true;
        }
        let Some((base, frame, delta)) = candidate else {
            self.ready = None;
            return false;
        };
        let key = Key {
            scene: Arc::clone(base),
            frame,
            target,
        };
        let moving = !Arc::ptr_eq(base, scene);
        if let Some((cached, layers)) = &self.ready
            && cached.matches(&key)
        {
            if moving && let Some(layers) = layers {
                layers.paint(ui, area, target.view, target, delta);
                return true;
            }
        } else if self.pending.is_none() && (current || moving) {
            if !moving
                && let Some((_, since)) = self.stationary
                && now - since < super::ZOOM_SETTLE_SECS
            {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(super::ZOOM_SETTLE_SECS));
                return false;
            }
            self.ready = None;
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            let limit = ui.input(|input| input.max_texture_side);
            self.pending = Some(rx);
            std::thread::spawn(move || {
                let layers = prepare(&key, limit);
                let _ = tx.send((key, layers));
                ctx.request_repaint();
            });
        }
        false
    }
}

// Top-level subtrees are contiguous. Rebase the child ranges without losing clips,
// masks inside a frame, image assets or pattern definitions.
fn part(scene: &Scene, range: Range<usize>) -> Scene {
    let start = range.start;
    let mut items = scene.items[range].to_vec();
    for item in &mut items {
        item.end -= start;
    }
    Scene {
        items,
        assets: scene.assets.clone(),
        patterns: scene.patterns.clone(),
        background: None,
    }
}

fn prepare(key: &Key, limit: usize) -> Option<Layers<ColorImage>> {
    let scene = &key.scene;
    let (index, frame) = scene.top_items().find(|(_, item)| item.node == key.frame)?;
    // These can sample pixels across the split.
    if scene.top_items().any(|(_, item)| item.mask.is_some())
        || scene.items[index..].iter().any(|item| {
            item.blend.is_some_and(|mode| mode != BlendMode::Normal)
                || item
                    .fills
                    .iter()
                    .chain(item.strokes.iter().map(|stroke| &stroke.fill))
                    .any(|fill| fill.visible && !fill.blend.is_normal())
                || item.visible_effects().any(|effect| {
                    matches!(
                        effect.kind,
                        EffectKind::BackgroundBlur(_) | EffectKind::Glass(_)
                    )
                })
        })
    {
        return None;
    }
    let Target {
        view,
        size: [width, height],
    } = key.target;
    let bounds = view
        .transform_rect_bbox(frame.extent)
        .inflate(2., 2.)
        .expand();
    if !bounds.is_finite() || bounds.area() <= 0. {
        return None;
    }
    // Bound the temporary texture even when the frame extends far beyond the window.
    let scale = (limit as f64 / bounds.width().max(bounds.height()))
        .min((8_000_000. / bounds.area()).sqrt())
        .min(1.);
    let crop = Target {
        view: Affine::scale(scale) * Affine::translate(-bounds.origin().to_vec2()) * view,
        size: [
            (bounds.width() * scale).ceil() as u32,
            (bounds.height() * scale).ceil() as u32,
        ],
    };
    let mut behind = part(scene, 0..index);
    behind.background = scene.background;
    let behind = image(&draftnook_render::render_page(
        &behind, view, width, height,
    )?);
    let moving = image(&draftnook_render::render(
        &part(scene, index..frame.end),
        crop.view,
        crop.size[0],
        crop.size[1],
    )?);
    let front = if frame.end < scene.items.len() {
        Some(image(&draftnook_render::render(
            &part(scene, frame.end..scene.items.len()),
            view,
            width,
            height,
        )?))
    } else {
        None
    };
    Some(Layers {
        behind,
        moving,
        front,
        crop,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect as Bounds;
    use draftnook_doc::{Color, Document, Node, Parent};
    use draftnook_editor::{Command, Editor, Modifiers};

    #[test]
    fn frame_motion_reuses_one_scene_until_release_or_cancel() {
        let mut doc = Document::new();
        let parent = Parent::Page(doc.add_page("Design"));
        let frame = doc
            .add_node(Node::frame(parent, "Frame", Bounds::new(0., 0., 80., 60.)))
            .unwrap();
        doc.add_node(Node::rectangle(
            Parent::Node(frame),
            "Child",
            Bounds::new(5., 5., 15., 20.),
            Color::hex(0x445566),
        ));
        let mut editor = Editor::new(doc);
        let original = Arc::clone(editor.scene());
        for cancel in [true, false] {
            let base = Arc::clone(editor.scene());
            editor.pick_up(frame, (0., 0.).into(), Modifiers::NONE);
            for x in [20., 60., 30.] {
                editor.pointer_move((x, 10.).into(), Modifiers::NONE);
                let (before, id, delta) = editor.frame_drag().unwrap();
                assert!(Arc::ptr_eq(before, &base));
                assert_eq!(frame, id);
                assert_eq!(delta, Vec2::new(x, 10.));
                for (a, b) in base.items.iter().zip(&editor.scene().items) {
                    assert_eq!(a.extent + delta, b.extent);
                }
            }
            if cancel {
                editor.cancel();
            } else {
                let preview = Arc::clone(editor.scene());
                editor.pointer_up();
                assert_eq!(editor.scene(), &preview);
                editor.run(Command::Undo);
            }
            assert_eq!(editor.scene(), &original);
        }
    }

    #[test]
    fn release_keeps_the_final_position_until_the_renderer_catches_up() {
        let mut doc = Document::new();
        let parent = Parent::Page(doc.add_page("Design"));
        let frame = doc
            .add_node(Node::frame(parent, "Frame", Bounds::new(0., 0., 80., 60.)))
            .unwrap();
        let mut editor = Editor::new(doc);
        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let target = Target {
            view: Affine::scale(1.25),
            size: [320, 240],
        };
        let key = Key {
            scene: Arc::clone(editor.scene()),
            frame,
            target,
        };
        let images = prepare(&key, 1024).unwrap();
        let start = position(&images.crop, target.view).min;
        canvas.drag.ready = Some((key, Some(images.upload(&ctx))));
        let paint = |canvas: &mut crate::canvas::Canvas, editor: &Editor, current| {
            let output = ctx.run_ui(Default::default(), |ui| {
                let preview = canvas.drag.show(
                    ui,
                    ui.max_rect(),
                    target,
                    editor.scene(),
                    editor.frame_drag(),
                    current,
                );
                assert_eq!(preview, !current);
            });
            output.drop_without_applying_deltas();
        };
        let mut total = Vec2::ZERO;
        // A second drag can begin before the first full render has arrived.
        for dx in [64., -32.] {
            editor.pick_up(frame, (0., 0.).into(), Modifiers::NONE);
            editor.pointer_move((dx, 8.).into(), Modifiers::NONE);
            paint(&mut canvas, &editor, false);
            // The final event and release run in the same UI pass.
            editor.pointer_move((dx, 16.).into(), Modifiers::NONE);
            canvas.pointer_up(&mut editor);
            total += Vec2::new(dx, 16.);
            for _ in 0..4 {
                paint(&mut canvas, &editor, false);
                let (key, layers) = canvas.drag.ready.as_ref().unwrap();
                assert!(Arc::ptr_eq(&key.scene, editor.scene()));
                let at = position(&layers.as_ref().unwrap().crop, target.view).min;
                assert_eq!(
                    at - start,
                    eframe::egui::vec2(total.x as f32, total.y as f32) * 1.25
                );
            }
        }
        paint(&mut canvas, &editor, true);
    }

    #[test]
    fn populated_frame_keeps_nested_text_images_and_gradients() {
        use draftnook_doc::{
            Asset, Gradient, GradientKind, GradientStop, ImageFormat, ImageMode, NodeKind, Paint,
            TextContent,
        };
        let mut doc = Document::new();
        let parent = Parent::Page(doc.add_page("Design"));
        let rect = Bounds::new(0., 0., 240., 140.);
        let frame = doc.add_node(Node::frame(parent, "Screen", rect)).unwrap();
        let nested = doc
            .add_node(Node::frame(Parent::Node(frame), "Header", rect))
            .unwrap();
        let parent = Parent::Node(nested);
        let mut banner = Node::rectangle(parent, "Banner", rect, Color::hex(0));
        let mut picture = draftnook_render::Pixmap::new(2, 2).unwrap();
        picture.data_mut().fill(255);
        let asset = doc.add_asset(Asset {
            format: ImageFormat::Png,
            width: 2,
            height: 2,
            bytes: picture.encode_png().unwrap().into(),
        });
        banner.fills[0].paint = Paint::Image {
            asset,
            mode: ImageMode::Fill,
        };
        doc.add_node(banner).unwrap();
        let mut overlay = Node::rectangle(parent, "Gradient", rect, Color::hex(0));
        overlay.fills[0].opacity = 0.75;
        overlay.fills[0].paint = Paint::Gradient(Gradient::new(
            GradientKind::Linear,
            vec![
                GradientStop {
                    offset: 0.,
                    color: Color::hex(0x001122),
                },
                GradientStop {
                    offset: 1.,
                    color: Color::hex(0x667788),
                },
            ],
        ));
        doc.add_node(overlay).unwrap();
        doc.add_node(Node::shape(
            parent,
            "Title",
            rect,
            Color::hex(0xffffff),
            NodeKind::Text(TextContent::new("My Bounties")),
        ))
        .unwrap();
        let mut editor = Editor::new(doc);
        let target = Target {
            view: Affine::IDENTITY,
            size: [320, 240],
        };
        let key = Key {
            scene: Arc::clone(editor.scene()),
            frame,
            target,
        };
        let layers = prepare(&key, 1024).unwrap();
        assert_eq!(layers.crop.size, [244, 144]);
        editor.pick_up(frame, (0., 0.).into(), Modifiers::NONE);
        for x in [18., 54., 24.] {
            editor.pointer_move((x, 30.).into(), Modifiers::NONE);
            let (base, frame, _) = editor.frame_drag().unwrap();
            assert!(key.matches(&Key {
                scene: Arc::clone(base),
                frame,
                target
            }));
        }
        let preview = draftnook_render::render_page(editor.scene(), target.view, 320, 240).unwrap();
        editor.pointer_up();
        let final_image =
            draftnook_render::render_page(editor.scene(), target.view, 320, 240).unwrap();
        assert_eq!(preview.data(), final_image.data());
        let mut blended = key.scene.as_ref().clone();
        blended.items[0].blend = Some(BlendMode::Multiply);
        assert!(
            prepare(
                &Key {
                    scene: Arc::new(blended),
                    ..key
                },
                1024
            )
            .is_none()
        );
    }

    #[test]
    fn cached_layers_match_full_render_with_overlap_and_zoom() {
        let mut doc = Document::new();
        let page = doc.add_page("Design");
        let parent = Parent::Page(page);
        let rect = |parent, x, color| {
            Node::rectangle(
                parent,
                "Box",
                Bounds::new(x, 0., x + 20., 20.),
                Color::hex(color),
            )
        };
        doc.add_node(rect(parent, 0., 0x0000ff));
        let frame = doc
            .add_node(Node::frame(parent, "Frame", Bounds::new(0., 0., 20., 20.)))
            .unwrap();
        doc.add_node(rect(Parent::Node(frame), 0., 0xff0000));
        doc.add_node(rect(parent, 24., 0x00ff00));
        let mut editor = Editor::new(doc);
        let scene = Arc::clone(editor.scene());
        editor.pick_up(frame, (0., 0.).into(), Modifiers::NONE);
        editor.pointer_move((12., 8.).into(), Modifiers::NONE);
        let (_, _, delta) = editor.frame_drag().unwrap();
        for zoom in [1., 2.] {
            let view = Affine::scale(zoom);
            let target = Target {
                view,
                size: [100, 80],
            };
            let key = Key {
                scene: Arc::clone(&scene),
                frame,
                target,
            };
            let layers = prepare(&key, 1024).unwrap();
            let expected =
                image(&draftnook_render::render_page(editor.scene(), view, 100, 80).unwrap());
            let mut pixels = layers.behind.pixels().to_vec();
            let offset = position(&layers.crop, view * Affine::translate(delta)).min;
            for (layer, x, y) in [
                (&layers.moving, offset.x as i32, offset.y as i32),
                (layers.front.as_ref().unwrap(), 0, 0),
            ] {
                let width = layer.resolution()[0];
                for (i, pixel) in layer.pixels().iter().enumerate() {
                    if pixel.a() != 0 {
                        let at = (y + (i / width) as i32) * 100 + x + (i % width) as i32;
                        pixels[at as usize] = *pixel;
                    }
                }
            }
            assert_eq!(pixels, expected.pixels());
        }
    }
}
