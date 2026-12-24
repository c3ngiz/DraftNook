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
    pub icon_color: Color32,
    /// 0 for rows that are not inside another one.
    pub depth: usize,
    /// `None` for rows that have nothing to open.
    pub open: Option<bool>,
    pub selected: bool,
    /// Whether a row below cuts this one.
    pub masked: bool,
    /// Shown in a weaker color, for example because the layer is hidden.
    pub muted: bool,
    /// Small buttons on the right.
    pub actions: &'a [RowAction<'a>],
}

pub struct RowAction<'a> {
    pub icon: Icon,
    pub name: &'a str,
    /// Visible even when the pointer is somewhere else. In a selected row, all are.
    pub active: bool,
}

pub struct TreeRowResponse {
    pub response: Response,
    /// Whether the small arrow was clicked.
    pub toggled: bool,
    /// The index of the action that was clicked.
    pub action: Option<usize>,
    /// The place of the name, for a field to change it.
    pub text: Rect,
}

pub fn tree_row(ui: &mut Ui, theme: &Theme, row: &TreeRow) -> TreeRowResponse {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, row.selected, row.name));
    let fill = if row.selected {
        theme.surface_selected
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
    let mut icon_left = left + INDENT;
    if row.masked {
        let size = vec2(INDENT, rect.height());
        let mark = Rect::from_min_size(pos2(icon_left, rect.top()), size);
        draw_icon(ui, mark, Icon::CornerLeftDown, theme.text_muted);
        icon_left = mark.right();
    }
    let icon = Rect::from_min_size(
        pos2(icon_left, rect.top()),
        vec2(fonts::size::ICON, rect.height()),
    );
    draw_icon(ui, icon, row.icon, row.icon_color);
    let mut action = None;
    let mut right = rect.right() - space::XS;
    let hovered = ui.rect_contains_pointer(rect);
    for (index, button) in row.actions.iter().enumerate().rev() {
        if !button.active && !hovered && !row.selected {
            continue;
        }
        let area = Rect::from_min_max(
            pos2(right - INDENT - space::XS, rect.top()),
            pos2(right, rect.bottom()),
        );
        right = area.left();
        // Without focus: the commands behind these buttons have shortcuts.
        let response = ui.interact(area, response.id.with(index), Sense::CLICK);
        response
            .widget_info(|| WidgetInfo::selected(Role::Button, true, button.active, button.name));
        let color = if response.hovered() {
            theme.text_primary
        } else {
            theme.text_muted
        };
        draw_icon(ui, area, button.icon, color);
        if response.on_hover_text(button.name).clicked() {
            action = Some(index);
        }
    }
    let text = Rect::from_min_max(
        pos2(icon.right() + space::S, rect.top()),
        pos2(right.max(icon.right() + space::S), rect.bottom()),
    );
    ui.painter()
        .with_clip_rect(text.intersect(ui.clip_rect()))
        .text(
            text.left_center(),
            Align2::LEFT_CENTER,
            // A name can come from a file or an agent, and there is only room for one line.
            row.name.replace('\n', " "),
            fonts::row(row.selected),
            if row.muted && !row.selected {
                theme.text_muted
            } else {
                theme.text_primary
            },
        );
    TreeRowResponse {
        response,
        toggled,
        action,
        text,
    }
}

fn draw_icon(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    paint::icon(ui, rect.center(), icon, fonts::size::ICON, color);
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
                    icon_color: DARK.text_muted,
                    depth: 1,
                    open: Some(open),
                    selected: false,
                    masked: false,
                    muted: false,
                    actions: &[],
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
