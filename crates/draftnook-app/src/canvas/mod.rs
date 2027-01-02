//! Shows a scene in the window. The other files here draw and handle what is on top of it.

pub mod agent_marks;
pub mod board;
mod drag;
pub mod eyedropper;
pub mod frame_names;
pub mod grid_handles;
pub mod overlay;
mod overview;
pub mod renderer;
pub mod rulers;
pub mod typing;

use std::sync::Arc;
use std::time::Duration;

use draftnook_doc::kurbo::{Affine, Point};
use draftnook_scene::Scene;
use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, Context, Rect, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2};

use crate::canvas::renderer::{Renderer, Request, Target, Update};
use crate::previews::WHOLE;

/// Pictures are this much larger on each side than the canvas, in pixels. Panning slides
/// the cached GPU texture at full framerate without re-rendering until the viewport comes
/// within `REPAINT_MARGIN` pixels of its edge.
const MARGIN: u32 = 256;
/// Start drawing a new picture in the background once fewer than this many pre-rendered
/// pixels remain outside the visible canvas on any side.
const REPAINT_MARGIN: f32 = 64.0;
/// Shifts the extra margin pool in the active pan direction (keeping total texture size
/// unchanged) so fast Space+drag pans trigger far fewer background renders and uploads.
const PAN_BIAS: u32 = 128;
/// Let gestures scale on the GPU without texture upload stalls, then rasterize
/// a crisp frame once zoom settles for this duration.
const SETTLE_SECS: f64 = 0.08;
/// Refresh mid-zoom if the live zoom diverges by more than this ratio from the shown frame.
const ZOOM_DRIFT_LIMIT: f64 = 2.0;

struct Shown {
    texture: TextureHandle,
    target: Target,
    scene: Arc<Scene>,
}

pub struct Canvas {
    drag: drag::Drag,
    overview: overview::Overview,
    renderer: Renderer,
    requested: Option<(Arc<Scene>, Target)>,
    rendering: bool,
    shown: Option<Shown>,
    last_view: Option<Affine>,
    last_zoom_change: Option<f64>,
    just_nudged: bool,
    nudged_at: Option<f64>,
}

impl Canvas {
    pub fn new(ctx: &Context) -> Self {
        Self {
            drag: drag::Drag::default(),
            overview: overview::Overview::default(),
            renderer: Renderer::start(ctx.clone()),
            requested: None,
            rendering: false,
            shown: None,
            last_view: None,
            last_zoom_change: None,
            just_nudged: false,
            nudged_at: None,
        }
    }

    /// Hand off the final layer geometry before the editor discards the gesture.
    pub fn pointer_up(&mut self, editor: &mut draftnook_editor::Editor) {
        let moving = editor
            .layer_preview()
            .filter(|(base, ..)| !Arc::ptr_eq(base, editor.scene()))
            .map(|(base, layer)| (Arc::clone(base), layer));
        editor.pointer_up();
        if let Some((base, layer)) = moving {
            self.drag.released(&base, layer, editor.scene());
        }
    }

    /// Nudge the selection while rebasing prepared layer textures so keyboard moves stay
    /// locked 1:1 with the selection overlay without waiting for full-page re-renders.
    pub fn nudge(
        &mut self,
        editor: &mut draftnook_editor::Editor,
        distance: draftnook_doc::kurbo::Vec2,
    ) {
        let before = editor
            .layer_preview()
            .map(|(base, layer)| (Arc::clone(base), layer));
        editor.nudge(distance);
        if let Some((base, layer)) = before
            && !Arc::ptr_eq(&base, editor.scene())
            && self.drag.nudged(&base, layer, editor.scene())
        {
            self.just_nudged = true;
        }
    }

