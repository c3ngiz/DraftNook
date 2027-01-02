//! Prepare a layer once. Its pixels then follow the same snapped position as the handles.
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use draftnook_doc::kurbo::{Affine, Point};
use draftnook_doc::{BlendMode, EffectKind, NodeId};
use draftnook_scene::{Scene, ShapeKind};
use eframe::egui::{Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions, Ui};

use super::{Target, WHOLE, position};
use crate::previews::image;

#[derive(Clone)]
struct Key {
    scene: Arc<Scene>,
    layer: NodeId,
    target: Target,
}

impl Key {
    fn matches(&self, other: &Self) -> bool {
        self.layer == other.layer
            && self.target == other.target
            && Arc::ptr_eq(&self.scene, &other.scene)
    }

    // Map the original layer into the current local axes, including a handle
    // crossing the opposite edge. Lines have a zero-height local box.
    fn motion(&self, scene: &Scene) -> Option<Affine> {
        let from = self.scene.item(self.layer)?;
        let to = scene.item(self.layer)?;
        if from.size == to.size && super::same_linear(from.transform, to.transform) {
            return Some(Affine::translate(
                to.transform.translation() - from.transform.translation(),
            ));
        }
        let ratio = |a: f64, b: f64| if a == b { 1. } else { b / a };
        let stretch = Affine::scale_non_uniform(
            ratio(from.size.width, to.size.width),
            ratio(from.size.height, to.size.height),
        );
        let motion = to.transform * stretch * from.transform.inverse();
        (motion.is_finite() && motion.determinant() != 0.).then_some(motion)
    }
}

struct Layers<T> {
    source: Target,
    behind: T,
    moving: T,
    front: Option<T>,
    crop: Target,
    clip: Rect,
    baked: Vec<draftnook_doc::kurbo::Rect>,
    /// True after a quick release during an in-flight split transition, so the
    /// moving texture stays visible above stale `front` pixels until settle.
    paint_on_top: bool,
}

impl Layers<ColorImage> {
    fn upload(self, ctx: &Context) -> Layers<TextureHandle> {
        let load = |pixels| ctx.load_texture("layer drag", pixels, TextureOptions::LINEAR);
        Layers {
            source: self.source,
            behind: load(self.behind),
            moving: load(self.moving),
            front: self.front.map(load),
            crop: self.crop,
            clip: self.clip,
            baked: self.baked,
            paint_on_top: self.paint_on_top,
        }
    }
}

impl Layers<TextureHandle> {
    // A last child can leave a frame without changing its item index.
    // Reuse both stationary textures and update only the scissor in that case.
    #[cfg(test)]
    fn clip_for(&self, key: &Key, scene: &Scene) -> Option<Rect> {
        self.clip_for_info(key, scene).map(|(clip, _)| clip)
    }

    fn clip_for_info(&self, key: &Key, scene: &Scene) -> Option<(Rect, bool)> {
        let index = scene.items.iter().position(|item| item.node == key.layer)?;
        let item = &scene.items[index];
        if key.scene.items.get(index)?.node != key.layer
            || self
                .baked
                .iter()
                .any(|bounds| bounds.intersect(item.extent).area() > 0.)
        {
            return None;
        }
        frame_clip_info(scene, index, self.source.view)
    }

    fn paint(&self, ui: &Ui, area: Rect, target: Target, motion: Affine, clip: Rect, on_top: bool) {
        let view = target.view;
        let painter = ui.painter().with_clip_rect(area);
        let scale = ui.pixels_per_point();
        let draw = |painter: &eframe::egui::Painter,
                    texture: &TextureHandle,
                    target: Target,
                    view: Affine| {
            let pixels = position(&target, view);
            let rect = Rect::from_min_max(pixels.min / scale, pixels.max / scale);
            painter.image(
                texture.id(),
                rect.translate(area.min.to_vec2()),
                WHOLE,
                Color32::WHITE,
            );
        };
        draw(&painter, &self.behind, self.source, view);
        if on_top && let Some(front) = &self.front {
            draw(&painter, front, self.source, view);
        }
        // The clip and stationary textures were captured in the old viewport.
        let change = view * self.source.view.inverse();
        let delta = change.translation();
        let map = |at: eframe::egui::Pos2| {
            let shift = eframe::egui::vec2(delta.x as f32, delta.y as f32);
            area.min + (at.to_vec2() * change.as_coeffs()[0] as f32 + shift) / scale
        };
        let clip = Rect::from_min_max(map(clip.min), map(clip.max));
        let to_pixels = view * motion * self.crop.view.inverse();
        let mut mesh = eframe::egui::Mesh::with_texture(self.moving.id());
        mesh.add_rect_with_uv(WHOLE, WHOLE, Color32::WHITE);
        let [w, h] = self.crop.size.map(f64::from);
        for vertex in &mut mesh.vertices {
            let at = to_pixels * Point::new(f64::from(vertex.uv.x) * w, f64::from(vertex.uv.y) * h);
            vertex.pos = area.min + eframe::egui::vec2(at.x as f32, at.y as f32) / scale;
        }
        painter.with_clip_rect(clip).add(mesh);
        if !on_top && let Some(front) = &self.front {
            draw(&painter, front, self.source, view);
        }
    }
}

struct Pending {
    key: Key,
    cancel: Arc<AtomicBool>,
    rx: Receiver<(Key, Option<Layers<ColorImage>>)>,
}

#[derive(Default)]
pub(super) struct Drag {
    pending: Option<Pending>,
    // Remember failed preparations too, so unsupported scenes don't start a worker per frame.
    ready: Option<(Key, Option<Layers<TextureHandle>>)>,
    // Wait for panning and zooming to settle before preparing an idle selection.
    stationary: Option<(Target, f64)>,
    // Replace a stretched or approximate preview once the renderer delivers the exact layout.
    stretched: bool,
    released: bool,
}

