//! One row of a tree, for layers and later for files.

use egui::{Color32, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, height, space};
use crate::{list, paint};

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
    /// Highlighted because the matching layer is hovered on the canvas.
    pub canvas_hovered: bool,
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
    list::background(ui, theme, rect, response.hovered(), row.selected);
    if row.canvas_hovered && !row.selected && !response.hovered() {
        ui.painter().rect_filled(
            rect,
            crate::tokens::radius::CONTROL,
            theme.surface_field.gamma_multiply(0.65),
        );
        let bar = Rect::from_min_size(
            rect.left_top() + vec2(0.0, 4.0),
            vec2(2.0, rect.height() - 8.0),
        );
        ui.painter().rect_filled(bar, 1.0, theme.canvas_selection);
    }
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
    // A name can come from a file or an agent, and there is only room for one line.
    let name = row.name.replace('\n', " ");
    let color = match row.muted && !row.selected {
        true => theme.text_muted,
        false => theme.text_primary,
    };
    list::draw_with_font(ui, text, &name, fonts::row(row.selected), color);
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
                    canvas_hovered: false,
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