    /// Fills the available area with the current design or its outlines.
    pub fn show(&mut self, ui: &mut Ui, scene: &Arc<Scene>, editor: &draftnook_editor::Editor) {
        let view = editor.view.to_affine();
        let layer = editor.layer_preview();
        // egui measures in points. At 150% Windows scaling, one point is 1.5 pixels.
        // The picture has one pixel for each pixel of the screen, so edges stay sharp.
        let scale = ui.pixels_per_point();
        let area = ui.max_rect().round_to_pixels(scale);
        let view = whole_pixels(Affine::scale(scale.into()) * view);
        let (now, idle) = ui.input(|i| (i.time, i.pointer.time_since_last_movement()));
        if std::mem::take(&mut self.just_nudged) {
            self.nudged_at = Some(now);
        }
        // Request each presentation from the vsynced swapchain, with no fixed
        // frame timer. After a pause let the renderer refine the exact layout.
        let active =
            editor.is_dragging() && (self.last_view != Some(view) || f64::from(idle) < SETTLE_SECS);
        if active {
            ui.ctx().request_repaint();
        }

        let pan_delta = match self.last_view {
            Some(prev) => {
                if !same_linear(prev, view) {
                    self.last_zoom_change = Some(now);
                }
                let delta = view.translation() - prev.translation();
                vec2(delta.x as f32, delta.y as f32)
            }
            None => Vec2::ZERO,
        };
        self.last_view = Some(view);

        let canvas_pixels = area.size() * scale;
        let max_side = ui.input(|i| i.max_texture_side);
        self.finish_render(ui.ctx(), scene, canvas_pixels, view);
        let target = Target {
            view,
            size: [canvas_pixels.x, canvas_pixels.y]
                .map(|n| (n.round() as u32).max(1).min(max_side as u32)),
        };
        let current = self.shown.as_ref().is_some_and(|shown| {
            Arc::ptr_eq(&shown.scene, scene) && covers(&shown.target, canvas_pixels, view, max_side)
        });
        self.overview
            .update(ui, scene, current && !editor.is_dragging());
        let preview = self.drag.show(ui, area, target, scene, layer, current);
        // Keep a move on the same textures through brief pauses over drop
        // targets. Only resizing needs an exact layout while still held.
        if preview
            && layer.is_some_and(|(base, ..)| !Arc::ptr_eq(base, scene))
            && (active || editor.layer_drag().is_some())
        {
            return;
        }
        // Keep continuous arrow-key nudging on the GPU preview without spamming
        // background full-page renders; settle once the key pauses.
        if preview
            && !current
            && let Some(at) = self.nudged_at
            && now - at < SETTLE_SECS
        {
            let remaining = (SETTLE_SECS - (now - at)).max(0.005);
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(remaining));
            return;
        }
        // A new topmost shape has no previous texture. Use the existing canvas
        // as its background until release, including the final pointer event.
        let added = self.shown.as_ref().and_then(|shown| {
            if current || preview || !covers(&shown.target, canvas_pixels, view, max_side) {
                return None;
            }
            added_shape(&shown.scene, scene, view, area.min, scale)
        });
        let drawing = added.is_some() && editor.is_dragging();
        // The editor builds a new scene for every change, so comparing the address is enough.
        // Pure panning reuses the cached picture until the viewport nears its pre-rendered edge.
        let is_covered = self.requested.as_ref().is_some_and(|(requested, target)| {
            Arc::ptr_eq(requested, scene) && covers(target, canvas_pixels, view, max_side)
        });
        let defer_zoom = !is_covered
            && self.shown.as_ref().is_some_and(|shown| {
                should_defer_zoom(
                    shown,
                    scene,
                    canvas_pixels,
                    view,
                    now,
                    self.last_zoom_change,
                )
            });
        if defer_zoom {
            if let Some(changed) = self.last_zoom_change {
                let remaining = (SETTLE_SECS - (now - changed)).max(0.005);
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(remaining));
            }
        } else if !drawing && !is_covered && !self.rendering {
            // Only request another picture after applying the previous one. Its patch
            // must use exactly the scene and pixel coordinates we have in the texture.
            let reusable = self
                .shown
                .as_ref()
                .filter(|shown| covers(&shown.target, canvas_pixels, view, max_side));
            let target = reusable.map_or_else(
                || target_with_bias(canvas_pixels, view, pan_delta, max_side),
                |shown| shown.target,
            );
            self.rendering = self.renderer.request(Request {
                scene: Arc::clone(scene),
                target,
                base: reusable.map(|shown| Arc::clone(&shown.scene)),
            });
            self.requested = Some((Arc::clone(scene), target));
        }

        if !preview && let Some(shown) = &self.shown {
            let pixels = position(&shown.target, view);
            let rect = Rect::from_min_max(pixels.min / scale, pixels.max / scale);
            let rect = rect.translate(area.min.to_vec2());
            if Arc::ptr_eq(scene, &shown.scene) {
                self.overview.fill_gaps(ui, area, view, rect);
            }
            // egui multiplies the picture with a color, and white changes nothing.
            ui.painter().with_clip_rect(area).image(
                shown.texture.id(),
                rect,
                WHOLE,
                Color32::WHITE,
            );
            if let Some(shape) = added {
                ui.painter().with_clip_rect(area).add(shape);
            }
        }
    }

    fn finish_render(&mut self, ctx: &Context, scene: &Arc<Scene>, canvas: Vec2, view: Affine) {
        let Some(picture) = self.renderer.picture() else {
            return;
        };
        self.rendering = false;
        // A close-up can arrive after the wheel has already reversed. Don't
        // discard a wider view for a stale crop with less of the page in it.
        if let Some(shown) = &self.shown
            && Arc::ptr_eq(scene, &shown.scene)
            && (!Arc::ptr_eq(scene, &picture.scene)
                || loses_coverage(&shown.target, &picture.target, canvas, view))
        {
            self.requested = Some((Arc::clone(scene), shown.target));
            return;
        }
        let Some(update) = picture.update else {
            return;
        };
        // Integer-pixel alignment keeps LINEAR sharp at 1:1 and smooth during zoom.
        let options = TextureOptions::LINEAR;
        if let Some(shown) = &mut self.shown {
            match update {
                Update::Full(image) => shown.texture.set(image, options),
                Update::Partial { origin, image } => {
                    shown.texture.set_partial(origin, image, options)
                }
                Update::Unchanged => {}
            }
            shown.target = picture.target;
            shown.scene = picture.scene;
        } else if let Update::Full(image) = update {
            self.shown = Some(Shown {
                texture: ctx.load_texture("canvas", image, options),
                target: picture.target,
                scene: picture.scene,
            });
        }
    }
}

