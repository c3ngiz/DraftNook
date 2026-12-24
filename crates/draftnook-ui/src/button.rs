//! Buttons with text and buttons with an icon.

use egui::{Align2, Color32, Response, Role, Sense, Ui, Vec2, WidgetInfo, vec2};

use crate::fonts::{self, Icon};
use crate::paint;
use crate::tokens::{Theme, height, space};

/// Between the icon and the text of a button.
const ICON_GAP: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one action a dialog or screen is about.
    Primary,
    /// Every other action.
    Secondary,
    /// An action that is needed less often. It has no area until the pointer is over it.
    Quiet,
    /// An action that destroys something.
    Danger,
}

pub fn button(ui: &mut Ui, theme: &Theme, label: &str, kind: ButtonKind) -> Response {
    text_button(ui, theme, None, label, kind, height::CONTROL)
}

/// A higher button with an icon, for the actions of a whole screen.
pub fn large_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    label: &str,
    kind: ButtonKind,
) -> Response {
    text_button(ui, theme, Some(icon), label, kind, height::LARGE_BUTTON)
}

/// A button over the whole width, for a card. `fill` has to stand out from that card.
pub fn wide_button(ui: &mut Ui, theme: &Theme, icon: Icon, label: &str, fill: Color32) -> Response {
    let size = vec2(ui.available_width(), height::LARGE_BUTTON);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let fill = match response.is_pointer_button_down_on() {
        true => theme.border_subtle,
        false => fill,
    };
    paint::control(ui, theme, &response, fill);
    let font = fonts::medium(fonts::size::BODY);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary);
    let size = vec2(fonts::size::ICON + ICON_GAP + text.size().x, text.size().y);
    let content = Align2::CENTER_CENTER.align_size_within_rect(size, rect);
    let center = content.left_center() + vec2(fonts::size::ICON / 2.0, 0.0);
    paint::icon(ui, center, icon, fonts::size::ICON, theme.text_primary);
    let place = content.min + vec2(fonts::size::ICON + ICON_GAP, 0.0);
    ui.painter().galley(place, text, theme.text_primary);
    response
}

fn text_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Option<Icon>,
    label: &str,
    kind: ButtonKind,
    height: f32,
) -> Response {
    let text_color = match kind {
        ButtonKind::Primary => theme.text_on_accent,
        ButtonKind::Secondary => theme.text_primary,
        ButtonKind::Quiet => theme.text_muted,
        ButtonKind::Danger => theme.status_danger,
    };
    let font = match kind {
        ButtonKind::Primary => fonts::semibold(fonts::size::BODY),
        _ => fonts::medium(fonts::size::BODY),
    };
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color);

    let icon_width = icon.map_or(0.0, |_| fonts::size::ICON + ICON_GAP);
    let size = vec2(icon_width + text.size().x + 2.0 * space::M, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    let pressed = response.is_pointer_button_down_on();
    let fill = match kind {
        ButtonKind::Primary if response.hovered() && !pressed => theme.accent_hover,
        ButtonKind::Primary => theme.accent,
        _ if pressed => theme.border_subtle,
        ButtonKind::Quiet if !response.hovered() => Color32::TRANSPARENT,
        _ => theme.surface_field,
    };
    paint::control(ui, theme, &response, fill);
    let content = rect.shrink2(vec2(space::M, 0.0));
    if let Some(icon) = icon {
        let center = content.left_center() + vec2(fonts::size::ICON / 2.0, 0.0);
        paint::icon(ui, center, icon, fonts::size::ICON, text_color);
    }
    let position = Align2::RIGHT_CENTER.align_size_within_rect(text.size(), content);
    ui.painter().galley(position.min, text, text_color);
    response
}

/// A square button with an icon. `name` is required: it is the tooltip, and screen
/// readers say it. The tooltip also shows the keyboard shortcut if there is one.
pub fn icon_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    name: &str,
    shortcut: Option<&str>,
    selected: bool,
) -> Response {
    let look = selected.then(|| chosen(theme));
    square_button(ui, theme, icon, name, shortcut, look, height::CONTROL)
}