impl Drag {
    fn cancel_pending(&self) {
        if let Some(pending) = &self.pending {
            pending.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn released(&mut self, base: &Arc<Scene>, layer: NodeId, committed: &Arc<Scene>) {
        self.cancel_pending();
        let Some((key, Some(layers))) = &mut self.ready else {
            return;
        };
        if key.layer != layer {
            return;
        }
        let same_split = Arc::ptr_eq(&key.scene, base);
        // The final pointer event can arrive in the same pass as release.
        let Some(motion) = key.motion(committed) else {
            return;
        };
        let clip = if same_split {
            layers.clip_for_info(key, committed)
        } else {
            committed
                .items
                .iter()
                .position(|item| item.node == layer)
                .and_then(|index| frame_clip_info(committed, index, layers.source.view))
        };
        let Some((clip, approx)) = clip else {
            return;
        };
        layers.clip = clip;
        layers.paint_on_top |= !same_split;
        self.stretched |= approx || !same_split || !super::same_linear(motion, Affine::IDENTITY);
        layers.crop.view *= motion.inverse();
        key.scene = Arc::clone(committed);
        self.released = true;
    }

    /// Rebase prepared textures across a pure layer translation (such as arrow-key
    /// nudging) so the rendered pixels stay locked 1:1 with the selection handles.
    pub(super) fn nudged(
        &mut self,
        base: &Arc<Scene>,
        layer: NodeId,
        committed: &Arc<Scene>,
    ) -> bool {
        let Some((key, Some(layers))) = &mut self.ready else {
            return false;
        };
        if key.layer != layer || !Arc::ptr_eq(&key.scene, base) {
            return false;
        }
        let Some(delta) = pure_layer_translation(base, committed, layer) else {
            return false;
        };
        let Some((clip, approx)) = layers.clip_for_info(key, committed) else {
            return false;
        };
        layers.clip = clip;
        self.stretched |= approx;
        layers.crop.view *= Affine::translate(delta).inverse();
        key.scene = Arc::clone(committed);
        self.released = true;
        true
    }

    /// Returns true if the ordinary canvas should be hidden this frame.
    pub(super) fn show(
        &mut self,
        ui: &Ui,
        area: Rect,
        target: Target,
        scene: &Arc<Scene>,
        candidate: Option<(&Arc<Scene>, NodeId)>,
        current: bool,
    ) -> bool {
        if current {
            self.released = false;
        }
        if current && self.stretched {
            self.ready = None;
            self.stretched = false;
        }
        let now = ui.input(|input| input.time);
        if self
            .stationary
            .is_none_or(|(previous, _)| previous != target)
        {
            self.stationary = Some((target, now));
        }
        if let Some(pending) = &self.pending {
            match pending.rx.try_recv() {
                Ok((mut key, layers)) => {
                    self.pending = None;
                    if let Some((base, layer)) = candidate
                        && layer == key.layer
                    {
                        if Arc::ptr_eq(base, &key.scene) {
                            self.ready = Some((key, layers.map(|images| images.upload(ui.ctx()))));
                        } else if let Some(delta) = pure_layer_translation(&key.scene, base, layer)
                        {
                            let mut approx = false;
                            let uploaded = layers.and_then(|images| {
                                let mut uploaded = images.upload(ui.ctx());
                                let (clip, rounded) = uploaded.clip_for_info(&key, base)?;
                                approx = rounded;
                                uploaded.clip = clip;
                                uploaded.crop.view *= Affine::translate(delta).inverse();
                                Some(uploaded)
                            });
                            if uploaded.is_some() {
                                key.scene = Arc::clone(base);
                                self.stretched |= approx;
                                self.released = true;
                                self.ready = Some((key, uploaded));
                            }
                        }
                    }
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        // Rebase cached textures in-place across committed pure translations (e.g.,
        // inspector X/Y stepping or undo/redo of a nudge) so the layer never trails
        // behind the selection overlay.
        if !current
            && let Some((base, layer)) = candidate
            && Arc::ptr_eq(base, scene)
            && let Some((cached, Some(layers))) = &mut self.ready
            && cached.layer == layer
            && !Arc::ptr_eq(&cached.scene, scene)
            && let Some(delta) = pure_layer_translation(&cached.scene, scene, layer)
            && let Some((clip, approx)) = layers.clip_for_info(cached, scene)
        {
            layers.clip = clip;
            self.stretched |= approx;
            layers.crop.view *= Affine::translate(delta).inverse();
            cached.scene = Arc::clone(scene);
            self.released = true;
        }
        // A release rebases the cached picture onto the committed scene. Keep it
        // visible while the normal renderer finishes, even across a stale reply.
        // Cancellation rebuilds the original scene without changing its contents.
        if !current
            && let Some((key, Some(layers))) = &self.ready
            && (key.target == target || self.released)
            && (Arc::ptr_eq(&key.scene, scene)
                || (candidate.is_none_or(|(base, ..)| Arc::ptr_eq(base, scene))
                    && *key.scene == **scene))
        {
            layers.paint(
                ui,
                area,
                target,
                Affine::IDENTITY,
                layers.clip,
                layers.paint_on_top,
            );
            return true;
        }
        let Some((base, layer)) = candidate else {
            self.cancel_pending();
            self.ready = None;
            self.released = false;
            return false;
        };
        let key = Key {
            scene: Arc::clone(base),
            layer,
            target,
        };
        let moving = !Arc::ptr_eq(base, scene);
        let mut painted = false;
        let mut covered = false;
        if let Some((cached, layers)) = &self.ready
            && cached.layer == layer
        {
            let same_scene = Arc::ptr_eq(base, &cached.scene);
            if moving
                && !current
                && let Some(layers) = layers
                && let Some(motion) = cached.motion(scene)
            {
                let clip = if same_scene {
                    layers.clip_for_info(cached, scene)
                } else {
                    scene
                        .items
                        .iter()
                        .position(|item| item.node == layer)
                        .and_then(|index| frame_clip_info(scene, index, layers.source.view))
                };
                if let Some((clip, _)) = clip {
                    layers.paint(
                        ui,
                        area,
                        target,
                        motion,
                        clip,
                        !same_scene || layers.paint_on_top,
                    );
                    painted = true;
                    let [w, h] = target.size;
                    let viewport = Rect::from_min_size(
                        eframe::egui::Pos2::ZERO,
                        eframe::egui::vec2(w as f32, h as f32),
                    );
                    covered =
                        same_scene && position(&layers.source, target.view).contains_rect(viewport);
                }
            }
            if cached.matches(&key) || (same_scene && layers.is_none()) {
                self.cancel_pending();
                return painted;
            }
        }
        if let Some(pending) = &self.pending
            && (pending.key.layer != layer || !Arc::ptr_eq(&pending.key.scene, base))
        {
            pending.cancel.store(true, Ordering::Relaxed);
        }
        if self.pending.is_none() && (current || moving) {
            if (!moving || covered)
                && let Some((_, since)) = self.stationary
                && now - since < super::SETTLE_SECS
            {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(super::SETTLE_SECS));
                return painted;
            }
            if !painted {
                self.ready = None;
                self.released = false;
            }
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            let limit = ui.input(|input| input.max_texture_side);
            let cancel = Arc::new(AtomicBool::new(false));
            let worker_cancel = Arc::clone(&cancel);
            let pending_key = key.clone();
            self.pending = Some(Pending {
                key: pending_key,
                cancel,
                rx,
            });
            std::thread::spawn(move || {
                // Keep spare pixels around the drag for wheel scrolling.
                let [w, h] = target.size;
                let padded = super::target_with_bias(
                    eframe::egui::vec2(w as f32, h as f32),
                    target.view,
                    eframe::egui::Vec2::ZERO,
                    limit,
                );
                let layers = prepare_with_cancel(
                    &Key {
                        scene: Arc::clone(&key.scene),
                        target: padded,
                        layer,
                    },
                    limit,
                    &worker_cancel,
                );
                if !worker_cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((key, layers));
                }
                ctx.request_repaint();
            });
        }
        painted
    }
}

/// Returns the page-space translation when `after` differs from `before` only by
/// translating `layer` (and its descendants) without changing order, styling, or
/// any stationary layer.
fn pure_layer_translation(
    before: &Scene,
    after: &Scene,
    layer: NodeId,
) -> Option<draftnook_doc::kurbo::Vec2> {
    if before.background != after.background
        || before.assets != after.assets
        || before.patterns != after.patterns
        || before.items.len() != after.items.len()
    {
        return None;
    }
    let index = before.items.iter().position(|item| item.node == layer)?;
    let old_root = &before.items[index];
    let new_root = after.items.get(index)?;
    if new_root.node != layer || new_root.end != old_root.end {
        return None;
    }
    let end = old_root.end;
    let delta = new_root.transform.translation() - old_root.transform.translation();
    if !delta.is_finite() {
        return None;
    }
    for i in 0..before.items.len() {
        let old = &before.items[i];
        let new = &after.items[i];
        if (index..end).contains(&i) {
            let shifted = old.transform.translation() + delta;
            if !super::same_linear(old.transform, new.transform)
                || (shifted - new.transform.translation()).hypot() > 1e-6
            {
                return None;
            }
            let mut expected = old.clone();
            expected.transform = new.transform;
            expected.extent = new.extent;
            if &expected != new {
                return None;
            }
        } else if old != new {
            // Moving a child may expand or shrink an ancestor's culling extent.
            if i < index && index < old.end {
                let mut bounded = old.clone();
                bounded.extent = new.extent;
                if &bounded == new {
                    continue;
                }
            }
            return None;
        }
    }
    Some(delta)
}

// Truncate open ancestor ranges when taking the layers behind the selection.
fn part(scene: &Scene, range: Range<usize>) -> Scene {
    let Range { start, end } = range;
    let mut items = scene.items[range].to_vec();
    for item in &mut items {
        item.end = item.end.min(end) - start;
    }
    Scene {
        items,
        assets: scene.assets.clone(),
        patterns: scene.patterns.clone(),
        background: None,
    }
}

fn is_axis_aligned(transform: Affine) -> bool {
    let [a, b, c, d, ..] = transform.as_coeffs();
    (b.abs() <= 1e-6 && c.abs() <= 1e-6) || (a.abs() <= 1e-6 && d.abs() <= 1e-6)
}

fn frame_clip_info(scene: &Scene, index: usize, view: Affine) -> Option<(Rect, bool)> {
    // The editor has already ruled out masks across the split. The moving
    // texture can be scissored to rectangular frames in canvas coordinates.
    // Axis-aligned rounded frames also use rectangular scissor during live
    // drag, then refine exact rounded corners on release.
    let mut clip = Rect::EVERYTHING;
    let mut approx = false;
    for parent in scene.items[..index].iter().filter(|item| item.end > index) {
        let exact = !parent.clip || parent.surrounds(parent.bounds());
        let rounded_rect = parent.clip
            && matches!(parent.kind, ShapeKind::Rectangle(_))
            && is_axis_aligned(parent.transform);
        if (!exact && !rounded_rect)
            || parent.opacity != 1.
            || parent.blend.is_some_and(|blend| blend != BlendMode::Normal)
            || parent.visible_effects().any(|effect| {
                !matches!(
                    effect.kind,
                    EffectKind::DropShadow(_) | EffectKind::BackgroundBlur(_)
                )
            })
        {
            return None;
        }
        if !parent.clip {
            continue;
        }
        approx |= !exact;
        let bounds = view.transform_rect_bbox(parent.bounds());
        clip = clip.intersect(Rect::from_min_max(
            eframe::egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
            eframe::egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
        ));
    }
    Some((clip, approx))
}

#[cfg(test)]
fn prepare(key: &Key, limit: usize) -> Option<Layers<ColorImage>> {
    prepare_with_cancel(key, limit, &AtomicBool::new(false))
}

fn prepare_with_cancel(key: &Key, limit: usize, cancel: &AtomicBool) -> Option<Layers<ColorImage>> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let scene = &key.scene;
    let (index, layer) = scene
        .items
        .iter()
        .enumerate()
        .find(|(_, item)| item.node == key.layer)?;
    let (clip, _) = frame_clip_info(scene, index, key.target.view)?;
    let ancestors: Vec<_> = scene.items[..index]
        .iter()
        .filter(|item| item.end > index && item.clip)
        .collect();
    // These can sample pixels across the split.
    let samples_backdrop = |item: &draftnook_scene::SceneItem| {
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
    };
    if layer.mask.is_some() || scene.items[index..layer.end].iter().any(samples_backdrop) {
        return None;
    }
    // A later blur or blend needs the stationary page as its backdrop. Bake
    // those layers together. Use the exact renderer when they overlap the
    // moving artwork so the preview never paints through a higher sibling.
    let composite = scene.items[layer.end..].iter().any(samples_backdrop);
    let Target {
        view,
        size: [width, height],
    } = key.target;
    let bounds = view
        .transform_rect_bbox(layer.extent)
        .inflate(2., 2.)
        .expand();
    if !bounds.is_finite() || bounds.area() <= 0. {
        return None;
    }
    // Bound the temporary texture even when the layer extends far beyond the window.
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
    let mut behind = if composite {
        let mut stationary = (**scene).clone();
        stationary.lift_to_front(index);
        stationary
            .items
            .truncate(scene.items.len() - (layer.end - index));
        stationary
    } else {
        part(scene, 0..index)
    };
    behind.background = scene.background;
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let behind = image(&draftnook_render::render_page(
        &behind, view, width, height,
    )?);
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let moving = image(&draftnook_render::render(
        &part(scene, index..layer.end),
        crop.view,
        crop.size[0],
        crop.size[1],
    )?);
    let front = if !composite && layer.end < scene.items.len() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        // Preserve the clip around later siblings without painting each
        // ancestor's background a second time.
        let mut front = part(scene, layer.end..scene.items.len());
        let count = ancestors.len();
        for item in &mut front.items {
            item.end += count;
        }
        front.items.splice(
            ..0,
            ancestors.into_iter().map(|parent| {
                let mut item = parent.clone();
                item.fills.clear();
                item.strokes.clear();
                item.effects.clear();
                item.end = parent.end - layer.end + count;
                item
            }),
        );
        Some(image(&draftnook_render::render(
            &front, view, width, height,
        )?))
    } else {
        None
    };
    let paints = |item: &draftnook_scene::SceneItem| {
        item.text.is_some()
            || item.fills.iter().any(|fill| fill.visible)
            || item.strokes.iter().any(|stroke| stroke.fill.visible)
            || item.visible_effects().next().is_some()
            || item.blend.is_some_and(|mode| mode != BlendMode::Normal)
    };
    Some(Layers {
        source: key.target,
        behind,
        moving,
        front,
        crop,
        clip,
        baked: if composite {
            scene.items[layer.end..]
                .iter()
                .filter(|item| paints(item))
                .map(|item| item.extent)
                .collect()
        } else {
            Vec::new()
        },
        paint_on_top: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Rect as Bounds, Vec2};
    use draftnook_doc::{Color, Document, Node, Parent};
    use draftnook_editor::{Command, Editor, Modifiers};

    #[test]
    fn fast_pointer_samples_repaint_without_queuing_full_page_renders() {
        use eframe::egui::{Event, Pos2, RawInput, pos2};

        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let rect = Bounds::new(30., 30., 130., 110.);
        let layer = doc.add_node(Node::frame(page, "Frame", rect)).unwrap();
        let mut editor = Editor::new(doc);
        editor.select(layer);
        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let target = Target {
            view: Affine::IDENTITY,
            size: [400, 300],
        };
        let mut time = 0.;
        for resize in [false, true] {
            let key = Key {
                scene: Arc::clone(editor.scene()),
                layer,
                target,
            };
            let images = prepare(&key, 1024).unwrap();
            canvas.drag.ready = Some((key, Some(images.upload(&ctx))));
            if resize {
                editor.pointer_down((130., 110.).into(), Modifiers::NONE);
            } else {
                editor.pick_up(layer, (130., 110.).into(), Modifiers::NONE);
            }
            for hz in [60., 120., 144., 240.] {
                if !resize {
                    editor.view = editor.view.pan_by(Vec2::new(0., -10.));
                }
                time += 1. / hz;
                let x = 130. + hz / 2.;
                editor.pointer_move((x, 150.).into(), Modifiers::NONE);
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(400., 300.))),
                    time: Some(time),
                    events: vec![Event::PointerMoved(pos2(x as f32, 150.))],
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    canvas.show(ui, editor.scene(), &editor);
                    assert!(ctx.has_requested_repaint());
                    assert!(canvas.requested.is_none());
                });
                out.drop_without_applying_deltas();
            }
            editor.cancel();
            editor.view = Default::default();
        }
    }

    #[test]
    fn resize_follows_each_handle_sample_and_the_final_release() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let rect = Bounds::new(20., 20., 100., 80.);
        let layer = doc
            .add_node(Node::rectangle(page, "Box", rect, Color::hex(0x123456)))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.select(layer);
        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let base = Arc::clone(editor.scene());
        let target = Target {
            view: Affine::scale(1.25),
            size: [400, 300],
        };
        let key = Key {
            scene: Arc::clone(&base),
            layer,
            target,
        };
        let images = prepare(&key, 1024).unwrap();
        let crop = images.crop;
        canvas.drag.ready = Some((key, Some(images.upload(&ctx))));
        editor.pointer_down((100., 80.).into(), Modifiers::NONE);
        for (x, y) in [(240., 100.), (90., 170.), (160., 110.)] {
            editor.pointer_move((x, y).into(), Modifiers::NONE);
            let (before, id) = editor.layer_preview().unwrap();
            assert!(Arc::ptr_eq(before, &base));
            assert_eq!(id, layer);
            let (key, _) = canvas.drag.ready.as_ref().unwrap();
            let motion = key.motion(editor.scene()).unwrap();
            assert_eq!(
                motion.transform_rect_bbox(rect),
                Bounds::new(20., 20., x, y)
            );
        }
        let preview = Arc::clone(editor.scene());
        canvas.pointer_up(&mut editor);
        assert_eq!(editor.scene(), &preview);
        let (key, layers) = canvas.drag.ready.as_ref().unwrap();
        assert!(Arc::ptr_eq(&key.scene, editor.scene()));
        let mapping = layers.as_ref().unwrap().crop.view.inverse() * crop.view;
        let corner = mapping * Point::new(100., 80.);
        assert!(corner.distance(Point::new(160., 110.)) < 1e-6);
        editor.run(Command::Undo);
        assert_eq!(editor.scene(), &base);
    }

    #[test]
    fn drawing_a_rectangle_over_the_page_uses_the_current_size() {
        let mut doc = Document::new();
        doc.add_page("Design");
        let mut editor = Editor::new(doc);
        let base = Arc::clone(editor.scene());
        editor.run(Command::RectangleTool);
        editor.pointer_down((20., 30.).into(), Modifiers::NONE);
        for (x, y) in [(90., 80.), (200., 70.), (160., 110.)] {
            editor.pointer_move((x, y).into(), Modifiers::NONE);
            let shape = super::super::added_shape(
                &base,
                editor.scene(),
                Affine::scale(1.5),
                eframe::egui::Pos2::ZERO,
                1.5,
            );
            let Some(eframe::egui::Shape::Rect(rect)) = shape else {
                panic!("missing live rectangle")
            };
            assert_eq!(rect.rect.max, eframe::egui::pos2(x as f32, y as f32));
        }
        editor.cancel();
        assert_eq!(editor.scene(), &base);
    }

    #[test]
    fn rectangle_over_blurred_frame_reuses_its_texture_at_fractional_zoom() {
        use draftnook_doc::{Blur, Effect};
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let rect = Bounds::new(0., 0., 470., 235.);
        let mut backdrop = Node::frame(page, "Backdrop", rect);
        backdrop
            .effects
            .push(Effect::new(EffectKind::BackgroundBlur(Blur::new(10.))));
        doc.add_node(backdrop).unwrap();
        let layer = doc
            .add_node(Node::rectangle(page, "Box", rect, Color::hex(0x123456)))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.view = editor.view.zoom_at((0., 0.).into(), 1.67);
        let target = Target {
            view: editor.view.to_affine(),
            size: [800, 400],
        };
        editor.pick_up(layer, (50., 50.).into(), Modifiers::NONE);
        let (base, id, _) = editor.layer_drag().unwrap();
        let key = Key {
            scene: Arc::clone(base),
            layer: id,
            target,
        };
        let images = prepare(&key, 1024).unwrap();
        assert!(images.front.is_none());
        for x in [220., 500., 150.] {
            editor.pointer_move((x, 130.).into(), Modifiers::NONE);
            let (before, id, delta) = editor.layer_drag().unwrap();
            assert!(Arc::ptr_eq(before, &key.scene));
            assert_eq!(id, layer);
            assert_eq!(editor.scene().item(layer).unwrap().bounds(), rect + delta);
            let at = position(&images.crop, target.view * Affine::translate(delta)).min;
            let corner = target.view * delta.to_point();
            assert!((at.x + 2. - corner.x as f32).abs() < 0.001);
            assert!((at.y + 2. - corner.y as f32).abs() < 0.001);
        }
        let preview = Arc::clone(editor.scene());
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
        editor.run(Command::Undo);
        assert_eq!(editor.scene(), &key.scene);
    }

    #[test]
    fn crossing_nested_frames_reuses_the_drag_until_drop_and_undo() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let outer = doc
            .add_node(Node::frame(
                page,
                "Screen",
                Bounds::new(100., 0., 300., 200.),
            ))
            .unwrap();
        doc.add_node(Node::frame(
            Parent::Node(outer),
            "Row",
            Bounds::new(20., 50., 180., 80.),
        ))
        .unwrap();
        let layer = doc
            .add_node(Node::rectangle(
                page,
                "Box",
                Bounds::new(0., 0., 60., 60.),
                Color::hex(0x123456),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let target = Target {
            view: Affine::IDENTITY,
            size: [400, 300],
        };
        let original = Arc::clone(editor.scene());
        for (start, end, parent) in [
            ((30., 30.), (180., 65.), Parent::Node(outer)),
            ((180., 65.), (30., 30.), page),
        ] {
            let base = Arc::clone(editor.scene());
            let key = Key {
                scene: Arc::clone(&base),
                layer,
                target,
            };
            let images = prepare(&key, 1024).unwrap();
            canvas.drag.ready = Some((key, Some(images.upload(&ctx))));
            editor.pick_up(layer, start.into(), Modifiers::NONE);
            for point in [(180., 65.), (180., 130.), (40., 40.), (255., 65.), end] {
                editor.pointer_move(point.into(), Modifiers::NONE);
                let (before, id, delta) = editor.layer_drag().unwrap();
                assert!(Arc::ptr_eq(before, &base));
                assert_eq!(id, layer);
                let (key, images) = canvas.drag.ready.as_ref().unwrap();
                assert_eq!(key.motion(editor.scene()), Some(Affine::translate(delta)));
                let clip = images
                    .as_ref()
                    .unwrap()
                    .clip_for(key, editor.scene())
                    .unwrap();
                if point.0 < 100. {
                    assert_eq!(clip, Rect::EVERYTHING);
                } else {
                    assert_eq!(
                        clip,
                        Rect::from_min_max(
                            eframe::egui::pos2(100., 0.),
                            eframe::egui::pos2(300., 200.)
                        )
                    );
                }
                if point != start {
                    let output = ctx.run_ui(Default::default(), |ui| {
                        assert!(canvas.drag.show(
                            ui,
                            ui.max_rect(),
                            target,
                            editor.scene(),
                            editor.layer_preview(),
                            false
                        ));
                    });
                    output.drop_without_applying_deltas();
                    assert!(canvas.drag.pending.is_none());
                }
                if point == (40., 40.) {
                    assert!(
                        editor
                            .scene()
                            .top_items()
                            .any(|(_, item)| item.node == layer)
                    );
                }
            }
            canvas.pointer_up(&mut editor);
            assert_eq!(editor.document().node(layer).unwrap().parent, parent);
            assert_eq!(
                canvas.drag.ready.as_ref().unwrap().1.as_ref().unwrap().clip == Rect::EVERYTHING,
                parent == page
            );
            assert!(canvas.drag.released);
            canvas.drag = Drag::default();
        }
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(editor.scene(), &original);
    }

    #[test]
    fn lifting_a_populated_frame_preserves_sibling_ranges() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let outer = doc
            .add_node(Node::frame(page, "Parent", Bounds::new(0., 0., 100., 100.)))
            .unwrap();
        let layer = doc
            .add_node(Node::frame(
                Parent::Node(outer),
                "Card",
                Bounds::new(0., 0., 50., 50.),
            ))
            .unwrap();
        let child = doc
            .add_node(Node::rectangle(
                Parent::Node(layer),
                "Content",
                Bounds::new(2., 2., 10., 10.),
                Color::hex(0),
            ))
            .unwrap();
        let sibling = doc
            .add_node(Node::frame(
                Parent::Node(outer),
                "Sibling",
                Bounds::new(60., 0., 80., 50.),
            ))
            .unwrap();
        let other = doc
            .add_node(Node::frame(
                page,
                "Other",
                Bounds::new(250., 0., 300., 200.),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.pick_up(layer, (20., 20.).into(), Modifiers::NONE);
        editor.pointer_move((180., 50.).into(), Modifiers::NONE);
        let preview = Arc::clone(editor.scene());
        assert!(editor.layer_drag().is_some());
        let order: Vec<_> = preview
            .items
            .iter()
            .map(|item| (item.node, item.end))
            .collect();
        assert_eq!(
            order,
            [(outer, 2), (sibling, 2), (other, 3), (layer, 5), (child, 5)]
        );
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
    }

    #[test]
    fn unclipped_frame_and_later_blur_keep_a_live_preview() {
        use draftnook_doc::{Blur, Effect, NodeKind};
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let mut frame = Node::frame(page, "Frame", Bounds::new(0., 0., 100., 100.));
        frame.kind = NodeKind::Frame { clip: false };
        frame
            .effects
            .push(Effect::new(EffectKind::BackgroundBlur(Blur::new(3.))));
        let frame = doc.add_node(frame).unwrap();
        let layer = doc
            .add_node(Node::rectangle(
                Parent::Node(frame),
                "Box",
                Bounds::new(0., 0., 60., 60.),
                Color::hex(0x123456),
            ))
            .unwrap();
        let mut later = Node::frame(page, "Overlay", Bounds::new(135., 0., 200., 100.));
        later
            .effects
            .push(Effect::new(EffectKind::BackgroundBlur(Blur::new(4.))));
        doc.add_node(later).unwrap();
        let mut editor = Editor::new(doc);
        editor.pick_up(layer, (30., 30.).into(), Modifiers::NONE);
        editor.pointer_move((90., 50.).into(), Modifiers::NONE);
        let (base, id, _) = editor.layer_drag().unwrap();
        let key = Key {
            scene: Arc::clone(base),
            layer: id,
            target: Target {
                view: Affine::IDENTITY,
                size: [240, 150],
            },
        };
        let images = prepare(&key, 1024).unwrap();
        assert_eq!(images.clip, Rect::EVERYTHING);
        assert!(images.front.is_none());
        let preview = Arc::clone(editor.scene());
        assert!(preview.item(frame).unwrap().extent.x1 > 100.);
        let textures = images.upload(&Context::default());
        assert!(textures.clip_for(&key, &preview).is_some());
        // Space keeps the box in its original frame underneath the blurred overlay.
        editor.pointer_move(
            (165., 50.).into(),
            Modifiers {
                space: true,
                ..Modifiers::NONE
            },
        );
        assert!(textures.clip_for(&key, editor.scene()).is_none());
        editor.pointer_move((90., 50.).into(), Modifiers::NONE);
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
    }

    #[test]
    fn nested_drag_clips_moving_layer_and_later_siblings() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let bounds = Bounds::new(10., 10., 90., 70.);
        let frame = doc.add_node(Node::frame(page, "Frame", bounds)).unwrap();
        let parent = Parent::Node(frame);
        let rect = Bounds::new(5., 5., 25., 25.);
        let layer = doc
            .add_node(Node::rectangle(parent, "Box", rect, Color::hex(0xff0000)))
            .unwrap();
        let front = Bounds::new(60., 10., 100., 40.);
        doc.add_node(Node::rectangle(
            parent,
            "Above",
            front,
            Color::hex(0x00ff00),
        ))
        .unwrap();
        let mut editor = Editor::new(doc);
        editor.pick_up(layer, (20., 20.).into(), Modifiers::NONE);
        editor.pointer_move((80., 30.).into(), Modifiers::NONE);
        let (base, id, _) = editor.layer_drag().unwrap();
        let key = Key {
            scene: Arc::clone(base),
            layer: id,
            target: Target {
                view: Affine::IDENTITY,
                size: [120, 80],
            },
        };
        let images = prepare(&key, 1024).unwrap();
        assert_eq!(
            images.clip,
            Rect::from_min_max(eframe::egui::pos2(10., 10.), eframe::egui::pos2(90., 70.))
        );
        let pixels = images.front.unwrap();
        assert_eq!(pixels.pixels()[30 * 120 + 80], Color32::GREEN);
        assert_eq!(pixels.pixels()[30 * 120 + 95], Color32::TRANSPARENT);
        assert_eq!(pixels.pixels()[30 * 120 + 30], Color32::TRANSPARENT);
        let preview = Arc::clone(editor.scene());
        editor.pointer_up();
        assert_eq!(editor.scene(), &preview);
    }

    #[test]
    fn shared_mask_requires_normal_rendering() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Masked"));
        let rect = Bounds::new(5., 5., 25., 25.);
        let mut mask = Node::rectangle(page, "Mask", rect, Color::hex(0));
        mask.mask = Some(draftnook_doc::MaskMode::Alpha);
        doc.add_node(mask).unwrap();
        let layer = doc
            .add_node(Node::rectangle(page, "Box", rect, Color::hex(0)))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.pick_up(layer, (10., 10.).into(), Modifiers::NONE);
        editor.pointer_move((18., 15.).into(), Modifiers::NONE);
        assert!(editor.layer_drag().is_none());
    }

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
                let (before, id, delta) = editor.layer_drag().unwrap();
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
            layer: frame,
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
                    editor.layer_preview(),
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
            layer: frame,
            target,
        };
        let layers = prepare(&key, 1024).unwrap();
        assert_eq!(layers.crop.size, [244, 144]);
        editor.pick_up(frame, (0., 0.).into(), Modifiers::NONE);
        for x in [18., 54., 24.] {
            editor.pointer_move((x, 30.).into(), Modifiers::NONE);
            let (base, frame, _) = editor.layer_drag().unwrap();
            assert!(key.matches(&Key {
                scene: Arc::clone(base),
                layer: frame,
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
        let (_, _, delta) = editor.layer_drag().unwrap();
        for zoom in [1., 2.] {
            let view = Affine::scale(zoom);
            let target = Target {
                view,
                size: [100, 80],
            };
            let key = Key {
                scene: Arc::clone(&scene),
                layer: frame,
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

    #[test]
    fn arrow_key_nudges_reuse_prepared_textures_without_queuing_full_page_renders() {
        use draftnook_doc::{Effect, Shadow};
        use eframe::egui::{Pos2, RawInput, pos2};

        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        // Include an unrelated shadowed button like a real page so renderer.rs
        // cannot fall back to a partial rectangle patch.
        let mut button = Node::rectangle(
            page,
            "Button",
            Bounds::new(260., 180., 360., 212.),
            Color::hex(0x00D5D6),
        );
        button
            .effects
            .push(Effect::new(EffectKind::DropShadow(Shadow {
                offset: Vec2::new(0., 2.),
                blur: 8.,
                spread: 0.,
                color: Color::hex(0x000000),
            })));
        doc.add_node(button).unwrap();
        let rect = Bounds::new(40., 40., 160., 100.);
        let layer = doc
            .add_node(Node::rectangle(page, "Box", rect, Color::hex(0xBDB8AE)))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.select(layer);

        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let target = Target {
            view: Affine::IDENTITY,
            size: [400, 300],
        };
        let key = Key {
            scene: Arc::clone(editor.scene()),
            layer,
            target,
        };
        let images = prepare(&key, 1024).unwrap();
        let initial_crop = images.crop;
        canvas.drag.ready = Some((key, Some(images.upload(&ctx))));

        let mut time = 1.0;
        let steps = [
            Vec2::new(10., 0.),
            Vec2::new(10., 0.),
            Vec2::new(0., 10.),
            Vec2::new(-1., 0.),
            Vec2::new(-1., 0.),
        ];
        let mut total = Vec2::ZERO;
        for step in steps {
            total += step;
            canvas.nudge(&mut editor, step);
            time += 1.0 / 120.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(400., 300.))),
                time: Some(time),
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                canvas.show(ui, editor.scene(), &editor);
                // Rapid nudges stay strictly on the GPU preview without spawning
                // full-page background CPU renders.
                assert!(canvas.requested.is_none());
            });
            out.drop_without_applying_deltas();
            let (cached, layers) = canvas.drag.ready.as_ref().unwrap();
            assert!(Arc::ptr_eq(&cached.scene, editor.scene()));
            let mapping = layers.as_ref().unwrap().crop.view.inverse() * initial_crop.view;
            let corner = mapping * Point::new(40., 40.);
            assert!(
                corner.distance(Point::new(40. + total.x, 40. + total.y)) < 1e-6,
                "expected corner at {:?}, got {:?}",
                Point::new(40. + total.x, 40. + total.y),
                corner
            );
        }

        // Once nudging settles, one background render is queued while the preview stays up.
        time += super::super::SETTLE_SECS + 0.02;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(400., 300.))),
            time: Some(time),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            canvas.show(ui, editor.scene(), &editor);
            assert!(canvas.requested.is_some());
        });
        out.drop_without_applying_deltas();

        // Undo snaps back instantaneously via pure_layer_translation rebase.
        editor.run(Command::Undo);
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(400., 300.))),
                time: Some(time + 0.01),
                ..Default::default()
            },
            |ui| {
                assert!(canvas.drag.show(
                    ui,
                    ui.max_rect(),
                    target,
                    editor.scene(),
                    editor.layer_preview(),
                    false
                ));
            },
        );
        out.drop_without_applying_deltas();
        assert!(Arc::ptr_eq(
            &canvas.drag.ready.as_ref().unwrap().0.scene,
            editor.scene()
        ));
    }

    #[test]
    fn non_translation_edits_are_not_treated_as_pure_translations() {
        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let layer = doc
            .add_node(Node::rectangle(
                page,
                "Box",
                Bounds::new(10., 10., 90., 70.),
                Color::hex(0x112233),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.select(layer);
        let before = Arc::clone(editor.scene());
        editor.nudge(Vec2::new(10., -5.));
        let nudged = Arc::clone(editor.scene());
        assert_eq!(
            pure_layer_translation(&before, &nudged, layer),
            Some(Vec2::new(10., -5.))
        );

        // Changing fill color must not be mistaken for a pure translation.
        let mut recolored = (*nudged).clone();
        recolored.items[0].fills.clear();
        assert_eq!(pure_layer_translation(&before, &recolored, layer), None);
    }

    #[test]
    fn rounded_clipped_frame_keeps_gpu_preview_alive_and_refines_on_release() {
        use eframe::egui::{Event, Pos2, RawInput, pos2};

        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let mut section = Node::frame(page, "Section", Bounds::new(100., 20., 320., 220.));
        section.corner_radii = [12.; 4];
        let section = doc.add_node(section).unwrap();
        let layer = doc
            .add_node(Node::rectangle(
                page,
                "Box",
                Bounds::new(10., 40., 60., 90.),
                Color::hex(0xbdb8ae),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.select(layer);
        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let target = Target {
            view: Affine::IDENTITY,
            size: [400, 300],
        };
        let key = Key {
            scene: Arc::clone(editor.scene()),
            layer,
            target,
        };
        let images = prepare(&key, 1024).unwrap();
        canvas.drag.ready = Some((key, Some(images.upload(&ctx))));
        editor.pick_up(layer, (30., 60.).into(), Modifiers::NONE);
        for (i, x) in [150., 180., 210.].into_iter().enumerate() {
            editor.pointer_move((x, 100.).into(), Modifiers::NONE);
            assert_eq!(editor.drop_target().map(|item| item.node), Some(section));
            let input = RawInput {
                screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(400., 300.))),
                time: Some(0.1 + i as f64 * (1. / 240.)),
                events: vec![Event::PointerMoved(pos2(x as f32, 100.))],
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                canvas.show(ui, editor.scene(), &editor);
                // Live drag into a rounded clipped frame stays on the GPU preview
                // and does not queue competing full-page CPU renders.
                assert!(canvas.requested.is_none());
            });
            out.drop_without_applying_deltas();
        }
        canvas.pointer_up(&mut editor);
        assert_eq!(
            editor.document().node(layer).unwrap().parent,
            Parent::Node(section)
        );
        assert!(canvas.drag.released);
        // Rounded clip corners trigger a settle refresh once the normal renderer finishes.
        assert!(canvas.drag.stretched);
    }

    #[test]
    fn crossing_a_split_boundary_keeps_painting_while_preparing_new_split() {
        use eframe::egui::{Event, Pos2, RawInput, pos2};

        let mut doc = Document::new();
        let page = Parent::Page(doc.add_page("Design"));
        let frame = doc
            .add_node(Node::frame(
                page,
                "Section",
                Bounds::new(120., 20., 320., 220.),
            ))
            .unwrap();
        doc.add_node(Node::rectangle(
            Parent::Node(frame),
            "Row",
            Bounds::new(10., 10., 180., 40.),
            Color::hex(0x222222),
        ))
        .unwrap();
        // Sibling after the frame so entering the frame changes the split index.
        doc.add_node(Node::rectangle(
            page,
            "Header",
            Bounds::new(0., 0., 400., 16.),
            Color::hex(0x111111),
        ))
        .unwrap();
        let layer = doc
            .add_node(Node::rectangle(
                page,
                "Box",
                Bounds::new(10., 40., 60., 90.),
                Color::hex(0xbdb8ae),
            ))
            .unwrap();
        let mut editor = Editor::new(doc);
        editor.select(layer);
        let ctx = Context::default();
        let mut canvas = crate::canvas::Canvas::new(&ctx);
        let target = Target {
            view: Affine::IDENTITY,
            size: [400, 300],
        };
        let key = Key {
            scene: Arc::clone(editor.scene()),
            layer,
            target,
        };
        let images = prepare(&key, 1024).unwrap();
        canvas.drag.ready = Some((key, Some(images.upload(&ctx))));
        editor.pick_up(layer, (30., 60.).into(), Modifiers::NONE);
        // Enter the frame — gesture.split now differs from the cached scene.
        editor.pointer_move((180., 100.).into(), Modifiers::NONE);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_max(Pos2::ZERO, pos2(400., 300.))),
            time: Some(0.2),
            events: vec![Event::PointerMoved(pos2(180., 100.))],
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            canvas.show(ui, editor.scene(), &editor);
            // Must keep painting the cached textures immediately without wiping `ready`
            // or queuing a competing full-page CPU render while the new split prepares.
            assert!(canvas.drag.ready.is_some());
            assert!(canvas.requested.is_none());
        });
        out.drop_without_applying_deltas();
        // Quick release before the split prepare finishes still rebases cleanly.
        canvas.pointer_up(&mut editor);
        assert!(canvas.drag.released);
        assert!(Arc::ptr_eq(
            &canvas.drag.ready.as_ref().unwrap().0.scene,
            editor.scene()
        ));
    }
}
