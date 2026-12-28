//! All keyboard shortcuts in a list (S-12).

use draftnook_editor::CommandInfo;
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, dialog_with, search_field};
use eframe::egui::{Align, Context, Layout, ScrollArea};

use crate::{menus, shortcuts};

const LIST_HEIGHT: f32 = 400.0;

#[derive(Default)]
pub struct ShortcutsDialog {
    filter: String,
    /// Whether the search got the keyboard at the start.
    has_started: bool,
}

impl ShortcutsDialog {
    /// Returns whether the dialog is done.
    pub fn show(&mut self, ctx: &Context, theme: &Theme) -> bool {
        let mut search = None;
        #[cfg(target_os = "macos")]
        let text = "Space and dragging (or H) pans the canvas, and ⌘ with the scroll wheel or pinching zooms.";
        #[cfg(not(target_os = "macos"))]
        let text = "Space and dragging (or H) moves the canvas, and Ctrl with the wheel zooms.";
        let choices = [((), "Close", ButtonKind::Secondary)];
        let closed = dialog_with(ctx, theme, "Keyboard shortcuts", text, &choices, |ui| {
            let field = search_field(ui, theme, "Search shortcuts", &mut self.filter);
            search = Some(field.id);
            ui.add_space(space::S);
            let area = ScrollArea::vertical().max_height(LIST_HEIGHT);
            // The dialog keeps its size while the list becomes shorter.
            area.min_scrolled_height(LIST_HEIGHT)
                .auto_shrink(false)
                .show(ui, |ui| {
                    let groups = groups(&self.filter);
                    if groups.is_empty() {
                        ui.weak("Nothing found");
                    }
                    for (name, commands) in groups {
                        ui.weak(name);
                        for info in commands {
                            ui.horizontal(|ui| {
                                ui.label(info.name);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let keys = info
                                        .shortcuts
                                        .iter()
                                        .map(|shortcut| shortcuts::display(shortcut))
                                        .collect::<Vec<_>>()
                                        .join(" or ");
                                    ui.weak(keys);
                                });
                            });
                        }
                        ui.add_space(space::M);
                    }
                });
            ui.add_space(space::L);
        });
        // The dialog gives the keyboard to its button first.
        if !self.has_started
            && let Some(search) = search
        {
            self.has_started = true;
            ctx.memory_mut(|memory| memory.request_focus(search));
        }
        closed.is_some()
    }
}

/// The commands with shortcuts, in the groups of the main menu. The filter can be a part of
/// a name or of a shortcut.
fn groups(filter: &str) -> Vec<(&'static str, Vec<&'static CommandInfo>)> {
    let filter = filter.trim().to_lowercase();
    let is_found = |info: &&CommandInfo| {
        if info.shortcuts.is_empty() {
            return false;
        }
        info.name.to_lowercase().contains(&filter)
            || info.shortcuts.iter().any(|text| {
                text.to_lowercase().contains(&filter)
                    || shortcuts::display(text).to_lowercase().contains(&filter)
            })
    };
    let groups = menus::MAIN.iter().map(|(name, sections)| {
        let commands = sections.iter().flat_map(|commands| *commands);
        let infos = commands.map(|command| command.info());
        (*name, infos.filter(is_found).collect::<Vec<_>>())
    });
    groups
        .filter(|(_, commands)| !commands.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_editor::{COMMANDS, Command};

    #[test]
    fn every_shortcut_is_listed() {
        let listed: Vec<_> = groups("").into_iter().flat_map(|(_, all)| all).collect();
        let with_keys = COMMANDS.iter().filter(|info| !info.shortcuts.is_empty());
        assert_eq!(listed.len(), with_keys.count());
        let find = |filter: &str| {
            let all = groups(filter).into_iter().flat_map(|(_, all)| all);
            all.map(|info| info.command).collect::<Vec<_>>()
        };
        assert_eq!(find("ctrl+shift+z"), [Command::Redo]);
        assert_eq!(find(" rulers "), [Command::ToggleRulers]);
    }
}
