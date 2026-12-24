//! One choice from a few options that are all visible.

use egui::{Color32, Margin, Response, Role, Sense, Stroke, Ui, WidgetInfo, vec2};

use crate::fonts;
use crate::paint;
use crate::tokens::{Theme, height, radius, space};

/// Options next to each other in one field. Returns whether the value changed.
/// `None` means mixed, and no segment is selected.
pub fn segmented_control<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut Option<T>,
    options: &[(T, &str)],
) -> bool {
    egui::Frame::new()
        .fill(theme.surface_field)
        // The corners inside and outside have the same center.
        .corner_radius(radius::CONTROL + space::XXS as u8)
        .inner_margin(Margin::same(space::XXS as i8))
        .show(ui, |ui| {
            choose(ui, value, options, |ui, label, selected| {
                segment(ui, theme, label, selected)
            })
        })
        .inner
}

/// Switches between the parts of a panel. Returns whether the value changed.
pub fn tabs<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut chosen = Some(*value);
    let changed = choose(ui, &mut chosen, options, |ui, label, selected| {
        tab(ui, theme, label, selected)
    });
    *value = chosen.unwrap_or(*value);
    changed
}

fn tab(ui: &mut Ui, theme: &Theme, label: &str, selected: bool) -> Response {
    let font = fonts::semibold(fonts::size::BODY);
    let color = if selected {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let text = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2(text.size().x + 2.0 * space::S, height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let color = if response.hovered() {
        theme.text_primary
    } else {
        color
    };
    let position = rect.center() - text.size() / 2.0;
    ui.painter()
        .galley_with_override_text_color(position, text, color);
    if selected {
        let line = Stroke::new(2.0, theme.accent_line);
        ui.painter()
            .hline(rect.x_range().shrink(space::S), rect.bottom() - 1.0, line);
    }
    paint::focus_ring(ui, theme, rect, &response);
    response
}

fn segment(ui: &mut Ui, theme: &Theme, label: &str, selected: bool) -> Response {
    let color = if selected {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let font = fonts::regular(fonts::size::BODY);
    let text = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2(
        text.size().x + 2.0 * space::S,
        height::CONTROL - 2.0 * space::XXS,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if selected {
        theme.surface_selected
    } else {
        Color32::TRANSPARENT
    };
    // The outline of the selected segment makes the choice visible without color.
    let outline = paint::hover_outline(theme, selected || response.hovered());
    paint::frame(ui, rect, fill, outline);
    paint::focus_ring(ui, theme, rect, &response);
    let position = rect.center() - text.size() / 2.0;
    ui.painter().galley(position, text, color);
    response
}

/// Shows every option with `show` and stores the one that was clicked.
fn choose<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut Option<T>,
    options: &[(T, &str)],
    show: impl Fn(&mut Ui, &str, bool) -> Response,
) -> bool {
    let old = *value;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XXS;
        for (option, label) in options {
            let selected = old == Some(*option);
            let response = show(ui, label, selected);
            let enabled = ui.is_enabled();
            response
                .widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, label));
            if response.clicked() {
                *value = Some(*option);
            }
        }
    });
    *value != old
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn reports_only_real_changes() {
        for start in [Some('a'), None] {
            let mut value = start;
            let mut changes = 0;
            let mut show = |ui: &mut Ui| {
                let options = [('a', "Left"), ('b', "Right")];
                changes += u32::from(segmented_control(ui, &DARK, &mut value, &options));
            };
            let mut screen = Screen::new();
            for key in [Key::Tab, Key::ArrowRight, Key::Space, Key::Space] {
                screen.press(key, &mut show);
            }
            assert_eq!((value, changes), (Some('b'), 1));
        }
    }
}
