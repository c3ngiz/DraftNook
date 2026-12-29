//! One choice from a few options that are all visible.

use egui::{Color32, Margin, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::fonts::{self, Icon};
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
    in_field(ui, theme, |ui| {
        choose(ui, value, options, |ui, label, selected| {
            segment(ui, theme, label, selected)
        })
    })
}

/// Like `segmented_control`, but with icons. The names are tooltips, and screen readers
/// say them.
pub fn icon_segments<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut T,
    options: &[(T, (Icon, &str))],
) -> bool {
    let mut chosen = Some(*value);
    let changed = in_field(ui, theme, |ui| {
        choose(ui, &mut chosen, options, |ui, (icon, name), selected| {
            icon_segment(ui, theme, *icon, selected).on_hover_text(*name)
        })
    });
    *value = chosen.unwrap_or(*value);
    changed
}

/// The common background of all segments.
fn in_field(ui: &mut Ui, theme: &Theme, show: impl FnOnce(&mut Ui) -> bool) -> bool {
    egui::Frame::new()
        .fill(theme.surface_field)
        .stroke(egui::Stroke::new(1.0, theme.border_subtle))
        // The corners inside and outside have the same center.
        .corner_radius(radius::CONTROL + space::XXS as u8)
        .inner_margin(Margin::same(space::XXS as i8))
        .show(ui, show)
        .inner
}

/// What a screen reader says for an option.
trait Named {
    fn name(&self) -> &str;
}

impl Named for &str {
    fn name(&self) -> &str {
        self
    }
}

impl Named for (Icon, &str) {
    fn name(&self) -> &str {
        self.1
    }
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
    let font = if selected {
        fonts::semibold(fonts::size::BODY)
    } else {
        fonts::medium(fonts::size::BODY)
    };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary);
    let size = vec2(text.size().x + 2.0 * space::M, height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = paint::hover_t(ui, &response);
    let active = ui
        .ctx()
        .animate_bool_responsive(response.id.with("selected"), selected);
    if !selected && hover > 0.01 {
        let pill = rect.shrink2(vec2(1.0, 2.0));
        paint::frame(
            ui,
            pill,
            theme.surface_field.gamma_multiply(0.65 * hover),
            Color32::TRANSPARENT,
        );
    }
    let color = paint::lerp_color(theme.text_muted, theme.text_primary, active.max(hover));
    let position = rect.center() - text.size() / 2.0;
    ui.painter()
        .galley_with_override_text_color(position, text, color);
    if active > 0.01 {
        let full = rect.width() - 2.0 * space::S;
        let half = (full * active) / 2.0;
        let bar = Rect::from_min_max(
            pos2(rect.center().x - half, rect.bottom() - 2.5),
            pos2(rect.center().x + half, rect.bottom()),
        );
        ui.painter()
            .rect_filled(bar, 1.5, theme.accent_line.gamma_multiply(active));
    }
    paint::focus_ring(ui, theme, rect, &response);
    paint::pointing(ui, response)
}

fn segment(ui: &mut Ui, theme: &Theme, label: &str, selected: bool) -> Response {
    let color = if selected {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let font = fonts::medium(fonts::size::BODY);
    let text = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let response = segment_area(ui, theme, text.size().x + 2.0 * space::S, selected);
    let position = response.rect.center() - text.size() / 2.0;
    ui.painter().galley(position, text, color);
    response
}

fn icon_segment(ui: &mut Ui, theme: &Theme, icon: Icon, selected: bool) -> Response {
    let color = if selected {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let response = segment_area(ui, theme, height::CONTROL, selected);
    paint::icon(ui, response.rect.center(), icon, fonts::size::ICON, color);
    response
}

fn segment_area(ui: &mut Ui, theme: &Theme, width: f32, selected: bool) -> Response {
    let size = vec2(width, height::CONTROL - 2.0 * space::XXS);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = paint::hover_t(ui, &response);
    let fill = if selected {
        theme.surface_selected
    } else {
        theme.surface_selected.gamma_multiply(0.35 * hover)
    };
    // The outline of the selected segment makes the choice visible without color.
    let outline = if selected {
        theme.border_strong
    } else {
        paint::lerp_color(Color32::TRANSPARENT, theme.border_strong, hover)
    };
    paint::frame(ui, rect, fill, outline);
    paint::focus_ring(ui, theme, rect, &response);
    paint::pointing(ui, response)
}

/// Shows every option with `show` and stores the one that was clicked.
fn choose<T: PartialEq + Copy, L: Named>(
    ui: &mut Ui,
    value: &mut Option<T>,
    options: &[(T, L)],
    show: impl Fn(&mut Ui, &L, bool) -> Response,
) -> bool {
    let old = *value;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XXS;
        for (option, label) in options {
            let selected = old == Some(*option);
            let response = show(ui, label, selected);
            let enabled = ui.is_enabled();
            response.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, enabled, selected, label.name())
            });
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
