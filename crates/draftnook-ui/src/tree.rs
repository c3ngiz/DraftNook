//! One row of a tree, for layers and later for files.

use egui::{Align2, Color32, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::fonts::{self, Icon};
use crate::paint;
use crate::tokens::{Theme, height, space};

/// How much further right each level starts.
pub const INDENT: f32 = 16.0;

pub struct TreeRow<'a> {
    pub name: &'a str,
    pub icon: Icon,
    /// 0 for rows that are not inside another one.
    pub depth: usize,
    /// `None` for rows that have nothing to open.
    pub open: Option<bool>,
    pub selected: bool,
}

pub struct TreeRowResponse {
    pub response: Response,
    /// Whether the small arrow was clicked.
    pub toggled: bool,
}

pub fn tree_row(ui: &mut Ui, theme: &Theme, row: &TreeRow) -> TreeRowResponse {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, row.selected, row.name));
    let fill = if row.selected {
        theme.accent.gamma_multiply(0.25)
    } else if response.hovered() {
        theme.surface_field
    } else {
        Color32::TRANSPARENT
    };
    paint::frame(ui, rect, fill, Color32::TRANSPARENT);
    paint::focus_ring(ui, theme, rect.shrink(3.0), &response);

    let left = rect.left() + row.depth as f32 * INDENT;
    let mut toggled = false;
    if let Some(open) = row.open {
        let arrow = Rect::from_min_size(pos2(left, rect.top()), vec2(INDENT, rect.height()));
        let icon = if open {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        draw_icon(ui, arrow, icon, theme.text_muted);
        // Without focus, because the arrow keys can open the row itself.
        let arrow = ui.interact(arrow, response.id.with("arrow"), Sense::CLICK);
        let key = if open {
            egui::Key::ArrowLeft
        } else {
            egui::Key::ArrowRight
        };
        toggled =
            arrow.clicked() || (response.has_focus() && ui.input(|input| input.key_pressed(key)));
    }
    let icon = Rect::from_min_size(
        pos2(left + INDENT, rect.top()),
        vec2(fonts::size::ICON, rect.height()),
    );
    draw_icon(ui, icon, row.icon, theme.text_muted);
    let text = Rect::from_min_max(pos2(icon.right() + space::S, rect.top()), rect.max);
    ui.painter()
        .with_clip_rect(text.intersect(ui.clip_rect()))
        .text(
            text.left_center(),
            Align2::LEFT_CENTER,
            row.name,
            fonts::regular(fonts::size::BODY),
            theme.text_primary,
        );
    TreeRowResponse { response, toggled }
}

fn draw_icon(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        char::from(icon),
        fonts::icon_font(fonts::size::BODY),
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn the_keyboard_selects_and_opens() {
        let mut clicked = 0;
        let mut open = false;
        let mut screen = Screen::new();
        for key in [Key::Tab, Key::Enter, Key::ArrowRight] {
            screen.press(key, |ui| {
                let row = TreeRow {
                    name: "Card",
                    icon: Icon::Frame,
                    depth: 1,
                    open: Some(open),
                    selected: false,
                };
                let result = tree_row(ui, &DARK, &row);
                clicked += usize::from(result.response.clicked());
                open ^= result.toggled;
            });
        }
        assert_eq!(clicked, 1);
        assert!(open);
    }
}
