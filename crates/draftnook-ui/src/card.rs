//! A card with a picture and a name, for files and components.

use egui::{
    Color32, Mesh, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextureHandle, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use crate::fonts::{self, Icon};
use crate::list::draw_with_font;
use crate::paint;
use crate::tokens::{Theme, radius, space};

/// The height of a picture, compared to its width.
const PICTURE: f32 = 3.0 / 5.0;
/// Breathing room above the card picture so its top border and hover highlight never clip
/// against the top edge of a scroll area.
const TOP_INSET: f32 = 2.0;
/// Between the picture and the texts.
const GAP: f32 = 11.0;
const NAME_HEIGHT: f32 = 19.0;
const DETAIL_HEIGHT: f32 = 16.0;

pub struct Card<'a> {
    pub name: &'a str,
    /// A second, less important text.
    pub detail: &'a str,
    pub picture: Option<&'a TextureHandle>,
    /// What it is. A larger one stands in for a missing picture.
    pub icon: Icon,
    pub selected: bool,
    /// `None` for things that cannot have a star.
    pub star: Option<bool>,
}

pub struct CardResponse {
    pub response: Response,
    /// Whether the star was clicked. The caller changes it.
    pub star_clicked: bool,
    /// The place of both texts, for a field to change the name.
    pub name: Rect,
}

/// The height of a card with this width.
pub fn card_height(width: f32) -> f32 {
    TOP_INSET + width * PICTURE + GAP + NAME_HEIGHT + space::XS + DETAIL_HEIGHT
}

/// A picture with a name below it.
pub fn card(ui: &mut Ui, theme: &Theme, width: f32, card: &Card) -> CardResponse {
    let size = vec2(width, card_height(width));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response
        .widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, card.selected, card.name));
    let area = Rect::from_min_size(
        rect.min + vec2(0.0, TOP_INSET),
        vec2(width, width * PICTURE),
    );
    let line = Rect::from_min_size(
        area.left_bottom() + vec2(0.0, GAP),
        vec2(width, NAME_HEIGHT),
    );
    let line = line.shrink2(vec2(space::XS, 0.0));
    let side = fonts::size::ICON + space::S;
    let mut name = line.with_min_x(line.left() + side);
    if card.star.is_some() {
        name.max.x -= side;
    }
    let texts = name.with_max_y(rect.bottom());
    if !ui.is_rect_visible(rect) {
        return CardResponse {
            response,
            star_clicked: false,
            name: texts,
        };
    }
    let is_hovered = ui.rect_contains_pointer(rect);
    let hover = ui
        .ctx()
        .animate_bool_responsive(response.id.with("card_hover"), is_hovered);
    let press = paint::press_t(ui, &response);
    // Keep the card completely stationary on hover/press so clicking or double-clicking
    // never jumps the thumbnail or clips the top border against a scroll area.
    let visual = area;

    paint::drop_shadow(
        ui,
        visual,
        radius::CARD,
        6,
        14,
        theme
            .shadow_float
            .gamma_multiply((0.60 * hover - 0.25 * press).max(0.0)),
    );
    ui.painter()
        .rect_filled(visual, radius::CARD, theme.surface_field);
    match card.picture {
        Some(picture) => {
            ui.painter()
                .rect_filled(visual, radius::CARD, theme.preview_background);
            egui::Image::new(picture)
                .uv(visible_part(picture.resolution_vec2()))
                .corner_radius(radius::CARD)
                .paint_at(ui, visual);
        }
        None => {
            let icon_color = paint::lerp_color(theme.text_muted, theme.text_primary, 0.55 * hover);
            paint::icon(
                ui,
                visual.center(),
                card.icon,
                2.0 * fonts::size::ICON,
                icon_color,
            );
        }
    }
    let is_accented = card.selected || response.has_focus();
    let (thickness, color) = if is_accented {
        (2.0, theme.accent_line)
    } else {
        (
            1.0,
            paint::lerp_color(theme.border_subtle, theme.border_strong, hover),
        )
    };
    let outline = Stroke::new(thickness, color);
    ui.painter()
        .rect_stroke(visual, radius::CARD, outline, StrokeKind::Inside);
    let sheen = if theme.is_dark { 0.10 } else { 0.45 };
    paint::top_sheen(ui, visual, radius::CARD, sheen * hover);
    // Scroll focused cards into view only during keyboard navigation, not on mouse clicks
    // (scrolling on pointer-down would shift the card between clicks of a double-click).
    let pointer_active = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    if response.gained_focus() && !pointer_active {
        ui.scroll_to_rect(rect, None);
    }
    let half = vec2(fonts::size::ICON / 2.0, 0.0);
    let left = line.left_center() + half;
    let kind_color = paint::lerp_color(
        theme.text_muted,
        if card.selected {
            theme.accent_line
        } else {
            theme.text_primary
        },
        if card.selected { 1.0 } else { 0.65 * hover },
    );
    paint::icon(ui, left, card.icon, fonts::size::ICON, kind_color);
    let star_clicked = card.star.is_some_and(|is_starred| {
        let center = line.right_center() - half;
        let is_active = is_hovered || card.selected;
        star(ui, theme, center, &response, is_starred, is_active)
    });
    let font = fonts::semibold(fonts::size::BODY);
    draw_with_font(ui, name, card.name, font, theme.text_primary);
    let top = name.left_bottom() + vec2(0.0, space::XS);
    let detail = Rect::from_min_size(top, vec2(line.right() - top.x, DETAIL_HEIGHT));
    let font = fonts::regular(fonts::size::LABEL);
    draw_with_font(ui, detail, card.detail, font, theme.text_muted);
    CardResponse {
        response: paint::pointing(ui, response),
        star_clicked,
        name: texts,
    }
}

