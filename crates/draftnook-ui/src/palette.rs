//! A list of actions to search in, on top of everything else.

use egui::{Align2, Context, Id, Margin, Modal, vec2};

use crate::dialog::{frame, is_new};
use crate::fonts;
use crate::menu::MenuItem;
use crate::search_dropdown::SearchList;
use crate::tokens::{Theme, height, space};

const WIDTH: f32 = 440.0;
/// The field and the list. Fixed, so that nothing jumps while typing.
const HEIGHT: f32 = 10.0 * height::CONTROL + space::S;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteResult<T> {
    Open,
    Chosen(T),
    Closed,
}

/// `matches` returns the indexes of the items to show for a text, the best one first.
/// `empty` is shown if there are none.
pub fn palette<T: Copy>(
    ctx: &Context,
    theme: &Theme,
    hint: &str,
    empty: &str,
    items: &[MenuItem<T>],
    matches: impl Fn(&str) -> Vec<usize>,
) -> PaletteResult<T> {
    let id = Id::unique("palette");
    let list = SearchList {
        id: id.with("list"),
        hint,
        empty,
        options: &items.iter().map(|item| item.label).collect::<Vec<_>>(),
        current: None,
        is_new: is_new(ctx, id),
    };
    let frame = frame(theme).inner_margin(Margin::same(space::S as i8));
    let shown = Modal::new(id).frame(frame).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.set_height(HEIGHT);
        list.show(ui, theme, matches, |ui, area, index| {
            let item = &items[index];
            let font = fonts::regular(fonts::size::BODY);
            let color = theme.text_primary;
            let place = area.left_center();
            ui.painter()
                .text(place, Align2::LEFT_CENTER, item.label, font, color);
            ui.painter().text(
                area.right_center() + vec2(fonts::size::ICON + space::XS, 0.0),
                Align2::RIGHT_CENTER,
                item.shortcut,
                fonts::regular(fonts::size::LABEL),
                theme.text_muted,
            );
        })
    });
    match shown.inner {
        Some(index) => PaletteResult::Chosen(items[index].action),
        None if shown.should_close() => PaletteResult::Closed,
        None => PaletteResult::Open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Screen;
    use crate::tokens::DARK;
    use egui::{Event, Key, Ui};

    #[test]
    fn typing_and_enter_choose_and_esc_closes() {
        let item = |action, label| MenuItem {
            action,
            label,
            shortcut: "",
            enabled: true,
        };
        let items = [item('c', "Copy"), item('p', "Paste")];
        let mut results = vec![];
        let mut show = |ui: &mut Ui| {
            let find = |text: &str| match text {
                "p" => vec![1, 0],
                _ => vec![0, 1],
            };
            let result = palette(ui.ctx(), &DARK, "Search", "Nothing", &items, find);
            if result != PaletteResult::Open {
                results.push(result);
            }
        };
        let mut screen = Screen::new();
        screen.frame(vec![], &mut show);
        screen.frame(vec![], &mut show);
        screen.press(Key::Enter, &mut show);
        screen.frame(vec![Event::Text("p".to_owned())], &mut show);
        screen.press(Key::Enter, &mut show);
        screen.press(Key::Escape, &mut show);
        let expected = [
            PaletteResult::Chosen('c'),
            PaletteResult::Chosen('p'),
            PaletteResult::Closed,
        ];
        assert_eq!(results, expected);
    }
}
