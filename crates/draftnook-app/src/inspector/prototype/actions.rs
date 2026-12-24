//! The actions of an interaction, and those inside of conditions.

use draftnook_doc::{Action, Branch, Transition};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_ui::fonts::Icon;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{ButtonKind, Theme, button, icon_button};
use eframe::egui::{Align, Layout, Ui, vec2};

use super::action::{action_rows, formula};
use super::transitions::{CHANGES, KINDS, WAYS, transition_rows};

/// `place` is the position of the interaction, and the one of the next action in its
/// `all_actions`. `depth` is the number of conditions around the list.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    layers: &Layers,
    actions: &mut Vec<Action>,
    place: &mut [usize; 2],
    depth: usize,
) -> Option<Edit> {
    let mut edit = None;
    let mut removed = None;
    // The only action of an interaction goes away together with it.
    let can_remove = depth > 0 || actions.len() > 1;
    for (position, action) in actions.iter_mut().enumerate() {
        let here = *place;
        place[1] += 1;
        ui.push_id(position, |ui| {
            let is_removed = with_minus(ui, theme, "Remove action", can_remove, |ui| {
                action_rows(ui, theme, editor, action, depth);
            });
            if is_removed {
                removed = Some(position);
            }
            let inner = conditions(ui, theme, editor, layers, action, place, depth);
            let kinds = match action {
                Action::ScrollTo { .. } => &WAYS[..],
                Action::ChangeTo { .. } => &CHANGES,
                _ => &KINDS,
            };
            let transition = action.transition_mut();
            let number = transition
                .and_then(|transition| transition_rows(ui, theme, layers, transition, here, kinds));
            edit = edit.take().or(inner).or(number);
        });
    }
    if let Some(position) = removed {
        actions.remove(position);
    }
    if button(ui, theme, "Add action", ButtonKind::Secondary).clicked() {
        actions.push(Action::Navigate {
            target: None,
            transition: Transition::default(),
        });
    }
    edit
}

fn conditions(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    layers: &Layers,
    action: &mut Action,
    place: &mut [usize; 2],
    depth: usize,
) -> Option<Edit> {
    let Action::If {
        branches,
        otherwise,
    } = action
    else {
        return None;
    };
    let layer = editor.selection().first()?;
    let document = editor.document();
    let modes = document.modes_at(*layer);
    let mut edit = None;
    let mut removed = None;
    let can_remove = branches.len() > 1;
    for (index, branch) in branches.iter_mut().enumerate() {
        ui.push_id(("branch", index), |ui| {
            ui.weak(if index == 0 { "If" } else { "Else if" });
            let is_removed = with_minus(ui, theme, "Remove branch", can_remove, |ui| {
                let condition = &mut branch.condition;
                formula(
                    ui,
                    theme,
                    editor,
                    "Condition, like count < 5",
                    condition,
                    |typed| document.is_fulfilled(typed, &modes).err(),
                );
            });
            if is_removed {
                removed = Some(index);
            }
            ui.indent("actions", |ui| {
                let inner = show(
                    ui,
                    theme,
                    editor,
                    layers,
                    &mut branch.actions,
                    place,
                    depth + 1,
                );
                edit = edit.take().or(inner);
            });
        });
    }
    if let Some(index) = removed {
        branches.remove(index);
    }
    if button(ui, theme, "Add else if", ButtonKind::Secondary).clicked() {
        branches.push(Branch::default());
    }
    ui.push_id("otherwise", |ui| {
        ui.weak("Else");
        ui.indent("actions", |ui| {
            let inner = show(ui, theme, editor, layers, otherwise, place, depth + 1);
            edit = edit.take().or(inner);
        });
    });
    edit
}

/// Rows with a button at the right of the first one. Returns whether it was clicked.
fn with_minus(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    has_button: bool,
    rows: impl FnOnce(&mut Ui),
) -> bool {
    if !has_button {
        rows(ui);
        return false;
    }
    ui.horizontal_top(|ui| {
        let width = ui.available_width() - height::CONTROL - space::XS;
        ui.spacing_mut().item_spacing.x = space::XS;
        ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), rows);
        icon_button(ui, theme, Icon::Minus, name, None, false).clicked()
    })
    .inner
}