/// Only overlay a shape when all pixels below it are already current.
fn added_shape(
    base: &Scene,
    scene: &Scene,
    view: Affine,
    origin: eframe::egui::Pos2,
    scale: f32,
) -> Option<eframe::egui::Shape> {
    use draftnook_scene::ShapeKind;
    use eframe::egui::Shape;

    let (item, behind) = scene.items.split_last()?;
    let [fill] = &item.fills[..] else { return None };
    let color = fill.color()?;
    if !fill.visible
        || !fill.blend.is_normal()
        || item.blend.is_some_and(|mode| !mode.is_normal())
        || !item.strokes.is_empty()
        || item.visible_effects().next().is_some()
        || item.mask.is_some()
        || !same_linear(item.transform, Affine::IDENTITY)
        || behind != base.items
        || base.background != scene.background
        || base.assets != scene.assets
        || base.patterns != scene.patterns
        || base.top_items().any(|(_, layer)| layer.mask.is_some())
    {
        return None;
    }
    let bounds = view.transform_rect_bbox(item.bounds());
    let point = |x: f64, y: f64| origin + vec2(x as f32, y as f32) / scale;
    let rect = Rect::from_min_max(point(bounds.x0, bounds.y0), point(bounds.x1, bounds.y1));
    let color = overlay::color32(color.with_alpha(color.alpha * item.opacity as f32));
    match item.kind {
        ShapeKind::Rectangle(corners) if corners.even_radius() == Some(0.) => {
            Some(Shape::rect_filled(rect, 0., color))
        }
        ShapeKind::Ellipse => Some(Shape::ellipse_filled(
            rect.center(),
            rect.size() * 0.5,
            color,
        )),
        _ => None,
    }
}

/// Moves the page by less than one pixel, so that panned pictures fit the pixels of the
/// screen exactly.
fn whole_pixels(view: Affine) -> Affine {
    view.with_translation(view.translation().round())
}

fn target_with_bias(canvas: Vec2, view: Affine, pan_delta: Vec2, max_side: usize) -> Target {
    let max_side = u32::try_from(max_side).unwrap_or(u32::MAX);
    let axis = |pixels: f32, delta: f32| {
        let visible = (pixels.round().max(1.0) as u32).min(max_side);
        let total_margin = max_side.saturating_sub(visible).min(2 * MARGIN);
        let half = total_margin / 2;
        // Positive pan delta shifts the page right/down, exposing the left/top edge first.
        let margin_min = if delta > 0.5 {
            (half + PAN_BIAS).min(total_margin)
        } else if delta < -0.5 {
            half.saturating_sub(PAN_BIAS)
        } else {
            half
        };
        (visible + total_margin, margin_min)
    };
    let (width, margin_x) = axis(canvas.x, pan_delta.x);
    let (height, margin_y) = axis(canvas.y, pan_delta.y);
    Target {
        view: Affine::translate((margin_x.into(), margin_y.into())) * view,
        size: [width, height],
    }
}

