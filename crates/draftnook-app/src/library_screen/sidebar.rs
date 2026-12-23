use std::path::{Path, PathBuf};

use draftnook_library::name;
use draftnook_ui::{Icon, Theme, TreeRow, TreeRowResponse, icon_button, tree_row};
use eframe::egui::{Align, Layout, ScrollArea, Ui};

use super::{Action, LibraryScreen, Place};

impl LibraryScreen {
    pub(super) fn sidebar(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        folders: &[PathBuf],
    ) -> Option<Action> {
        let mut action = None;
        let all = self.place_row(ui, theme, "All designs", Icon::Files, Place::All);
        if all.response.clicked() {
            action = Some(Action::Show(Place::All));
        }
        let area = all.response.rect;
        action = action.or(self.drop_target(ui, theme, area, root));
        let trash = self.place_row(ui, theme, "Trash", Icon::Trash2, Place::Trash);
        if trash.response.clicked() {
            action = Some(Action::Show(Place::Trash));
        }
        let area = trash.response.rect;
        if let Some(Action::Move(path, _)) = self.drop_target(ui, theme, area, Path::new("")) {
            action = Some(Action::Discard(path));
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.weak("Projects");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, theme, Icon::Plus, "Add project", None, false).clicked() {
                    action = Some(Action::NewFolder(root.to_owned()));
                }
            });
        });
        // Folders inside of a project are shown on the right.
        let projects = folders.iter().filter(|path| path.parent() == Some(root));
        ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for path in projects {
                let place = Place::Folder(path.clone());
                let row = self.place_row(ui, theme, &name(path), Icon::Folder, place.clone());
                if self.is_renaming(path) {
                    action = action.take().or(self.rename_field(ui, theme, row.text));
                } else if row.response.clicked() {
                    action = Some(Action::Show(place));
                } else {
                    let area = row.response.rect;
                    let other = self.menu(ui, theme, &row.response, path, false);
                    let other = other.or_else(|| self.drop_target(ui, theme, area, path));
                    action = action.take().or(other);
                }
            }
        });
        action
    }

    fn place_row(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        name: &str,
        icon: Icon,
        place: Place,
    ) -> TreeRowResponse {
        let selected = match (&self.place, &place) {
            (Place::Folder(shown), Place::Folder(folder)) => shown.starts_with(folder),
            (shown, place) => shown == place,
        };
        let row = TreeRow {
            name,
            icon,
            depth: 0,
            open: None,
            selected,
            muted: false,
            actions: &[],
        };
        ui.push_id(name, |ui| tree_row(ui, theme, &row)).inner
    }
}
