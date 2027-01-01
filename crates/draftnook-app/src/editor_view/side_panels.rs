//! What is on the left and on the right of the canvas.

use draftnook_doc::DocumentKind;
use draftnook_doc::kurbo::Size;
use draftnook_editor::{Command, Deletion, Tool};
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    ButtonKind, Icon, MenuItem, button, fonts, icon_menu, large_icon_button, menu_button,
    right_end, segmented_control,
};
use eframe::egui::{Align2, Sense, Spinner, Ui, vec2};

use super::EditorApp;
use crate::agents::State;
use crate::canvas::frame_names;
use crate::dialogs::deleting::Deleting;
use crate::dialogs::settings;
use crate::google_drive::SyncStatus;
use crate::inspector::{instance, styles};
use crate::panels::{assets, icons};
use crate::{inspector, menus};

const FRAME_PRESETS: [(&str, f64, f64); 4] = [
    ("Phone", 390.0, 844.0),
    ("Tablet", 768.0, 1024.0),
    ("Desktop", 1440.0, 1024.0),
    ("Desktop", 1920.0, 1440.0),
];

/// The tabs of the inspector, play, zoom and more actions. Below this width, the zoom
/// moves into the more menu, so the header always stays on one line.
const ONE_LINE_WIDTH: f32 = 300.0;

#[derive(Clone, Copy)]
enum MoreAction {
    CopyLlmId,
    GoogleDrive,
    Zoom(Command),
}

/// Agents, theme and help.
const BOTTOM_BUTTONS: f32 = 3.0;

/// What the rail opens.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum LeftPanel {
    File,
    Assets,
    Icons,
    Tools,
    Agents,
}

impl EditorApp {
    pub(super) fn show_file_panel(&mut self) {
        self.left_panel = Some(LeftPanel::File);
        self.hides_interface = false;
    }

