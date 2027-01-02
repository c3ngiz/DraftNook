//! A button that opens a list of actions.

use egui::containers::menu::SubMenu;
use egui::{
    Align2, Color32, Popup, PopupCloseBehavior, Response, Role, Sense, Separator, SetOpenCommand,
    Ui, Vec2, WidgetInfo, vec2,
};

use crate::fonts::{self, Icon};
use crate::tokens::{Theme, height, space};
use crate::{list, paint};

/// Room for the longest command.
const MENU_WIDTH: f32 = 256.0;
pub const ARROW_WIDTH: f32 = 20.0;

pub struct MenuItem<'a, T> {
    pub action: T,
    pub label: &'a str,
    /// Shown on the right. The menu only shows it and does not react to the keys.
    pub shortcut: &'a str,
    /// Items that are not possible now are pale, but stay in their place.
    pub enabled: bool,
}

/// Returns the action that was chosen. `name` is what screen readers say in addition
/// to the visible `label`.
pub fn menu_button<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    label: &str,
    items: &[MenuItem<T>],
) -> Option<T> {
    let font = fonts::regular(fonts::size::BODY);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary)
        .size()
        .x;
    let width = space::S + text_width + space::XS + fonts::size::ICON + space::S;
    let width = width.min(ui.available_width());
    let label = (label, theme.text_primary);
    let response = list::closed(ui, theme, Role::Button, width, name, label);
    open(ui, theme, &response, items)
}

/// Like `menu_button`, for the title of a panel: larger, and without an area.
pub fn title_menu<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    label: &str,
    items: &[MenuItem<T>],
) -> Option<T> {
    let font = fonts::semibold(fonts::size::TITLE);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary);
    let width = text.size().x + space::XS + fonts::size::ICON + 2.0 * space::S;
    let size = vec2(width.min(ui.available_width()), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, format!("{name}: {label}")));
    paint::control(ui, theme, &response, Color32::TRANSPARENT);
    let mut area = rect.shrink2(vec2(space::S, 0.0));
    list::draw_icon(ui, area, Icon::ChevronDown, theme.text_muted);
    area.max.x -= fonts::size::ICON + space::XS;
    list::draw_with_font(ui, area, label, font, theme.text_primary);
    open(ui, theme, &response, items)
}

/// A button with only an icon that opens a menu, for example an arrow next to another button.
pub fn icon_menu<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    name: &str,
    size: Vec2,
    items: &[MenuItem<T>],
) -> Option<T> {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    paint::control(ui, theme, &response, Color32::TRANSPARENT);
    let (size, color) = match icon {
        Icon::ChevronDown => (fonts::size::BODY, theme.text_muted),
        _ => (fonts::size::ICON, theme.text_primary),
    };
    paint::icon(ui, rect.center(), icon, size, color);
    open(ui, theme, &response, items)
}

fn open<T: Copy>(ui: &Ui, theme: &Theme, button: &Response, items: &[MenuItem<T>]) -> Option<T> {
    below_button(ui, button, |ui, is_new| rows(ui, theme, items, is_new))
}

/// Leaves the focus alone, so that the arrow keys move the layers again afterwards.
/// Opens at the pointer when `is_clicked` is true. Between the sections are lines. They are
/// only created while the menu is open.
pub fn context_menu<'a, T: Copy>(
    ui: &Ui,
    theme: &Theme,
    response: &Response,
    is_clicked: bool,
    sections: impl FnOnce() -> Vec<Vec<MenuItem<'a, T>>>,
) -> Option<T> {
    let command = is_clicked.then_some(SetOpenCommand::Bool(true));
    let menu = Popup::menu(response)
        .open_memory(command)
        .at_pointer_fixed()
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(MENU_WIDTH);
    list::open(ui, response, menu, |ui, is_new| {
        list::scrollable(ui, is_new, |ui| {
            all_sections(ui, theme, &sections(), is_new)
        })
    })
}