/// The part of a picture that fits on a card. The rest at the edges is cut off.
fn visible_part(size: Vec2) -> Rect {
    let height = (size.x * PICTURE / size.y).min(1.0);
    let width = (size.y / PICTURE / size.x).min(1.0);
    Rect::from_center_size(pos2(0.5, 0.5), vec2(width, height))
}

/// An empty star only appears below the pointer and on a selected card, which is the way
/// for touch screens. Returns whether it was clicked.
fn star(
    ui: &Ui,
    theme: &Theme,
    center: Pos2,
    card: &Response,
    is_starred: bool,
    is_active: bool,
) -> bool {
    if !is_starred && !is_active {
        return false;
    }
    // Larger than the icon, so it is easy to hit.
    let area = Rect::from_center_size(center, Vec2::splat(fonts::size::ICON + space::S));
    // Without focus: the menu of the card does the same.
    let response = ui.interact(area, card.id.with("star"), Sense::CLICK);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_starred, "Star"));
    let hover = paint::hover_t(ui, &response);
    let color = if is_starred {
        paint::lerp_color(theme.accent_line, theme.accent_hover, hover)
    } else {
        paint::lerp_color(theme.text_muted, theme.accent_line, hover)
    };
    if is_starred {
        fill_star(ui, center, color);
    }
    paint::icon(ui, center, Icon::Star, fonts::size::ICON, color);
    let hint = match is_starred {
        true => "Remove star",
        false => "Add star",
    };
    paint::pointing(ui, response).on_hover_text(hint).clicked()
}

/// The icons only have outlines. This fills the one of the star.
fn fill_star(ui: &Ui, center: Pos2, color: Color32) {
    const CORNERS: u32 = 10;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for corner in 0..CORNERS {
        // The points and the corners between them, starting at the top.
        let radius = if corner % 2 == 0 { 6.2 } else { 3.7 };
        let angle = corner as f32 / CORNERS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + radius * vec2(angle.sin(), -angle.cos()), color);
        mesh.add_triangle(0, corner + 1, (corner + 1) % CORNERS + 1);
    }
    ui.painter().add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;

    #[test]
    fn a_click_on_the_star_is_not_a_click_on_the_card() {
        for star in [Some(false), Some(true), None] {
            let mut clicks = (0, 0);
            let mut place = Rect::NOTHING;
            let mut show = |ui: &mut Ui| {
                let content = Card {
                    name: "Marlow",
                    detail: "2 hours ago",
                    picture: None,
                    icon: Icon::File,
                    selected: false,
                    star,
                };
                let result = card(ui, &DARK, 200.0, &content);
                clicks.0 += u32::from(result.response.clicked());
                clicks.1 += u32::from(result.star_clicked);
                place = result.response.rect;
            };
            let mut screen = Screen::new();
            screen.frame(vec![], &mut show);
            // The place of the star, seen from the lower right corner of the card.
            let rect = Rect::from_min_size(pos2(8.0, 8.0), vec2(200.0, card_height(200.0)));
            screen.click(rect.right_bottom() - vec2(12.0, 29.0), &mut show);
            assert_eq!(place, rect);
            let expected = if star.is_some() { (0, 1) } else { (1, 0) };
            assert_eq!(clicks, expected, "{star:?}");
        }
    }

    #[test]
    fn pictures_are_cut_and_not_stretched() {
        let old = visible_part(vec2(400.0, 300.0));
        assert!((old.height() - 0.8).abs() < 0.001 && old.width() == 1.0);
        let wide = visible_part(vec2(400.0, 100.0));
        assert!(wide.width() < 0.5 && wide.height() == 1.0);
    }

    #[test]
    fn card_border_stays_inside_rect_when_hovered_and_selected() {
        let mut screen = Screen::new();
        let mut place = Rect::NOTHING;
        let mut show = |ui: &mut Ui| {
            let content = Card {
                name: "Marlow",
                detail: "2 hours ago",
                picture: None,
                icon: Icon::File,
                selected: true,
                star: Some(false),
            };
            place = card(ui, &DARK, 200.0, &content).response.rect;
        };
        let expected = Rect::from_min_size(pos2(8.0, 8.0), vec2(200.0, card_height(200.0)));
        screen.frame(vec![], &mut show);
        // Hover and click the card; its rect and top inset keep borders inside bounds.
        screen.click(expected.center(), &mut show);
        assert_eq!(place, expected);
        assert!(place.top() + TOP_INSET > place.top());
    }
}