fn loses_coverage(old: &Target, incoming: &Target, canvas: Vec2, view: Affine) -> bool {
    let area = Rect::from_min_size(pos2(0., 0.), canvas);
    let coverage = |target| {
        let visible = area.intersect(position(target, view));
        if visible.is_positive() {
            visible.area()
        } else {
            0.
        }
    };
    coverage(incoming) < coverage(old)
}

/// Whether we can let the GPU smoothly scale `shown` during continuous zoom without
/// triggering a heavy software re-render and texture upload on every scroll tick.
fn should_defer_zoom(
    shown: &Shown,
    scene: &Arc<Scene>,
    canvas: Vec2,
    view: Affine,
    now: f64,
    last_zoom_change: Option<f64>,
) -> bool {
    let Some(changed) = last_zoom_change else {
        return false;
    };
    can_defer_zoom(
        &shown.target,
        Arc::ptr_eq(&shown.scene, scene),
        canvas,
        view,
        now - changed,
    )
}

fn can_defer_zoom(
    cached: &Target,
    same_scene: bool,
    canvas: Vec2,
    view: Affine,
    since_zoom: f64,
) -> bool {
    if !same_scene || since_zoom >= SETTLE_SECS || same_linear(cached.view, view) {
        return false;
    }
    let ratio = linear_scale(view) / linear_scale(cached.view).max(1e-6);
    if !(1.0 / ZOOM_DRIFT_LIMIT..=ZOOM_DRIFT_LIMIT).contains(&ratio) {
        return false;
    }
    // Keep deferring only while the scaled cached texture still fills the visible viewport.
    let pixels = position(cached, view);
    pixels.min.x <= 0.0
        && pixels.min.y <= 0.0
        && pixels.max.x >= canvas.x
        && pixels.max.y >= canvas.y
}

fn linear_scale(view: Affine) -> f64 {
    let [a, b, _, _, _, _] = view.as_coeffs();
    a.hypot(b)
}

/// Whether `cached` has the same zoom/orientation as `view` and still covers the visible
/// canvas with enough margin to keep panning smoothly without blank edges.
fn covers(cached: &Target, canvas: Vec2, view: Affine, max_side: usize) -> bool {
    if !same_linear(cached.view, view) || cached.size.iter().any(|side| *side as usize > max_side) {
        return false;
    }
    let max_side = u32::try_from(max_side).unwrap_or(u32::MAX) as f32;
    let want_x = ((max_side - canvas.x) * 0.5).clamp(0.0, REPAINT_MARGIN);
    let want_y = ((max_side - canvas.y) * 0.5).clamp(0.0, REPAINT_MARGIN);
    let pixels = position(cached, view);
    pixels.min.x <= -want_x
        && pixels.min.y <= -want_y
        && pixels.max.x >= canvas.x + want_x
        && pixels.max.y >= canvas.y + want_y
}

fn same_linear(a: Affine, b: Affine) -> bool {
    let [a0, a1, a2, a3, _, _] = a.as_coeffs();
    let [b0, b1, b2, b3, _, _] = b.as_coeffs();
    (a0 - b0).abs() <= 1e-6
        && (a1 - b1).abs() <= 1e-6
        && (a2 - b2).abs() <= 1e-6
        && (a3 - b3).abs() <= 1e-6
}

