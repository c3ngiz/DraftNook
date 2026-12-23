//! The names of fonts, written in the fonts themselves.

use draftnook_doc::kurbo::{Affine, Rect as PageRect};
use draftnook_doc::{Color, Document, Node, NodeKind, Parent, TextContent};
use draftnook_text::Fonts;
use draftnook_ui::{Theme, fonts};
use eframe::egui::{self, ColorImage, Id, TextureHandle, Ui, pos2};

/// Draws the name into `area`. The picture is kept until the app is closed.
pub fn draw(ui: &Ui, theme: &Theme, fonts: &Fonts, family: &str, area: egui::Rect) {
    let scale = ui.pixels_per_point();
    let id = Id::unique(("font preview", family, scale.to_bits()));
    let texture = ui.data(|data| data.get_temp::<TextureHandle>(id));
    let texture = texture.or_else(|| {
        let image = picture(fonts, family, area.size() * scale, scale)?;
        let texture = ui.ctx().load_texture(family, image, Default::default());
        ui.data_mut(|data| data.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(texture) = texture {
        let whole = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        // The picture is white, so it can take any color.
        ui.painter()
            .image(texture.id(), area, whole, theme.text_primary);
    }
}

fn picture(fonts: &Fonts, family: &str, size: egui::Vec2, scale: f32) -> Option<ColorImage> {
    let mut document = Document::new();
    let page = document.add_page("Preview");
    let mut content = TextContent::new(family);
    content.family = family.to_owned();
    content.size = fonts::size::TITLE.into();
    let height = f64::from(size.y / scale);
    let line = fonts.layout(&content, Default::default()).size.height;
    let top = (height - line) / 2.0;
    let rect = PageRect::new(0.0, top, 1.0, top + 1.0);
    let white = Color::hex(0xFFFFFF);
    let mut node = Node::rectangle(Parent::Page(page), "Name", rect, white);
    node.kind = NodeKind::Text(content);
    document.add_node(node)?;
    let scene = draftnook_scene::build(&document, page, fonts);
    let [width, height] = [size.x as u32, size.y as u32];
    let view = Affine::scale(scale.into());
    let pixmap = draftnook_render::render(&scene, view, width, height)?;
    let size = [width as usize, height as usize];
    Some(ColorImage::from_rgba_premultiplied(size, pixmap.data()))
}
