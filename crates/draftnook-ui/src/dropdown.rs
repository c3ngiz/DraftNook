//! A dropdown: one choice from a list that opens on demand.

use egui::{Role, Ui};

use crate::fonts::Icon;
use crate::list;
use crate::tokens::Theme;

/// Shows the chosen option and opens a list of all of them. Returns whether the value
/// changed. `None` is shown as "Mixed". `name` is what screen readers say.
pub fn dropdown<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut Option<T>,
    options: &[(T, &str)],
) -> bool {
    let selected = options
        .iter()
        .position(|(option, _)| Some(*option) == *value);
    let label = match selected {
        Some(index) => (options[index].1, theme.text_primary),
        None => ("Mixed", theme.text_muted),
    };

    let width = ui.available_width();
    let response = list::closed(ui, theme, Role::ComboBox, width, name, label);

    // The list can be wider than a narrow button.
    let widest = options.iter().map(|(_, label)| list::text_width(ui, label));
    let widest = widest.fold(0.0, f32::max);
    let first_focus = selected.unwrap_or(0);
    let count = options.len();
    let chosen = list::popup(
        ui,
        &response,
        width.max(widest),
        count,
        first_focus,
        |ui, index| {
            let is_selected = selected == Some(index);
            let label = options[index].1;
            let (area, response) = list::row(ui, theme, Role::ListBoxOption, label, is_selected);
            if is_selected {
                list::draw_icon(ui, area, Icon::Check, theme.accent_line);
            }
            response
        },
    );
    match chosen {
        Some(index) if chosen != selected => {
            *value = Some(options[index].0);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::{Key, pos2};

    const OPTIONS: [(u8, &str); 3] = [(1, "One"), (2, "Two"), (3, "Three")];

    /// Presses the keys, and returns the value and how often it changed.
    fn press(start: Option<u8>, keys: &[Key]) -> (Option<u8>, u32) {
        let mut value = start;
        let mut changes = 0;
        let mut show = |ui: &mut Ui| {
            changes += u32::from(dropdown(ui, &DARK, "Number", &mut value, &OPTIONS));
        };
        let mut screen = Screen::new();
        for key in keys {
            screen.press(*key, &mut show);
        }
        (value, changes)
    }

    #[test]
    fn works_with_the_keyboard() {
        use Key::{ArrowDown, ArrowUp, Enter, Escape, Tab};
        assert_eq!(
            press(Some(2), &[Tab, Enter, ArrowDown, Enter]),
            (Some(3), 1)
        );
        assert_eq!(press(Some(2), &[Tab, Enter, ArrowUp, Enter]), (Some(1), 1));
        assert_eq!(press(Some(2), &[Tab, Enter, Enter]), (Some(2), 0));
        assert_eq!(press(None, &[Tab, Enter, Enter]), (Some(1), 1));
        assert_eq!(
            press(Some(2), &[Tab, Enter, ArrowDown, Escape]),
            (Some(2), 0)
        );
        // After Esc the dropdown has the focus again, so Enter opens it.
        let again = [Tab, Enter, Escape, Enter, ArrowDown, Enter];
        assert_eq!(press(Some(2), &again), (Some(3), 1));
    }

    #[test]
    fn works_with_the_mouse() {
        let mut value = Some(2);
        let mut show = |ui: &mut Ui| {
            dropdown(ui, &DARK, "Number", &mut value, &OPTIONS);
        };
        let mut screen = Screen::new();
        screen.click(pos2(100.0, 20.0), &mut show);
        screen.frame(vec![], &mut show);
        screen.click(pos2(100.0, 60.0), &mut show);
        assert_eq!(value, Some(1));
    }
}
