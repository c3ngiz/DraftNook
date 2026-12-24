//! What is on the left and on the right of the canvas.

use draftnook_doc::DocumentKind;
use draftnook_doc::kurbo::Size;
use draftnook_editor::{Command, Deletion, Tool};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, Icon, button, large_icon_button, main_menu, menu_button, right_end,
    segmented_control, title_menu,
};
use eframe::egui::{Ui, vec2};

use super::EditorApp;
use crate::agents::State;
use crate::dialogs::deleting::Deleting;
use crate::inspector::{instance, styles};
use crate::panels::assets;
use crate::{inspector, menus};

const FRAME_PRESETS: [(&str, f64, f64); 3] = [
    ("Phone", 390.0, 844.0),
    ("Tablet", 768.0, 1024.0),
    ("Desktop", 1440.0, 1024.0),
];

/// The tabs of the inspector, play and zoom.
const ONE_LINE_WIDTH: f32 = 248.0;

/// Agents, theme and help.
const BOTTOM_BUTTONS: f32 = 3.0;

/// What the rail opens.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum LeftPanel {
    File,
    Assets,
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
            let logo = large_icon_button(ui, &self.theme, Icon::Menu, "Main menu", None, false);
            let menus = menus::MAIN.iter();
            let menus =
                menus.map(|(name, commands)| (*name, menus::sections(&self.editor, commands)));
            let menus: Vec<_> = menus.collect();
            if let Some(command) = main_menu(ui, &self.theme, &logo, &menus) {
                self.run(ui.ctx(), command);
            }
            ui.add_space(space::S);
            for (panel, icon, name) in [
                (LeftPanel::File, Icon::File, "File"),
                (LeftPanel::Assets, Icon::Component, "Assets"),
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
            let group =
                BOTTOM_BUTTONS * height::TOOLBAR_CONTROL + (BOTTOM_BUTTONS - 1.0) * space::S;
            ui.add_space((ui.available_height() - group).max(0.0));
            self.agents_button(ui);
            let (icon, name) = menus::theme_button(&self.theme);
            if large_icon_button(ui, &self.theme, icon, name, None, false).clicked() {
                self.run(ui.ctx(), Command::ToggleTheme);
            }
            let keys = Command::Shortcuts.info().shortcut();
            let icon = Icon::CircleQuestionMark;
            if large_icon_button(ui, &self.theme, icon, "Help", Some(keys), false).clicked() {
                self.run(ui.ctx(), Command::Shortcuts);
            }
        });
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
            self.run(ui.ctx(), Command::Settings);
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
        if editor.document().kind() != DocumentKind::Deck {
            let page = self.page_list.show(ui, theme, editor);
            return page.or(self.layer_tree.show(ui, theme, editor));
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
            true => self.layer_tree.show(ui, theme, editor),
            false => self.slide_list.show(ui, theme, editor, &mut self.previews),
        }
    }

    pub(super) fn file_menu(&mut self, ui: &mut Ui) {
        let items = [
            Command::ShowLibrary,
            Command::NewFile,
            Command::NewBoard,
            Command::NewDeck,
            Command::OpenFile,
            Command::Save,
            Command::SaveAs,
        ];
        let items = items.map(|command| menus::item(&self.editor, command));
        if let Some(command) = title_menu(ui, &self.theme, "File", &self.file.name(), &items) {
            self.run(ui.ctx(), command);
        }
    }

    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        // A narrow panel has no room for both next to each other.
        if ui.available_width() < ONE_LINE_WIDTH {
            ui.horizontal(|ui| self.view_buttons(ui));
            self.inspector_tabs(ui);
        } else {
            ui.horizontal(|ui| {
                self.inspector_tabs(ui);
                self.view_buttons(ui);
            });
        }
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

    /// Play and zoom, on the right.
    fn view_buttons(&mut self, ui: &mut Ui) {
        let zoom = [
            Command::ZoomIn,
            Command::ZoomOut,
            Command::ZoomActual,
            Command::ZoomFit,
            Command::ZoomSelection,
        ];
        let items = zoom.map(|command| menus::item(&self.editor, command));
        let label = format!("{:.0}%", self.editor.view.zoom() * 100.0);
        right_end(ui, |ui| {
            if Command::Present.works_on(self.editor.document().kind())
                && menus::command_button(ui, &self.theme, Command::Present, Icon::Play)
            {
                self.run(ui.ctx(), Command::Present);
            }
            if let Some(command) = menu_button(ui, &self.theme, "Zoom", &label, &items) {
                self.run(ui.ctx(), command);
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
        let requests = inspector::show(ui, &self.theme, &self.editor, &mut self.previews);
        self.editor.edit(requests.edit.or(self.canvas_edit.take()));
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
