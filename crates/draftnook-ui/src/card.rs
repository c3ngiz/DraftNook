//! A card with a picture and a name, for files and components.

use egui::{
    Rect, Response, Role, Sense, Stroke, StrokeKind, TextureHandle, Ui, WidgetInfo, pos2, vec2,
};

use crate::fonts::{self, Icon};
use crate::list::{draw_icon, draw_text_in};
use crate::paint;
use crate::tokens::{Theme, height, radius, space};

pub struct Card<'a> {
    pub name: &'a str,
    /// A second, less important text.
    pub detail: &'a str,
    pub picture: Option<&'a TextureHandle>,
    /// Stands in for a missing picture.
    pub icon: Icon,
    pub selected: bool,
    pub is_starred: bool,
}

/// The height of a card with this width.
pub fn card_height(width: f32) -> f32 {
    width * 0.75 + height::CONTROL + fonts::size::BODY + space::S
}

/// A picture with a name below it. Also returns the place of the name, for a field to
/// change it.
pub fn card(ui: &mut Ui, theme: &Theme, width: f32, card: &Card) -> (Response, Rect) {
    let size = vec2(width, card_height(width));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response
        .widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, card.selected, card.name));
    let area = Rect::from_min_size(rect.min, vec2(width, width * 0.75));
    let name = Rect::from_min_size(
        area.left_bottom() + vec2(space::XS, space::XS),
        vec2(width - space::S, fonts::size::BODY + space::S),
    );
    if !ui.is_rect_visible(rect) {
        return (response, name);
    }
    ui.painter()
        .rect_filled(area, radius::CARD, theme.surface_field);
    match card.picture {
        Some(picture) => {
            ui.painter()
                .rect_filled(area, radius::CARD, theme.preview_background);
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            egui::Image::new(picture)
                .uv(whole)
                .corner_radius(radius::CARD)
                .paint_at(ui, area);
        }
        None => {
            paint::icon(
                ui,
                area.center(),
                card.icon,
                2.0 * fonts::size::ICON,
                theme.text_muted,
            );
        }
    }
    let (thickness, color) = match (card.selected, response.hovered()) {
        (true, _) => (2.0, theme.accent_line),
        (false, true) => (1.0, theme.border_strong),
        // A light picture is hard to see on a light page.
        (false, false) => (1.0, theme.border_subtle),
    };
    let outline = Stroke::new(thickness, color);
    ui.painter()
        .rect_stroke(area, radius::CARD, outline, StrokeKind::Inside);
    paint::focus_ring(ui, theme, area, &response);
    let mut text = name;
    if card.is_starred {
        draw_icon(ui, name, Icon::Star, theme.accent_line);
        text.max.x -= fonts::size::ICON + space::XS;
    }
    draw_text_in(ui, text, card.name, theme.text_primary);
    let detail = name.translate(vec2(0.0, name.height() - space::XXS));
    draw_text_in(ui, detail, card.detail, theme.text_muted);
    (response, name)
}