/// A menu of menus, below `button`. Each of them opens beside its name. `sections` creates
/// what is in it.
pub fn main_menu<'a, S, T: Copy>(
    ui: &Ui,
    theme: &Theme,
    button: &Response,
    menus: &[(&str, S)],
    sections: impl Fn(&S) -> Vec<Vec<MenuItem<'a, T>>>,
) -> Option<T> {
    below_button(ui, button, |ui, is_new| {
        let mut chosen = None;
        for (index, (name, menu)) in menus.iter().enumerate() {
            let (area, response) = list::row(ui, theme, Role::MenuItem, name, false);
            list::draw_icon(ui, area, Icon::ChevronRight, theme.text_muted);
            if is_new && index == 0 {
                response.request_focus();
            }
            let shown = SubMenu::new().show(ui, &response, |ui| {
                ui.set_width(MENU_WIDTH);
                // egui itself moves the focus into it.
                list::scrollable(ui, ui.is_sizing_pass(), |ui| {
                    all_sections(ui, theme, &sections(menu), false)
                })
            });
            chosen = chosen.or(shown.and_then(|shown| shown.inner));
        }
        chosen
    })
}

/// Gives the focus back to the button when the menu closes.
fn below_button<T>(
    ui: &Ui,
    button: &Response,
    content: impl FnOnce(&mut Ui, bool) -> Option<T>,
) -> Option<T> {
    let menu = Popup::menu(button)
        .width(MENU_WIDTH)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    list::below_button(ui, button, menu, |ui, is_new| {
        list::scrollable(ui, is_new, |ui| content(ui, is_new))
    })
}

fn all_sections<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    sections: &[Vec<MenuItem<T>>],
    is_new: bool,
) -> Option<T> {
    let mut chosen = None;
    for (index, items) in sections.iter().enumerate() {
        if index > 0 {
            ui.add(Separator::default().spacing(space::S));
        }
        chosen = chosen.or(rows(ui, theme, items, is_new && index == 0));
    }
    chosen
}

fn rows<T: Copy>(
    ui: &mut Ui,
    theme: &Theme,
    items: &[MenuItem<T>],
    mut take_focus: bool,
) -> Option<T> {
    let mut chosen = None;
    for item in items {
        ui.add_enabled_ui(item.enabled, |ui| {
            let (area, response) = list::row(ui, theme, Role::MenuItem, item.label, false);
            ui.painter().text(
                area.right_center(),
                Align2::RIGHT_CENTER,
                item.shortcut,
                fonts::regular(fonts::size::LABEL),
                theme.text_muted,
            );
            // egui moves through the menu with the arrow keys once a row has focus.
            if take_focus && item.enabled {
                response.request_focus();
                take_focus = false;
            }
            if response.clicked() {
                chosen = Some(item.action);
            }
        });
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Key;

    #[test]
    fn context_menu_scrolls_to_the_last_command_on_a_short_screen() {
        use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, pos2};
        use std::cell::Cell;

        let mut screen = Screen::new();
        let bounds = Cell::new(egui::Rect::NOTHING);
        let mut chosen = vec![];
        let mut show = |ui: &mut Ui| {
            let response = ui.allocate_response(ui.available_size(), Sense::click());
            let sections = || {
                let items = (0..30).map(|action| MenuItem {
                    action,
                    label: if action == 29 {
                        "Use as mask"
                    } else {
                        "Action"
                    },
                    shortcut: "",
                    enabled: true,
                });
                vec![items.collect()]
            };
            chosen.extend(context_menu(
                ui,
                &DARK,
                &response,
                response.clicked(),
                sections,
            ));
            let id = Popup::default_response_id(&response);
            if let Some(rect) = ui.memory(|m| m.area_rect(id)) {
                bounds.set(rect);
            }
        };
        screen.click(pos2(40., 275.), &mut show);
        for _ in 0..3 {
            screen.frame(vec![], &mut show);
        }
        let menu = bounds.get();
        assert!(
            menu.top() >= 0. && menu.bottom() <= 300. && menu.height() > 200.,
            "{menu:?}"
        );
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., -1200.),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        screen.frame(vec![Event::PointerMoved(menu.center()), wheel], &mut show);
        for _ in 0..10 {
            screen.frame(vec![], &mut show);
        }
        screen.click(menu.center_bottom() - vec2(0., 20.), &mut show);
        assert_eq!(chosen, [29]);
    }

    #[test]
    fn returns_the_chosen_action_once() {
        let mut chosen = vec![];
        let mut screen = Screen::new();
        for key in [Key::Tab, Key::Enter, Key::ArrowDown, Key::Enter] {
            screen.press(key, |ui| {
                let item = |action, label| MenuItem {
                    action,
                    label,
                    shortcut: "",
                    enabled: true,
                };
                let items = [item('a', "First"), item('b', "Second")];
                chosen.extend(menu_button(ui, &DARK, "Zoom", "100%", &items));
            });
        }
        assert_eq!(chosen, ['b']);
    }
}
