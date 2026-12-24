//! A list whose entries can be added, removed and dragged, for fills, effects and so on.

use draftnook_doc::{Node, Prop};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Icon, Theme, arrow_keys, empty_section, fonts, icon_button, section_with};
use eframe::egui::{self, Align, CursorIcon, Layout, Response, Sense, Ui, WidgetInfo, vec2};

const GRIP_WIDTH: f32 = 14.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Change<T> {
    Add,
    Set(usize, T),
    Remove(usize),
    Move { from: usize, to: usize },
}

impl<T: Clone> Change<T> {
    /// `None` stands for lists that differ. Then adding replaces all of them.
    pub fn apply(self, old: Option<Vec<T>>, new: T) -> Vec<T> {
        let mut list = old.unwrap_or_default();
        match self {
            Self::Add => list.push(new),
            Self::Set(index, value) if index < list.len() => list[index] = value,
            Self::Remove(index) if index < list.len() => _ = list.remove(index),
            Self::Move { from, to } if from < list.len() && to < list.len() => {
                let moved = list.remove(from);
                list.insert(to, moved);
            }
            // The list has changed in the meantime.
            _ => {}
        }
        list
    }
}

/// Changes such a list of all layers.
pub fn change_lists<T: Clone + PartialEq>(
    layers: &Layers,
    (change, done): (Change<T>, bool),
    list: impl Fn(&Node) -> &Vec<T>,
    new: T,
    prop: impl Fn(Vec<T>) -> Prop,
) -> Edit {
    let is_same = layers.common(|node| list(node).clone()).is_some();
    let ops = layers.change(|node| {
        let old = is_same.then(|| list(node).clone());
        vec![prop(change.clone().apply(old, new.clone()))]
    });
    Edit { ops, done }
}

/// Shows a list and returns what should change, and whether that is final. `show` draws
/// one entry and returns its new value, and `more` adds buttons to the title.
pub fn list<T: Clone>(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    entries: Option<&[T]>,
    more: impl FnOnce(&mut Ui),
    mut show: impl FnMut(&mut Ui, &T, usize) -> Option<(T, bool)>,
) -> Option<(Change<T>, bool)> {
    let name = format!("Add {}", title.to_lowercase());
    let buttons = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        more(ui);
        icon_button(ui, theme, Icon::Plus, &name, None, false).clicked()
    };
    if entries.is_some_and(<[T]>::is_empty) {
        return empty_section(ui, title, buttons).then_some((Change::Add, true));
    }
    let (add, change) = section_with(ui, title, buttons, |ui| {
        let Some(entries) = entries else {
            ui.weak("Mixed. Add one to replace them.");
            return None;
        };
        let mut change = None;
        let mut grips = vec![];
        for (index, entry) in entries.iter().enumerate().rev() {
            ui.push_id(index, |ui| {
                let top = ui.cursor().top();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::XS;
                    let grip = grip(ui, theme);
                    // An entry can have several lines. The button is level with the first.
                    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                        let mut size = ui.available_size();
                        size.x -= height::CONTROL + space::XS;
                        let content =
                            ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                                ui.set_min_width(size.x);
                                show(ui, entry, index)
                            });
                        if let Some((value, done)) = content.inner {
                            change = Some((Change::Set(index, value), done));
                        }
                        if icon_button(ui, theme, Icon::Minus, "Remove", None, false).clicked() {
                            change = Some((Change::Remove(index), true));
                        }
                    });
                    grips.push((index, grip, top));
                });
            });
        }
        let bottom = ui.min_rect().bottom();
        change.or(reorder(ui, theme, &grips, bottom).map(|change| (change, true)))
    });
    if add {
        Some((Change::Add, true))
    } else {
        change
    }
}

pub fn grip(ui: &mut Ui, theme: &Theme) -> Response {
    let size = vec2(GRIP_WIDTH, height::CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let name = "Drag, or use the arrow keys to reorder";
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, name));
    draftnook_ui::focus_ring(ui, theme, rect, &response);
    let color = if response.hovered() || response.has_focus() {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let icon = char::from(Icon::GripVertical);
    let font = fonts::icon_font(fonts::size::BODY);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        font,
        color,
    );
    response.on_hover_cursor(CursorIcon::Grab)
}

/// The rows come from front to back, so their indexes go down.
pub fn reorder<T>(
    ui: &Ui,
    theme: &Theme,
    grips: &[(usize, Response, f32)],
    bottom: f32,
) -> Option<Change<T>> {
    let last = grips.len().checked_sub(1)?;
    for (row, (index, grip, _)) in grips.iter().enumerate() {
        let from = *index;
        let keys = arrow_keys(ui, grip).y;
        let target = match keys {
            0.0 => None,
            keys if keys < 0.0 => row.checked_sub(1),
            _ => Some(row + 1),
        };
        if let Some((to, neighbor, _)) = target.and_then(|row| grips.get(row)) {
            // The focus follows the entry to its new row.
            neighbor.request_focus();
            return Some(Change::Move { from, to: *to });
        }
        let Some(pointer) = grip.interact_pointer_pos() else {
            continue;
        };
        if !grip.dragged() && !grip.drag_stopped() {
            continue;
        }
        // The gap between two rows that is closest to the pointer.
        let ends = grips.iter().map(|(.., top)| *top).chain([bottom]);
        let (gap, y) = ends.enumerate().min_by(|(_, a), (_, b)| {
            let distance = |y: f32| (y - pointer.y).abs();
            distance(*a).total_cmp(&distance(*b))
        })?;
        if grip.drag_stopped() {
            let row = last - from;
            // Behind its old place, everything moves up by one.
            let to_row = gap - usize::from(gap > row);
            return (to_row != row).then_some(Change::Move {
                from,
                to: last - to_row,
            });
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let stroke = egui::Stroke::new(2.0, theme.accent_line);
        ui.painter().hline(ui.max_rect().x_range(), y, stroke);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_of_a_list() {
        let list = || Some(vec!['a', 'b', 'c']);
        assert_eq!(Change::Add.apply(list(), 'd'), ['a', 'b', 'c', 'd']);
        assert_eq!(Change::Set(1, 'x').apply(list(), 'd'), ['a', 'x', 'c']);
        assert_eq!(Change::Remove(0).apply(list(), 'd'), ['b', 'c']);
        assert_eq!(
            Change::Move { from: 0, to: 2 }.apply(list(), 'd'),
            ['b', 'c', 'a']
        );
        assert_eq!(Change::Remove(3).apply(list(), 'd'), ['a', 'b', 'c']);
        assert_eq!(Change::Add.apply(None, 'd'), ['d']);
    }
}