/// Where a picture belongs on the canvas, in pixels. While a newer one is being drawn,
/// this moves and scales the old one to the current view.
fn position(target: &Target, view: Affine) -> Rect {
    let to_canvas = view * target.view.inverse();
    let corner = |x: u32, y: u32| {
        let point = to_canvas * Point::new(x.into(), y.into());
        pos2(point.x as f32, point.y as f32)
    };
    let [width, height] = target.size;
    Rect::from_min_max(corner(0, 0), corner(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn an_old_picture_follows_the_view() {
        let view = Affine::translate((10.0, 20.0)) * Affine::scale(2.0);
        let target = target_with_bias(vec2(300.0, 200.0), view, Vec2::ZERO, 4096);
        assert_eq!(target.size, [812, 712]);

        let same = position(&target, view);
        assert_eq!(same.min, pos2(-256.0, -256.0));
        assert_eq!(same.max, pos2(556.0, 456.0));

        let panned = position(&target, Affine::translate((5.0, 0.0)) * view);
        assert_eq!(panned, same.translate(vec2(5.0, 0.0)));

        let zoomed = position(&target, Affine::scale(2.0) * view);
        assert_eq!(zoomed.min, pos2(-512.0, -512.0));
        assert_eq!(zoomed.max, pos2(1112.0, 912.0));
    }

    #[test]
    fn panning_within_margin_reuses_the_cached_target() {
        let canvas = vec2(800.0, 600.0);
        let view = Affine::translate((10.0, 20.0)) * Affine::scale(1.5);
        let cached = target_with_bias(canvas, view, Vec2::ZERO, 4096);

        // Small pans stay inside the pre-rendered buffer — no re-render needed.
        assert!(covers(&cached, canvas, view, 4096));
        assert!(covers(
            &cached,
            canvas,
            Affine::translate((120.0, -100.0)) * view,
            4096
        ));

        // Panning within REPAINT_MARGIN of the edge triggers a fresh background tile.
        assert!(!covers(
            &cached,
            canvas,
            Affine::translate((200.0, 0.0)) * view,
            4096
        ));

        // Zooming always triggers a crisp re-render.
        assert!(!covers(&cached, canvas, Affine::scale(1.1) * view, 4096));

        // Growing the viewport beyond the cached margin triggers a re-render.
        assert!(!covers(&cached, vec2(1250.0, 600.0), view, 4096));
    }

    #[test]
    fn directional_pan_bias_extends_runway_without_growing_texture() {
        let canvas = vec2(800.0, 600.0);
        let view = Affine::scale(1.0);
        // Dragging right exposes the left edge, so bias puts 384px on the left and 128px on the right.
        let biased = target_with_bias(canvas, view, vec2(20.0, 0.0), 4096);
        assert_eq!(biased.size, [1312, 1112]);
        assert!(covers(
            &biased,
            canvas,
            Affine::translate((300.0, 0.0)) * view,
            4096
        ));
        assert!(!covers(
            &biased,
            canvas,
            Affine::translate((330.0, 0.0)) * view,
            4096
        ));
    }

    #[test]
    fn late_close_up_cannot_replace_the_wider_canvas_after_zoom_reverses() {
        let canvas = vec2(2560., 1440.);
        let wide = target_with_bias(canvas, Affine::IDENTITY, Vec2::ZERO, 4096);
        let zoom = Affine::translate((-1280., -720.)) * Affine::scale(2.);
        let close = target_with_bias(canvas, zoom, Vec2::ZERO, 4096);
        assert!(loses_coverage(&wide, &close, canvas, Affine::IDENTITY));
        assert!(!loses_coverage(&close, &wide, canvas, Affine::IDENTITY));
        assert!(!loses_coverage(&wide, &close, canvas, zoom));
    }

    #[test]
    fn continuous_zoom_defers_raster_until_settled_or_edges_exposed() {
        let canvas = vec2(800.0, 600.0);
        let view = Affine::scale(1.0);
        let cached = target_with_bias(canvas, view, Vec2::ZERO, 4096);

        // Mild zoom in while scrolling stays GPU-scaled until zoom settles.
        assert!(can_defer_zoom(
            &cached,
            true,
            canvas,
            Affine::scale(1.25) * view,
            0.02
        ));
        // Once settled, rasterize crisply.
        assert!(!can_defer_zoom(
            &cached,
            true,
            canvas,
            Affine::scale(1.25) * view,
            SETTLE_SECS
        ));
        // Scene edits never defer.
        assert!(!can_defer_zoom(
            &cached,
            false,
            canvas,
            Affine::scale(1.25) * view,
            0.01
        ));
        // Zooming past ZOOM_DRIFT_LIMIT refreshes mid-gesture.
        assert!(!can_defer_zoom(
            &cached,
            true,
            canvas,
            Affine::scale(2.5) * view,
            0.01
        ));
    }
}