/// Like `icon_button`, in the larger size of the toolbar.
pub fn large_icon_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    name: &str,
    shortcut: Option<&str>,
    selected: bool,
) -> Response {
    let look = selected.then(|| chosen(theme));
    square_button(
        ui,
        theme,
        icon,
        name,
        shortcut,
        look,
        height::TOOLBAR_CONTROL,
    )
}

/// A tool in the toolbar. Only the one in use has the accent color.
pub fn tool_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    name: &str,
    shortcut: Option<&str>,
    selected: bool,
) -> Response {
    let look = selected.then_some(Look {
        fill: theme.accent,
        outline: Color32::TRANSPARENT,
        icon: theme.text_on_accent,
    });
    square_button(
        ui,
        theme,
        icon,
        name,
        shortcut,
        look,
        height::TOOLBAR_CONTROL,
    )
}

/// The colors of a square button.
struct Look {
    fill: Color32,
    outline: Color32,
    icon: Color32,
}

/// The areas differ only a little, so the outline shows what is chosen.
fn chosen(theme: &Theme) -> Look {
    Look {
        fill: theme.surface_selected,
        outline: theme.border_strong,
        icon: theme.text_primary,
    }
}

/// `chosen` has the colors of a selected button.
fn square_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    name: &str,
    shortcut: Option<&str>,
    chosen: Option<Look>,
    side: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen.is_some(), name));

    let (fill, icon_color) = if response.is_pointer_button_down_on() {
        (theme.border_subtle, theme.text_primary)
    } else if response.hovered() {
        (theme.surface_field, theme.text_primary)
    } else {
        (Color32::TRANSPARENT, theme.text_muted)
    };
    let look = chosen.unwrap_or(Look {
        fill,
        outline: paint::hover_outline(theme, response.hovered()),
        icon: icon_color,
    });
    paint::frame(ui, rect, look.fill, look.outline);
    paint::focus_ring(ui, theme, rect, &response);
    paint::icon(ui, rect.center(), icon, fonts::size::ICON, look.icon);

    response.on_hover_ui(|ui| {
        ui.horizontal(|ui| {
            ui.label(name);
            if let Some(shortcut) = shortcut {
                ui.weak(shortcut);
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn works_with_the_keyboard() {
        let mut screen = Screen::new();
        let mut clicks = 0;
        for key in [Key::Tab, Key::Space, Key::Enter] {
            screen.press(key, |ui| {
                if button(ui, &DARK, "Save", ButtonKind::Primary).clicked() {
                    clicks += 1;
                }
            });
        }
        assert_eq!(clicks, 2);
    }

    #[test]
    fn the_keyboard_scrolls_to_a_hidden_button() {
        let mut screen = Screen::new();
        let mut top = 0.0;
        let mut show = |ui: &mut Ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(1000.0);
                top = button(ui, &DARK, "Save", ButtonKind::Primary).rect.top();
            });
        };
        screen.press(Key::Tab, &mut show);
        for _ in 0..10 {
            screen.frame(vec![], &mut show);
        }
        assert!(top < 300.0, "the button is at {top}, below the screen");
    }

    #[test]
    fn disabled_buttons_ignore_clicks() {
        let mut screen = Screen::new();
        let mut clicked = false;
        let mut rect = egui::Rect::NOTHING;
        let mut show = |ui: &mut Ui| {
            ui.disable();
            let response = button(ui, &DARK, "Save", ButtonKind::Primary);
            rect = response.rect;
            clicked |= response.clicked();
        };
        screen.frame(vec![], &mut show);
        screen.click(egui::pos2(20.0, 20.0), &mut show);
        assert!(rect.contains(egui::pos2(20.0, 20.0)), "{rect:?}");
        assert!(!clicked);
    }
}
