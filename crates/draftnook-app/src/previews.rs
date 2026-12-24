//! Small pictures of components, for Assets and for lists to choose from.

use std::collections::HashMap;
use std::sync::Arc;

use draftnook_doc::NodeId;
use draftnook_doc::kurbo::Affine;
use draftnook_editor::Editor;
use draftnook_render::Pixmap;
use draftnook_scene::Scene;
use draftnook_ui::Theme;
use draftnook_ui::tokens::{radius, space};
use eframe::egui::{Color32, ColorImage, Rect, TextureHandle, TextureId, Ui, pos2};

/// The side of a preview, in points.
pub const SIDE: f32 = 40.0;

pub const WHOLE: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1.0, 1.0),
};

/// What the renderer drew, for egui.
pub fn image(picture: &Pixmap) -> ColorImage {
    let size = [picture.width() as usize, picture.height() as usize];
    ColorImage::from_rgba_premultiplied(size, picture.data())
}

#[derive(Default)]
pub struct Previews(HashMap<NodeId, Preview>);

#[derive(Default)]
struct Preview {
    /// While the editor shows the same scene, nothing can have changed.
    seen: Option<Arc<Scene>>,
    scene: Scene,
    texture: Option<TextureHandle>,
    /// How large it was drawn, in pixels. Only for slides.
    size: [u32; 2],
}

impl Previews {
    /// Draws the component into a square. The picture is kept until it looks different.
    pub fn draw(&mut self, ui: &Ui, theme: &Theme, editor: &Editor, id: NodeId, area: Rect) {
        let preview = self.0.entry(id).or_default();
        if preview.update(editor, id) {
            let picture = square(&preview.scene, SIDE, ui.pixels_per_point());
            let load = |picture| {
                let options = Default::default();
                ui.ctx().load_texture("component", picture, options)
            };
            preview.texture = picture.map(load);
        }
        ui.painter()
            .rect_filled(area, radius::CONTROL, theme.preview_background);
        if let Some(texture) = &preview.texture {
            ui.painter()
                .image(texture.id(), area, WHOLE, Color32::WHITE);
        }
    }

    /// Fills the area with the slide.
    pub fn draw_slide(&mut self, ui: &Ui, editor: &Editor, id: NodeId, area: Rect) {
        let preview = self.0.entry(id).or_default();
        let size = area.size() * ui.pixels_per_point();
        let size = [size.x, size.y].map(|side| side.round().max(1.0) as u32);
        // Both must happen.
        let is_new = preview.update(editor, id) | (preview.size != size);
        if is_new {
            preview.size = size;
            let load = |picture| ui.ctx().load_texture("slide", picture, Default::default());
            preview.texture = picture_of(&preview.scene, id, size).map(load);
        }
        if let Some(texture) = &preview.texture {
            eframe::egui::Image::new(texture)
                .corner_radius(radius::CONTROL)
                .paint_at(ui, area);
        }
    }

    /// Only for components that were drawn before.
    pub fn texture(&self, id: NodeId) -> Option<TextureId> {
        Some(self.0.get(&id)?.texture.as_ref()?.id())
    }

    pub fn forget_deleted(&mut self, editor: &Editor) {
        self.0
            .retain(|id, _| editor.document_with(*id).node(*id).is_some());
    }
}

impl Preview {
    /// Returns whether the component looks different than before.
    fn update(&mut self, editor: &Editor, id: NodeId) -> bool {
        let seen = self.seen.replace(Arc::clone(editor.scene()));
        if seen.is_some_and(|seen| Arc::ptr_eq(&seen, editor.scene())) {
            return false;
        }
        let document = match editor.shown().node(id) {
            Some(_) => editor.shown(),
            None => editor.document_with(id),
        };
        let scene = draftnook_scene::build_layers(document, &[id], editor.fonts());
        let is_new = self.scene != scene;
        self.scene = scene;
        is_new
    }
}

/// A square picture with these sides, in points.
pub fn square(scene: &Scene, side: f32, scale: f32) -> Option<ColorImage> {
    let bounds = scene.bounds()?;
    let side = f64::from(side * scale);
    let room = side - 2.0 * f64::from(space::XS * scale);
    // Small ones keep their size.
    let zoom = (room / bounds.width())
        .min(room / bounds.height())
        .min(scale.into());
    let view = Affine::translate((side / 2.0, side / 2.0))
        * Affine::scale(zoom)
        * Affine::translate(-bounds.center().to_vec2());
    let side = side.ceil() as u32;
    Some(image(&draftnook_render::render(scene, view, side, side)?))
}

/// A slide with other sides than the picture keeps free space beside it.
pub fn picture_of(scene: &Scene, slide: NodeId, size: [u32; 2]) -> Option<ColorImage> {
    let slide = scene.item(slide)?;
    let [width, height] = size.map(f64::from);
    let zoom = (width / slide.size.width).min(height / slide.size.height);
    let view = Affine::translate((width / 2.0, height / 2.0))
        * Affine::scale(zoom)
        * Affine::translate(-slide.size.to_rect().center().to_vec2())
        * slide.transform.inverse();
    let picture = draftnook_render::render(scene, view, size[0], size[1])?;
    Some(image(&picture))
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, Document, Fill, Node, Op, Parent, Prop};
    use draftnook_editor::Edit;

    #[test]
    fn a_preview_is_new_only_if_the_component_changed() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let [button, card] = ["Button", "Card"].map(|name| {
            let node = Node::frame(page, name, Rect::new(0.0, 0.0, 80.0, 30.0));
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        let mut preview = Preview::default();
        assert!(preview.update(&editor, button));
        assert!(!preview.update(&editor, button));
        let mut paint = |node| {
            let prop = Prop::Fills(vec![Fill::solid(Color::hex(0xFF0000))]);
            let ops = vec![Op::Set { node, prop }];
            editor.edit(Some(Edit::finished(ops)));
            preview.update(&editor, button)
        };
        assert!(!paint(card));
        assert!(paint(button));
    }
}
