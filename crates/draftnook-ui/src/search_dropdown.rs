//! A dropdown for long lists, with a field to search in them.

use egui::{
    Id, Key, Modifiers, Popup, PopupCloseBehavior, Rect, Role, ScrollArea, Sense, Ui, WidgetInfo,
    vec2,
};

use crate::fonts::{self, Icon};
use crate::text_field::search_field;
use crate::tokens::{Theme, height, space};
use crate::{list, paint};

const WIDTH: f32 = 240.0;
const VISIBLE_ROWS: usize = 9;

/// What is remembered while the list is open.
#[derive(Clone, Default)]
struct State {
    query: String,
    /// The row that Enter chooses, counted among the rows that match.
    marked: usize,
}

/// Returns the index of the option that was chosen. `current` is the one from before,
/// and `label` is shown in the closed dropdown. `draw` paints an option into its row.
/// It is only called for rows that are visible, so there can be thousands.
pub fn search_dropdown(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    label: &str,
    options: &[&str],
    current: Option<usize>,
    mut draw: impl FnMut(&mut Ui, Rect, usize),
) -> Option<usize> {
    let size = vec2(ui.available_width(), height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, format!("{name}: {label}")));
    paint::control(ui, theme, &response, theme.surface_field);
    let area = rect.shrink2(vec2(space::S, 0.0));
    list::draw_text(ui, area, label, theme.text_primary);
    list::draw_icon(ui, area, Icon::ChevronDown, theme.text_muted);

    let was_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let id = response.id.with("search");
    let popup = Popup::menu(&response)
        .width(WIDTH)
        .gap(space::XS)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let shown = popup.show(|ui| {
        let list = SearchList {
            id,
            hint: "Search",
            empty: "Nothing found",
            options,
            current,
            is_new: !was_open,
        };
        let matches = |query: &str| {
            let query = query.to_lowercase();
            let is_match = |index: &usize| options[*index].to_lowercase().contains(&query);
            (0..options.len()).filter(is_match).collect()
        };
        let chosen = list.show(ui, theme, matches, &mut draw);
        if chosen.is_some() {
            ui.close();
        }
        chosen
    });
    let chosen = shown.and_then(|shown| shown.inner);
    let escaped = was_open && ui.input(|input| input.key_pressed(Key::Escape));
    if chosen.is_some() || escaped {
        response.request_focus();
    }
    chosen
}

/// A field, and below it the options that match what is typed there.
pub(crate) struct SearchList<'a> {
    pub id: Id,
    pub hint: &'a str,
    /// Shown if nothing matches.
    pub empty: &'a str,
    pub options: &'a [&'a str],
    pub current: Option<usize>,
    /// True in the first frame.
    pub is_new: bool,
}

impl SearchList<'_> {
    /// `matches` returns the indexes of the options for a text, the best one first.
    pub fn show(
        self,
        ui: &mut Ui,
        theme: &Theme,
        matches: impl Fn(&str) -> Vec<usize>,
        mut draw: impl FnMut(&mut Ui, Rect, usize),
    ) -> Option<usize> {
        let Self {
            id,
            hint,
            empty,
            options,
            current,
            is_new,
        } = self;
        let mut state: State = ui
            .data(|data| data.get_temp(id))
            .filter(|_| !is_new)
            .unwrap_or_default();
        let pressed =
            |ui: &mut Ui, key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let down = pressed(ui, Key::ArrowDown);
        let up = pressed(ui, Key::ArrowUp);
        // The key that opened the list must not choose something, too.
        let enter = pressed(ui, Key::Enter) && !is_new;

        let before = state.query.clone();
        let field = search_field(ui, theme, hint, &mut state.query);
        if is_new {
            field.request_focus();
        }
        let matches = matches(&state.query);
        if is_new {
            let place = matches.iter().position(|index| Some(*index) == current);
            state.marked = place.unwrap_or(0);
        }
        if state.query != before {
            state.marked = 0;
        }
        let last = matches.len().saturating_sub(1);
        if down {
            state.marked += 1;
        }
        if up {
            state.marked = state.marked.saturating_sub(1);
        }
        state.marked = state.marked.min(last);

        let mut chosen = matches.get(state.marked).copied().filter(|_| enter);
        if matches.is_empty() {
            ui.label(empty);
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut scroll = ScrollArea::vertical().max_height(VISIBLE_ROWS as f32 * height::CONTROL);
        if is_new || down || up || state.query != before {
            // Keeps the marked row in the middle.
            let above = state.marked.saturating_sub(VISIBLE_ROWS / 2);
            scroll = scroll.vertical_scroll_offset(above as f32 * height::CONTROL);
        }
        scroll.show_rows(ui, height::CONTROL, matches.len(), |ui, rows| {
            for row in rows {
                let index = matches[row];
                let is_current = Some(index) == current;
                let size = vec2(ui.available_width(), height::CONTROL);
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                response.widget_info(|| {
                    WidgetInfo::selected(Role::ListBoxOption, true, is_current, options[index])
                });
                let is_marked = row == state.marked;
                list::background(ui, theme, rect, response.hovered() || is_marked);
                let mut area = rect.shrink2(vec2(space::S, 0.0));
                if is_current {
                    list::draw_icon(ui, area, Icon::Check, theme.accent);
                }
                area.max.x -= fonts::size::ICON + space::XS;
                draw(ui, area, index);
                if response.clicked() {
                    chosen = Some(index);
                }
            }
        });
        ui.data_mut(|data| data.insert_temp(id, state));
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::Event;

    #[test]
    fn typing_and_enter_choose_an_option() {
        let options = ["Arial", "Georgia", "Inter", "Segoe UI"];
        let mut chosen = vec![];
        let mut show = |ui: &mut Ui| {
            let new = search_dropdown(ui, &DARK, "Font", "Inter", &options, Some(2), |_, _, _| {});
            chosen.extend(new);
        };
        let mut screen = Screen::new();
        // The list opens at the current option.
        for key in [Key::Tab, Key::Enter, Key::ArrowDown, Key::Enter] {
            screen.press(key, &mut show);
        }
        screen.press(Key::Enter, &mut show);
        screen.frame(vec![Event::Text("GEO".to_owned())], &mut show);
        screen.press(Key::Enter, &mut show);
        screen.press(Key::Enter, &mut show);
        screen.press(Key::Escape, &mut show);
        assert_eq!(chosen, [3, 1]);
    }
}
