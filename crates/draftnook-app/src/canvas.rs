//! Shows a scene in the window.

use draftnook_doc::kurbo::Affine;
use draftnook_render::render;
use draftnook_scene::Scene;
use eframe::egui::emath::GuiRounding;
use eframe::egui::{Color32, ColorImage, Rect, TextureHandle, TextureOptions, Ui, pos2};

pub struct Canvas {
    scene: Scene,
    picture: Option<Picture>,
}

/// A drawn picture, and what it was drawn for.
struct Picture {
    texture: TextureHandle,
    view: Affine,
    size: [u32; 2],
}

impl Canvas {
    pub fn new(scene: Scene) -> Self {
        Self {
            scene,
            picture: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.scene.items.is_empty()
    }

    /// Fills the available area. `view` converts page coordinates into points of the
    /// area, where (0, 0) is its top left corner.
    pub fn show(&mut self, ui: &mut Ui, view: Affine) {
        // egui measures in points. At 150% Windows scaling, one point is 1.5 pixels.
        // The picture has one pixel for each pixel of the screen, so edges stay sharp.
        let scale = ui.pixels_per_point();
        let area = ui.max_rect().round_to_pixels(scale);
        let pixels = area.size() * scale;
        let size = [pixels.x.round() as u32, pixels.y.round() as u32];
        let view = Affine::scale(scale.into()) * view;

        let is_current = |picture: &Picture| picture.view == view && picture.size == size;
        if !self.picture.as_ref().is_some_and(is_current) {
            self.picture = draw(ui, &self.scene, view, size);
        }
        if let Some(picture) = &self.picture {
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            // egui multiplies the picture with a color, and white changes nothing.
            ui.painter()
                .image(picture.texture.id(), area, whole, Color32::WHITE);
        }
    }
}

fn draw(ui: &Ui, scene: &Scene, view: Affine, size: [u32; 2]) -> Option<Picture> {
    let pixmap = render(scene, view, size[0], size[1])?;
    let size_in_memory = size.map(|side| side as usize);
    let image = ColorImage::from_rgba_premultiplied(size_in_memory, pixmap.data());
    let texture = ui
        .ctx()
        .load_texture("canvas", image, TextureOptions::NEAREST);
    Some(Picture {
        texture,
        view,
        size,
    })
}
