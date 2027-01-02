//! The list that dropdowns and menus open.

use egui::{
    Align2, Color32, FontId, Key, Popup, PopupCloseBehavior, Rect, Response, Role, ScrollArea,
    Sense, Ui, WidgetInfo, vec2,
};

use crate::fonts::{self, Icon};
use crate::paint;
use crate::tokens::{Theme, height, space};

/// Opens below `button` when it is clicked. `row` draws the row with the given index.
/// Returns the index that was chosen in this frame.
pub(crate) fn popup(
    ui: &Ui,
    button: &Response,
    width: f32,
    rows: usize,
    first_focus: usize,
    row: impl Fn(&mut Ui, usize) -> Response,
) -> Option<usize> {
    below_button(
        ui,
        button,
        Popup::menu(button)
            .width(width)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside),
        |ui, is_new| {
            scrollable(ui, is_new, |ui| {
                let mut chosen = None;
                for index in 0..rows {
                    let response = row(ui, index);
                    // egui moves through the list with the arrow keys once a row has focus.
                    if is_new && index == first_focus {
                        response.request_focus();
                    }
                    if response.clicked() {
                        chosen = Some(index);
                    }
                }
                chosen
            })
        },
    )
}

/// Let the popup use the full viewport even if egui remembered a smaller
/// size from a previous opening. Short menus shrink to their natural height.
pub(crate) fn scrollable<T>(ui: &mut Ui, is_new: bool, rows: impl FnOnce(&mut Ui) -> T) -> T {
    let margin = egui::Frame::popup(ui.style()).total_margin().sum().y;
    let height = (ui.ctx().content_rect().height() - margin - 2.0 * space::XS).max(1.0);
    ui.set_max_height(height);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut scroll = ScrollArea::vertical()
        .auto_shrink([false, true])
        .min_scrolled_height(0.0);
    if is_new {
        scroll = scroll.vertical_scroll_offset(0.0);
    }
    scroll.show(ui, rows).inner
}

/// Shows `popup` and closes it once something was chosen. Then the focus goes back to the
/// button. `content` gets whether the popup is new in this frame.
pub(crate) fn below_button<T>(
    ui: &Ui,
    button: &Response,
    popup: Popup,
    content: impl FnOnce(&mut Ui, bool) -> Option<T>,
) -> Option<T> {
    let was_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(button));
    let chosen = open(ui, button, popup, content);
    let escaped = was_open && ui.input(|input| input.key_pressed(Key::Escape));
    if chosen.is_some() || escaped {
        button.request_focus();
    }
    chosen
}

/// Like `below_button`, but leaves the focus alone.
pub(crate) fn open<T>(
    ui: &Ui,
    button: &Response,
    popup: Popup,
    content: impl FnOnce(&mut Ui, bool) -> Option<T>,
) -> Option<T> {
    let was_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(button));
    let shown = popup.gap(space::XS).show(|ui| {
        let chosen = content(ui, !was_open);
        if chosen.is_some() {
            ui.close();
        }
        chosen
    });
    shown.and_then(|shown| shown.inner)
}

/// A dropdown or the button of a menu, before it opens. Screen readers say the name and
/// the label.
pub(crate) fn closed(
    ui: &mut Ui,
    theme: &Theme,
    role: Role,
    width: f32,
    name: &str,
    (label, color): (&str, Color32),
) -> Response {
    let size = vec2(width, height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(role, enabled, format!("{name}: {label}")));
    paint::control(ui, theme, &response, theme.surface_field);
    let area = rect.shrink2(vec2(space::S, 0.0));
    draw_text(ui, area, label, color);
    draw_icon(ui, area, Icon::ChevronDown, theme.text_muted);
    response
}