    pub(super) fn rail(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            for (panel, icon, name) in [
                (LeftPanel::File, Icon::File, "File"),
                (LeftPanel::Assets, Icon::Component, "Assets"),
                (LeftPanel::Icons, Icon::Sparkles, "Icons"),
                (LeftPanel::Tools, Icon::Wrench, "Tools"),
            ] {
                // Both exist to change something, and only a design has it.
                let has_all = self.editor.is_enabled(Command::Variables);
                if !has_all && panel != LeftPanel::File {
                    continue;
                }
                let is_open = self.left_panel == Some(panel) && self.variables.is_none();
                if large_icon_button(ui, &self.theme, icon, name, None, is_open).clicked() {
                    self.left_panel = (!is_open).then_some(panel);
                    self.variables = None;
                }
            }
            let is_open = self.variables.is_some();
            let name = Command::Variables.info().name;
            if self.editor.is_enabled(Command::Variables)
                && large_icon_button(ui, &self.theme, Icon::Variable, name, None, is_open).clicked()
            {
                self.run(ui.ctx(), Command::Variables);
            }
            // The buttons below stand at the bottom of the rail.
            let shows_drive_indicator = matches!(
                self.google_drive.status(),
                SyncStatus::Connecting | SyncStatus::Syncing(_) | SyncStatus::Error(_)
            );
            let bottom_count = BOTTOM_BUTTONS + if shows_drive_indicator { 1.0 } else { 0.0 };
            let group = bottom_count * height::TOOLBAR_CONTROL + (bottom_count - 1.0) * space::S;
            ui.add_space((ui.available_height() - group).max(0.0));
            if shows_drive_indicator {
                self.drive_status_button(ui);
            }
            self.agents_button(ui);
            let (icon, name) = menus::theme_button(&self.theme);
            if large_icon_button(ui, &self.theme, icon, name, None, false).clicked() {
                self.run(ui.ctx(), Command::ToggleTheme);
            }
            let keys = menus::shortcut(Command::Shortcuts);
            let icon = Icon::CircleQuestionMark;
            if large_icon_button(ui, &self.theme, icon, "Help", Some(keys), false).clicked() {
                self.run(ui.ctx(), Command::Shortcuts);
            }
        });
    }

    /// Shows a loading spinner while Google Drive syncs, or a red info icon on failure.
    fn drive_status_button(&mut self, ui: &mut Ui) {
        let size = vec2(height::TOOLBAR_CONTROL, height::TOOLBAR_CONTROL);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, radius::CONTROL, self.theme.surface_field);
        }
        let status = self.google_drive.status().clone();
        match status {
            SyncStatus::Connecting => {
                ui.put(rect, Spinner::new().size(12.0).color(self.theme.text_muted));
                if response
                    .on_hover_text("Connecting to Google Drive…")
                    .clicked()
                {
                    self.open_settings(settings::Tab::GoogleDrive);
                }
            }
            SyncStatus::Syncing(file) => {
                ui.put(rect, Spinner::new().size(12.0).color(self.theme.text_muted));
                if response
                    .on_hover_text(format!("Syncing {file} to Google Drive…"))
                    .clicked()
                {
                    self.open_settings(settings::Tab::GoogleDrive);
                }
            }
            SyncStatus::Error(error) => {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    char::from(Icon::Info),
                    fonts::icon_font(fonts::size::ICON),
                    self.theme.status_danger,
                );
                if response
                    .on_hover_text("Google Drive sync failed — click to view details")
                    .clicked()
                {
                    self.drive_error = Some(error);
                    self.open_settings(settings::Tab::GoogleDrive);
                }
            }
            _ => {}
        }
    }

    /// A point says that an agent is here, also while the panel is closed.
    fn agents_button(&mut self, ui: &mut Ui) {
        self.agents.watch(ui.ctx());
        let is_connected = self.agents.state() == State::Connected;
        let name = match is_connected {
            true => "Agents: one is connected",
            false => "Agents",
        };
        let is_open = self.left_panel == Some(LeftPanel::Agents) && self.variables.is_none();
        let button = large_icon_button(ui, &self.theme, Icon::Bot, name, None, is_open);
        if is_connected {
            let place = button.rect.right_top() + vec2(-space::S, space::S);
            ui.painter()
                .circle_filled(place, space::XS, self.theme.status_success);
        }
        if button.clicked() {
            self.left_panel = (!is_open).then_some(LeftPanel::Agents);
            self.variables = None;
        }
    }

    pub(super) fn agents_panel(&mut self, ui: &mut Ui) {
        let panel = &mut self.agents_panel;
        if panel.show(ui, &self.theme, &self.agents, &mut self.editor) {
            self.open_settings(settings::Tab::Agents);
        }
    }

    pub(super) fn icons(&mut self, ui: &mut Ui) {
        match self.icons.show(ui, &self.theme, self.settings.icon_set) {
            Some(icons::Request::SelectSet(set)) => {
                if self.settings.icon_set != set {
                    self.settings.icon_set = set;
                    self.save_settings();
                }
            }
            Some(icons::Request::Place(icon, None)) => {
                self.place_icon(icon, None);
            }
            Some(icons::Request::Place(icon, Some(at))) => {
                self.dropped_icon = Some((icon, at));
            }
            None => {}
        }
    }

    pub(super) fn place_icon(
        &mut self,
        icon: icons::PlacedIcon,
        at: Option<draftnook_doc::kurbo::Point>,
    ) {
        if let Some(shape) = draftnook_text::icon(icon.font_bytes, icon.codepoint) {
            self.editor
                .place_icon(&icon.name, shape, icon.size, icon.color, at);
        }
    }

    pub(super) fn assets(&mut self, ui: &mut Ui) {
        match self
            .assets
            .show(ui, &self.theme, &self.editor, &mut self.previews)
        {
            Some(assets::Request::Place(component, None)) => {
                self.editor.place_component(component, None);
            }
            Some(assets::Request::Place(component, Some(at))) => {
                self.dropped = Some((component, at));
            }
            Some(assets::Request::Show(component)) => self.editor.show_component(component),
            Some(assets::Request::Libraries) => self.show_libraries(),
            None => {}
        }
    }

    /// The pages and layers, or for a deck its slides or its layers.
    pub(super) fn file_panel(&mut self, ui: &mut Ui) -> Option<Command> {
        let (theme, editor) = (&self.theme, &mut self.editor);
        let canvas_hovered = self.hovered_on_canvas;
        if editor.document().kind() != DocumentKind::Deck {
            let page = self.page_list.show(ui, theme, editor);
            let layer = self.layer_tree.show(ui, theme, editor, canvas_hovered);
            self.hovered_in_tree = self.layer_tree.hovered();
            return page.or(layer);
        }
        let mut shown = Some(self.shows_layers);
        segmented_control(
            ui,
            theme,
            &mut shown,
            &[(false, "Slides"), (true, "Layers")],
        );
        self.shows_layers = shown.unwrap_or_default();
        match self.shows_layers {
            true => {
                let layer = self.layer_tree.show(ui, theme, editor, canvas_hovered);
                self.hovered_in_tree = self.layer_tree.hovered();
                layer
            }
            false => {
                self.hovered_in_tree = None;
                self.slide_list.show(ui, theme, editor, &mut self.previews)
            }
        }
    }

    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        // Always one line: the tabs on the left, the actions on the right. A narrow panel
        // folds the zoom into the more menu instead of wrapping to a second line.
        let compact = ui.available_width() < ONE_LINE_WIDTH;
        ui.horizontal(|ui| {
            self.inspector_tabs(ui);
            self.view_buttons(ui, compact);
        });
        self.inspector_content(ui);
    }

    fn inspector_tabs(&mut self, ui: &mut Ui) {
        let mut tab = Some(self.editor.is_prototyping);
        let tabs = [(false, "Design"), (true, "Prototype")];
        if self.is(DocumentKind::Design)
            && !self.editor.is_dev_mode()
            && segmented_control(ui, &self.theme, &mut tab, &tabs)
        {
            self.editor.is_prototyping = tab.unwrap_or_default();
        }
    }

    /// Play, zoom and more actions, on the right.
    fn view_buttons(&mut self, ui: &mut Ui, compact: bool) {
        let zoom = [
            Command::ZoomIn,
            Command::ZoomOut,
            Command::ZoomActual,
            Command::ZoomFit,
            Command::ZoomSelection,
        ];
        let items = zoom.map(|command| menus::item(&self.editor, command));
        let label = format!("{:.0}%", self.editor.view.zoom() * 100.0);
        let drive_label = if self.google_drive.is_connected() {
            "Sync to Google Drive"
        } else {
            "Connect Google Drive…"
        };
        let drive_enabled = !self.google_drive.is_connected() || self.file.path.is_some();
        let mut more = vec![
            MenuItem {
                action: MoreAction::CopyLlmId,
                label: "Copy unique identifier for LLM",
                shortcut: "",
                enabled: true,
            },
            MenuItem {
                action: MoreAction::GoogleDrive,
                label: drive_label,
                shortcut: "",
                enabled: drive_enabled,
            },
        ];
        if compact {
            more.extend(items.iter().map(|item| MenuItem {
                action: MoreAction::Zoom(item.action),
                label: item.label,
                shortcut: item.shortcut,
                enabled: item.enabled,
            }));
        }
        right_end(ui, |ui| {
            if Command::Present.works_on(self.editor.document().kind())
                && menus::command_button(ui, &self.theme, Command::Present, Icon::Play)
            {
                self.run(ui.ctx(), Command::Present);
            }
            let zoom = (!compact).then(|| menu_button(ui, &self.theme, "Zoom", &label, &items));
            if let Some(Some(command)) = zoom {
                self.run(ui.ctx(), command);
            }
            let size = vec2(height::CONTROL, height::CONTROL);
            if let Some(action) =
                icon_menu(ui, &self.theme, Icon::Ellipsis, "More actions", size, &more)
            {
                match action {
                    MoreAction::Zoom(command) => self.run(ui.ctx(), command),
                    MoreAction::CopyLlmId => {
                        let identifier =
                            frame_names::llm_identifier(&self.editor, &self.file.name());
                        ui.ctx().copy_text(identifier);
                    }
                    MoreAction::GoogleDrive => {
                        if self.google_drive.is_connected() {
                            if let Some(path) = self.file.path.clone() {
                                self.google_drive.sync_now(path);
                            }
                        } else {
                            self.open_settings(settings::Tab::GoogleDrive);
                        }
                    }
                }
            }
        });
    }

    fn inspector_content(&mut self, ui: &mut Ui) {
        if self.editor.is_dev_mode() {
            let files = self.dev_panel.show(ui, &self.theme, &mut self.editor);
            if let Some(files) = files {
                self.exporter.start(files);
            }
            return;
        }
        if self.editor.tool == Tool::Frame && self.is(DocumentKind::Design) {
            self.frame_presets(ui);
            return;
        }
        let requests = inspector::show(
            ui,
            &self.theme,
            &self.editor,
            &mut self.previews,
            &self.settings.fade_presets,
        );
        self.editor.edit(requests.edit.or(self.canvas_edit.take()));
        match requests.fade_preset {
            Some(inspector::effects::FadePresetRequest::Save(preset)) => {
                if let Some(existing) = self
                    .settings
                    .fade_presets
                    .iter_mut()
                    .find(|other| other.name == preset.name)
                {
                    existing.fade = preset.fade;
                } else {
                    self.settings.fade_presets.push(preset);
                }
                self.save_settings();
            }
            Some(inspector::effects::FadePresetRequest::Delete(index))
                if index < self.settings.fade_presets.len() =>
            {
                self.settings.fade_presets.remove(index);
                self.save_settings();
            }
            Some(inspector::effects::FadePresetRequest::Delete(_)) | None => {}
        }
        if let Some(files) = requests.export {
            self.exporter.start(files);
        }
        match requests.instance {
            Some(instance::Request::Swap(component)) => self.editor.swap_component(component),
            Some(instance::Request::Variant(edit)) => self.editor.edit_variants(edit),
            Some(instance::Request::Property(edit)) => self.editor.edit_properties(edit),
            Some(instance::Request::Reset(change)) => self.editor.reset_change(&change),
            Some(instance::Request::Run(command)) => self.run(ui.ctx(), command),
            None => {}
        }
        match requests.style {
            Some(styles::Request::Create(kind, name)) => self.editor.create_style(kind, &name),
            Some(styles::Request::Rename(style, name)) => self.editor.rename_style(style, &name),
            Some(styles::Request::Delete(style)) => {
                self.deleting = Deleting::start(&mut self.editor, Deletion::Style(style));
            }
            None => {}
        }
        if let Some(smoothness) = requests.smoothness {
            self.editor.smoothness = smoothness;
        }
        if let Some(ink) = requests.ink {
            self.editor.set_ink(ink);
        }
        if requests.stamp.is_some() {
            self.editor.stamp = requests.stamp;
        }
        if let Some(color) = requests.color {
            self.editor.select_color(color);
        }
        if let Some(stop) = requests.stop {
            self.editor.choose_stop(stop);
        }
        if let Some(command) = requests.command {
            self.run(ui.ctx(), command);
        }
    }

    fn frame_presets(&mut self, ui: &mut Ui) {
        ui.add_space(space::S);
        for (name, width, height) in FRAME_PRESETS {
            let label = format!("{name}, {width} × {height}");
            if button(ui, &self.theme, &label, ButtonKind::Secondary).clicked() {
                self.editor.add_frame(name, Size::new(width, height));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_presets_include_1920x1440_desktop() {
        assert!(FRAME_PRESETS.contains(&("Desktop", 1920.0, 1440.0)));
    }
}
