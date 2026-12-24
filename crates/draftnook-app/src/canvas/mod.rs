//! Shows a scene in the window. The other files here draw and handle what is on top of it.

pub mod agent_marks;
pub mod board;
pub mod eyedropper;
pub mod frame_names;
pub mod grid_handles;
pub mod overlay;
pub mod renderer;
pub mod rulers;
pub mod typing;

use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, Point};
use draftnook_scene::Scene;
use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, Context, Rect, TextureHandle, TextureOptions, Ui, Vec2, pos2};

use crate::canvas::renderer::{Renderer, Request, Target};
use crate::previews::WHOLE;

/// Pictures are this much larger on each side than the canvas, in pixels. Panning then
/// shows no empty edge while the next picture is being drawn.
const MARGIN: u32 = 128;

pub struct Canvas {
    renderer: Renderer,
    /// What was requested last. The picture for it may not be finished yet.
    requested: Option<Request>,
    shown: Option<(TextureHandle, Target)>,
}

impl Canvas {
    pub fn new(ctx: &Context) -> Self {
        Self {
            renderer: Renderer::start(ctx.clone()),
            requested: None,
            shown: None,
        }
    }

    /// Fills the available area. `view` converts page coordinates into points of the
    /// area, where (0, 0) is its top left corner.
    pub fn show(&mut self, ui: &mut Ui, scene: &Arc<Scene>, view: Affine) {
        // egui measures in points. At 150% Windows scaling, one point is 1.5 pixels.
        // The picture has one pixel for each pixel of the screen, so edges stay sharp.
        let scale = ui.pixels_per_point();
        let area = ui.max_rect().round_to_pixels(scale);
        let view = whole_pixels(Affine::scale(scale.into()) * view);

        let target = target(area.size() * scale, view, ui.input(|i| i.max_texture_side));
        // The editor builds a new scene for every change, so comparing the address is enough.
        let is_requested = self
            .requested
            .as_ref()
            .is_some_and(|request| Arc::ptr_eq(&request.scene, scene) && request.target == target);
        if !is_requested {
            let request = Request {
                scene: Arc::clone(scene),
                target,
            };
            self.renderer.request(request.clone());
            self.requested = Some(request);
        }

        if let Some(picture) = self.renderer.picture() {
            // One pixel of the picture is one pixel of the screen, so nothing is mixed.
            let options = TextureOptions::NEAREST;
            let texture = ui.ctx().load_texture("canvas", picture.image, options);
            self.shown = Some((texture, picture.target));
        }
        if let Some((texture, target)) = &self.shown {
            let pixels = position(target, view);
            let rect = Rect::from_min_max(pixels.min / scale, pixels.max / scale);
            // egui multiplies the picture with a color, and white changes nothing.
            ui.painter().with_clip_rect(area).image(
                texture.id(),
                rect.translate(area.min.to_vec2()),
                WHOLE,
                Color32::WHITE,
            );
        }
    }
}

/// Moves the page by less than one pixel, so that panned pictures fit the pixels of the
/// screen exactly.
fn whole_pixels(view: Affine) -> Affine {
    view.with_translation(view.translation().round())
}

fn target(canvas: Vec2, view: Affine, max_side: usize) -> Target {
    let max_side = u32::try_from(max_side).unwrap_or(u32::MAX);
    let side = |pixels: f32| (pixels.round() as u32 + 2 * MARGIN).min(max_side);
    Target {
        view: Affine::translate((MARGIN.into(), MARGIN.into())) * view,
        size: [side(canvas.x), side(canvas.y)],
    }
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
        let target = target(vec2(300.0, 200.0), view, 4096);
        assert_eq!(target.size, [556, 456]);

        let same = position(&target, view);
        assert_eq!(same.min, pos2(-128.0, -128.0));
        assert_eq!(same.max, pos2(428.0, 328.0));

        let panned = position(&target, Affine::translate((5.0, 0.0)) * view);
        assert_eq!(panned, same.translate(vec2(5.0, 0.0)));

        let zoomed = position(&target, Affine::scale(2.0) * view);
        assert_eq!(zoomed.min, pos2(-256.0, -256.0));
        assert_eq!(zoomed.max, pos2(856.0, 656.0));
    }
}
