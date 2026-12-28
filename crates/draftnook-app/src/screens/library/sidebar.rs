//! The folders on the left of the library.

use std::path::{Path, PathBuf};

use draftnook_library::name;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    Icon, Theme, TreeRow, TreeRowResponse, fonts, icon_button, search_field, tree_row,
};
use eframe::egui::{Align, Layout, RichText, ScrollArea, Ui};

use super::{Action, LibraryScreen, Place, Request};

impl LibraryScreen {
    pub(super) fn sidebar(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: &Path,
        folders: &[PathBuf],
    ) -> Option<Action> {
        let mut action = None;
        search_field(ui, theme, "Search designs", &mut self.search);
        ui.add_space(space::XS);
        ui.spacing_mut().item_spacing.y = 0.0;
        let all = self.place_row(ui, theme, "All designs", Icon::Files, Place::All);
        if all.response.clicked() {
            action = Some(Action::Show(Place::All));
        }
        let area = all.response.rect;
        action = action.or(self.drop_target(ui, theme, area, root));
        for (name, icon, place) in [
            ("Recent", Icon::Clock, Place::Recent),
            ("Starred", Icon::Star, Place::Starred),
        ] {
            let row = self.place_row(ui, theme, name, icon, place.clone());
            if row.response.clicked() {
                action = Some(Action::Show(place));
            }
        }
        let trash = self.place_row(ui, theme, "Trash", Icon::Trash2, Place::Trash);
        if trash.response.clicked() {
            action = Some(Action::Show(Place::Trash));
        }
        let area = trash.response.rect;
        if let Some(Action::Move(path, _)) = self.drop_target(ui, theme, area, Path::new("")) {
            action = Some(Action::Discard(path));
        }
        ui.add_space(space::L);
        ui.horizontal(|ui| {
            ui.add_space(space::S);
            ui.label(RichText::new("Projects").font(fonts::semibold(fonts::size::BODY)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, theme, Icon::Plus, "Add project", None, false).clicked() {
                    action = Some(Action::NewFolder(root.to_owned()));
                }
            });
        });
        // Folders inside of a project are shown on the right.
        let projects = folders.iter().filter(|path| path.parent() == Some(root));
        // The two rows below stay at the bottom.
        let bottom = space::S + 2.0 * height::CONTROL;
        let area = ScrollArea::vertical().auto_shrink(false);
        let area = area.max_height((ui.available_height() - bottom).max(0.0));
        area.show(ui, |ui| {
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
        ui.add_space(space::S);
        let (icon, name) = crate::menus::theme_button(theme);
        if row(ui, theme, name, icon, false).response.clicked() {
            action = Some(Action::Ask(Request::ToggleTheme));
        }
        let settings = row(ui, theme, "Settings", Icon::SlidersHorizontal, false);
        if settings.response.on_hover_text("Ctrl+,").clicked() {
            action = Some(Action::Ask(Request::Settings));
        }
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
        row(ui, theme, name, icon, selected)
    }
}

fn row(ui: &mut Ui, theme: &Theme, name: &str, icon: Icon, selected: bool) -> TreeRowResponse {
    let row = TreeRow {
        name,
        icon,
        icon_color: theme.text_muted,
        depth: 0,
        open: None,
        selected,
        canvas_hovered: false,
        masked: false,
        muted: false,
        actions: &[],
    };
    ui.push_id(name, |ui| tree_row(ui, theme, &row)).inner
}