/// A field that shows what is chosen and opens a list below it. The caller draws that list
/// and remembers whether it is open.
pub fn disclosure(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    name: &str,
    (label, detail): (&str, &str),
    is_open: bool,
) -> Response {
    let size = vec2(ui.available_width(), height::LARGE_BUTTON);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let text = format!("{name}: {label}, {detail}");
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, is_open, &text));
    paint::control(ui, theme, &response, theme.surface_field);
    let mut area = rect.shrink2(vec2(space::S, 0.0));
    let center = area.left_center() + vec2(fonts::size::ICON / 2.0, 0.0);
    paint::icon(ui, center, icon, fonts::size::ICON, theme.text_muted);
    let arrow = match is_open {
        true => Icon::ChevronUp,
        false => Icon::ChevronDown,
    };
    draw_icon(ui, area, arrow, theme.text_muted);
    area.min.x += fonts::size::ICON + space::S;
    area.max.x -= fonts::size::ICON + space::S;
    let detail = ui.painter().text(
        area.right_center(),
        Align2::RIGHT_CENTER,
        detail,
        fonts::regular(fonts::size::BODY),
        theme.text_muted,
    );
    area.max.x = (detail.left() - space::S).max(area.left());
    draw_with_font(ui, area, label, fonts::row(true), theme.text_primary);
    response
}

/// Draws a row with its label, and returns the area for more content.
pub(crate) fn row(
    ui: &mut Ui,
    theme: &Theme,
    role: Role,
    label: &str,
    selected: bool,
) -> (Rect, Response) {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(role, true, selected, label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    marked(ui, theme, rect, response.hovered());
    paint::ring(ui, theme, rect.shrink(3.0), response.has_focus());
    let area = rect.shrink2(vec2(space::S, 0.0));
    draw_text(ui, area, label, theme.text_primary);
    (area, response)
}

/// A row of a table that can be selected. The name is on the left, and `columns` with
/// their widths are on the right. Also returns the place of the name.
pub fn table_row(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    columns: &[(&str, f32)],
    selected: bool,
) -> (Response, Rect) {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, name));
    background(ui, theme, rect, response.hovered(), selected);
    paint::ring(ui, theme, rect.shrink(3.0), response.has_focus());
    let mut area = rect.shrink2(vec2(space::S, 0.0));
    // Muted text would be too weak on the color of a selected row.
    let color = match selected {
        true => theme.text_primary,
        false => theme.text_muted,
    };
    for (text, width) in columns.iter().rev() {
        let left = area.right() - width;
        draw_text_in(ui, area.with_min_x(left), text, color);
        area.max.x = left - space::S;
    }
    draw_with_font(ui, area, name, fonts::row(selected), theme.text_primary);
    (response, area)
}

/// The background of a row in a panel.
pub(crate) fn background(ui: &Ui, theme: &Theme, rect: Rect, hovered: bool, selected: bool) {
    if selected {
        paint::frame(ui, rect, theme.surface_selected, Color32::TRANSPARENT);
    } else if hovered {
        paint::frame(ui, rect, theme.surface_field, Color32::TRANSPARENT);
    }
}

/// The background of the row below the pointer in a list that floats. It is a little weaker
/// than a selected row, so that muted text is readable on it.
pub(crate) fn marked(ui: &Ui, theme: &Theme, rect: Rect, is_marked: bool) {
    if is_marked {
        paint::frame(ui, rect, theme.border_subtle, Color32::TRANSPARENT);
    }
}

/// Draws a label on the left and cuts it off before the icon on the right.
pub(crate) fn draw_text(ui: &Ui, area: Rect, text: &str, color: Color32) {
    let mut visible = area;
    visible.max.x -= fonts::size::ICON + space::XS;
    draw_text_in(ui, visible, text, color);
}

/// Draws a label on the left and cuts it off at the end of the area.
pub(crate) fn draw_text_in(ui: &Ui, area: Rect, text: &str, color: Color32) {
    draw_with_font(ui, area, text, fonts::regular(fonts::size::BODY), color);
}

pub fn draw_with_font(ui: &Ui, area: Rect, text: &str, font: FontId, color: Color32) {
    if area.width() <= 1.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap.max_width = area.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let pos = egui::pos2(area.left(), area.center().y - galley.size().y / 2.0);
    ui.painter()
        .with_clip_rect(area.intersect(ui.clip_rect()))
        .galley(pos, galley, color);
}

/// The width that `row` needs in a popup to show all of this text.
pub(crate) fn text_width(ui: &Ui, text: &str) -> f32 {
    let font = fonts::regular(fonts::size::BODY);
    let text = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    text.size().x + fonts::size::ICON + space::XS + 4.0 * space::S
}

pub(crate) fn draw_icon(ui: &Ui, area: Rect, icon: Icon, color: Color32) {
    ui.painter().text(
        area.right_center(),
        Align2::RIGHT_CENTER,
        char::from(icon),
        fonts::icon_font(fonts::size::ICON),
        color,
    );
}
