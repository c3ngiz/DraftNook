//! Buttons with text and buttons with an icon.

use egui::{Align2, Color32, Response, Role, Sense, Ui, Vec2, WidgetInfo, vec2};

use crate::fonts::{self, Icon};
use crate::paint;
use crate::tokens::{Theme, height, radius, space};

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
    let hover = paint::hover_t(ui, &response);
    let press = paint::press_t(ui, &response);
    let lifted = paint::lerp_color(fill, theme.surface_selected, 0.35 * hover);
    let surface = paint::lerp_color(lifted, theme.border_subtle, press);
    let outline = paint::lerp_color(theme.border_subtle, theme.border_strong, hover);
    let visual = rect.translate(vec2(0.0, press));
    paint::drop_shadow(
        ui,
        visual,
        radius::CONTROL,
        1,
        4,
        theme
            .shadow_float
            .gamma_multiply((0.22 + 0.16 * hover - 0.2 * press).max(0.0)),
    );
    paint::frame(ui, visual, surface, outline);
    let sheen = if theme.is_dark { 0.08 } else { 0.50 };
    paint::top_sheen(ui, visual, radius::CONTROL, sheen * (1.0 - 0.6 * press));
    paint::focus_ring(ui, theme, rect, &response);
    let font = fonts::medium(fonts::size::BODY);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary);
    let size = vec2(fonts::size::ICON + ICON_GAP + text.size().x, text.size().y);
    let content = Align2::CENTER_CENTER.align_size_within_rect(size, visual);
    let center = content.left_center() + vec2(fonts::size::ICON / 2.0, 0.0);
    paint::icon(ui, center, icon, fonts::size::ICON, theme.text_primary);
    let place = content.min + vec2(fonts::size::ICON + ICON_GAP, 0.0);
    ui.painter().galley(place, text, theme.text_primary);
    paint::pointing(ui, response)
}

fn text_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Option<Icon>,
    label: &str,
    kind: ButtonKind,
    height: f32,
) -> Response {
    let font = match kind {
        ButtonKind::Primary => fonts::semibold(fonts::size::BODY),
        _ => fonts::medium(fonts::size::BODY),
    };
    let measure = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary);

    let icon_width = icon.map_or(0.0, |_| fonts::size::ICON + ICON_GAP);
    let size = vec2(icon_width + measure.size().x + 2.0 * space::M, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    let hover = paint::hover_t(ui, &response);
    let press = paint::press_t(ui, &response);
    let nudge = match kind {
        ButtonKind::Quiet => 0.75 * press,
        _ => press,
    };
    let visual = rect.translate(vec2(0.0, nudge));

    let text_color = match kind {
        ButtonKind::Primary => theme.text_on_accent,
        ButtonKind::Secondary => theme.text_primary,
        ButtonKind::Quiet => {
            paint::lerp_color(theme.text_muted, theme.text_primary, hover.max(press))
        }
        ButtonKind::Danger => theme.status_danger,
    };

    let (fill, outline, shadow_color, shadow_blur, sheen) = match kind {
        ButtonKind::Primary => {
            let hovered = paint::lerp_color(theme.accent, theme.accent_hover, hover);
            let pressed = paint::lerp_color(theme.accent, theme.text_on_accent, 0.14);
            let fill = paint::lerp_color(hovered, pressed, press);
            let outline = paint::lerp_color(
                theme.accent_hover.gamma_multiply(0.35),
                theme.accent_hover,
                hover * (1.0 - press),
            );
            let glow = if enabled {
                theme
                    .accent
                    .gamma_multiply((0.18 + 0.18 * hover - 0.14 * press).max(0.0))
            } else {
                Color32::TRANSPARENT
            };
            (fill, outline, glow, 10, 0.30 * (1.0 - 0.5 * press))
        }
        ButtonKind::Secondary => {
            let hovered =
                paint::lerp_color(theme.surface_field, theme.surface_selected, 0.42 * hover);
            let fill = paint::lerp_color(hovered, theme.border_subtle, press);
            let rest_outline = paint::lerp_color(theme.border_subtle, theme.border_strong, 0.35);
            let outline = paint::lerp_color(rest_outline, theme.border_strong, hover.max(press));
            let shadow = if enabled {
                theme
                    .shadow_float
                    .gamma_multiply((0.24 + 0.18 * hover - 0.22 * press).max(0.0))
            } else {
                Color32::TRANSPARENT
            };
            let base_sheen = if theme.is_dark { 0.08 } else { 0.55 };
            (fill, outline, shadow, 4, base_sheen * (1.0 - 0.6 * press))
        }
        ButtonKind::Quiet => {
            let hovered = paint::lerp_color(Color32::TRANSPARENT, theme.surface_field, hover);
            let fill = paint::lerp_color(hovered, theme.border_subtle, press);
            let outline =
                paint::lerp_color(Color32::TRANSPARENT, theme.border_subtle, hover.max(press));
            (fill, outline, Color32::TRANSPARENT, 0, 0.0)
        }
        ButtonKind::Danger => {
            let rest = theme
                .surface_field
                .blend(theme.status_danger.gamma_multiply(0.08));
            let over = theme
                .surface_field
                .blend(theme.status_danger.gamma_multiply(0.16));
            let down = theme
                .border_subtle
                .blend(theme.status_danger.gamma_multiply(0.22));
            let fill = paint::lerp_color(paint::lerp_color(rest, over, hover), down, press);
            let outline = paint::lerp_color(
                theme.status_danger.gamma_multiply(0.28),
                theme.status_danger.gamma_multiply(0.75),
                hover.max(press),
            );
            let shadow = if enabled {
                theme
                    .shadow_float
                    .gamma_multiply((0.18 + 0.14 * hover - 0.18 * press).max(0.0))
            } else {
                Color32::TRANSPARENT
            };
            (fill, outline, shadow, 4, 0.0)
        }
    };

    paint::drop_shadow(ui, visual, radius::CONTROL, 2, shadow_blur, shadow_color);
    paint::frame(ui, visual, fill, outline);
    if enabled {
        paint::top_sheen(ui, visual, radius::CONTROL, sheen);
    }
    paint::focus_ring(ui, theme, rect, &response);

    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color);
    let content = visual.shrink2(vec2(space::M, 0.0));
    if let Some(icon) = icon {
        let center = content.left_center() + vec2(fonts::size::ICON / 2.0, 0.0);
        paint::icon(ui, center, icon, fonts::size::ICON, text_color);
    }
    let position = Align2::RIGHT_CENTER.align_size_within_rect(text.size(), content);
    ui.painter().galley(position.min, text, text_color);
    paint::pointing(ui, response)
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

    let hover = paint::hover_t(ui, &response);
    let press = paint::press_t(ui, &response);
    let visual = rect.translate(vec2(0.0, 0.75 * press));

    let look = chosen.unwrap_or_else(|| {
        let hovered = paint::lerp_color(Color32::TRANSPARENT, theme.surface_field, hover);
        Look {
            fill: paint::lerp_color(hovered, theme.border_subtle, press),
            outline: paint::lerp_color(Color32::TRANSPARENT, theme.border_strong, hover.max(press)),
            icon: paint::lerp_color(theme.text_muted, theme.text_primary, hover.max(press)),
        }
    });
    paint::frame(ui, visual, look.fill, look.outline);
    paint::focus_ring(ui, theme, rect, &response);
    paint::icon(ui, visual.center(), icon, fonts::size::ICON, look.icon);

    paint::pointing(ui, response).on_hover_ui(|ui| {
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
