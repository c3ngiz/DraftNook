//! What the app does for each command, and the palette to search for them.

use std::sync::Arc;

use draftnook_doc::DocumentKind;
use draftnook_editor::{COMMANDS, Command, PastePlace};
use draftnook_export::Language;
use draftnook_ui::{PaletteResult, palette};
use eframe::egui::{Context, Ui, ViewportCommand};

use super::EditorApp;
use super::side_panels::LeftPanel;
use crate::dialogs::renaming::RenamingDialog;
use crate::dialogs::settings::SettingsDialog;
use crate::dialogs::shortcuts::ShortcutsDialog;
use crate::dialogs::simplify::SimplifyDialog;
use crate::screens::present::Present;
use crate::screens::slideshow::Slideshow;
use crate::screens::variables::VariablesScreen;
use crate::{exporter, menus, shortcuts};

/// Copied pictures stay sharp on screens with a high resolution.
const COPIED_SCALE: f64 = 2.0;

const ALL_HIDDEN: &str = "All slides are hidden.";

/// Commands that make sense while something else is in the place of the canvas.
pub(super) const WITHOUT_CANVAS: [Command; 20] = [
    Command::Present,
    Command::Palette,
    Command::Variables,
    Command::PublishLibrary,
    Command::Libraries,
    Command::ExportVariables,
    Command::ImportVariables,
    Command::NewFile,
    Command::NewBoard,
    Command::NewDeck,
    Command::OpenFile,
    Command::ShowLibrary,
    Command::NewWindow,
    Command::Settings,
    Command::ToggleTheme,
    Command::Shortcuts,
    Command::Save,
    Command::SaveAs,
    Command::Undo,
    Command::Redo,
];

impl EditorApp {
    pub(super) fn run(&mut self, ctx: &Context, command: Command) {
        if !self.editor.is_enabled(command) {
            return;
        }
        if !WITHOUT_CANVAS.contains(&command) {
            // Nobody could see what the command does.
            self.variables = None;
        }
        match command {
            Command::Variables => {
                self.editor.run(command);
                self.variables = match self.variables {
                    Some(_) => None,
                    None => Some(VariablesScreen::default()),
                };
            }
            Command::Rename if self.editor.selection().len() > 1 => {
                self.renaming_dialog = Some(RenamingDialog::new());
            }
            Command::Libraries => self.show_libraries(),
            Command::Find => {
                self.left_panel = Some(LeftPanel::Tools);
                self.tools.start_search();
            }
            Command::Simplify => self.simplify_dialog = Some(SimplifyDialog::new(&self.editor)),
            Command::Rename => {
                self.show_file_panel();
                self.shows_layers = true;
                self.layer_tree.rename_selected(&self.editor);
            }
            Command::RenamePage => {
                self.show_file_panel();
                self.page_list.rename_current(&self.editor);
            }
            Command::NewFile
            | Command::NewBoard
            | Command::NewDeck
            | Command::OpenFile
            | Command::ShowLibrary
            | Command::NewWindow
            | Command::Save
            | Command::SaveAs
            | Command::PlaceImage
            | Command::ImportVariables
            | Command::PublishLibrary => {
                self.file_command = Some(command);
            }
            Command::Export => {
                let files = exporter::all_files(self.editor.document());
                self.exporter.choose(files);
            }
            Command::ExportVariables => {
                self.exporter
                    .start(exporter::tokens(self.editor.document()));
            }
            Command::ExportPdf => {
                let document = self.editor.document();
                match exporter::frames(document, self.editor.page()) {
                    Some(file) => self.exporter.start(vec![file]),
                    None => self.tell("This page has no frames."),
                }
            }
            Command::ExportSlides => {
                match exporter::slides(self.editor.document(), &self.file.name()) {
                    Some(file) => self.exporter.start(vec![file]),
                    None => self.tell(ALL_HIDDEN),
                }
            }
            Command::ExportSlide => {
                let slide = self.editor.current_slide();
                let file = slide.and_then(|id| exporter::slide(self.editor.document(), id));
                self.exporter.start(Vec::from_iter(file));
            }
            Command::Present if self.is(DocumentKind::Deck) => {
                let fonts = Arc::clone(&self.fonts);
                self.slideshow = Slideshow::new(&self.editor, fonts, self.file.name());
                if self.slideshow.is_none() {
                    self.tell(ALL_HIDDEN);
                }
            }
            Command::Present => {
                let title = format!("{} – Prototype", self.file.name());
                let (theme, fonts) = (self.theme.clone(), Arc::clone(&self.fonts));
                self.present = Some(Present::new(theme, &self.editor, fonts, title));
            }
            Command::Palette => self.show_palette = true,
            Command::ToggleInterface => self.hides_interface = !self.hides_interface,
            Command::Shortcuts => self.shortcuts_dialog = Some(ShortcutsDialog::default()),
            Command::ToggleTheme => {
                self.settings.theme = self.settings.theme.other();
                self.save_settings();
                // The colors change before the next frame, see `logic`.
                ctx.request_repaint();
            }
            Command::Settings => self.settings_dialog = Some(SettingsDialog::new(&self.settings)),
            Command::PickColor => draftnook_ui::eyedropper::start(ctx),
            // During a drag with Alt, the selected copies do not exist yet.
            Command::Copy
            | Command::Cut
            | Command::CopyAsPng
            | Command::CopyAsSvg
            | Command::CopyAsCss
                if self.editor.is_dragging() => {}
            Command::Copy | Command::Cut => {
                if let Some(text) = self.editor.copy() {
                    ctx.copy_text(text);
                    self.editor.run(command);
                }
            }
            Command::CopyAsPng => {
                match draftnook_export::picture(&self.editor.selected_scene(), COPIED_SCALE) {
                    Ok(picture) => {
                        ctx.copy_image(crate::previews::image(&picture));
                    }
                    Err(error) => self.tell(error.to_string()),
                }
            }
            Command::CopyAsSvg => {
                match draftnook_export::svg(&self.editor.selected_scene(), 1.0, false) {
                    Ok(exported) => {
                        ctx.copy_text(String::from_utf8_lossy(&exported.bytes).into_owned());
                        let notes = Vec::from_iter(exported.notes).join(", ");
                        if !notes.is_empty() {
                            self.tell(format!("In the SVG, {notes}."));
                        }
                    }
                    Err(error) => self.tell(error.to_string()),
                }
            }
            Command::CopyAsCss => {
                let (document, fonts) = (self.editor.document(), self.editor.fonts());
                let ids = self.editor.selection().iter();
                let codes = ids
                    .filter_map(|id| draftnook_export::code(document, *id, fonts, Language::Css));
                let texts: Vec<_> = codes.map(|code| code.text).collect();
                ctx.copy_text(texts.join("\n"));
            }
            Command::Paste | Command::PasteInPlace | Command::PasteOver => {
                let place = match command {
                    Command::PasteInPlace => PastePlace::Same,
                    Command::PasteOver => PastePlace::OverSelection,
                    _ => PastePlace::Center,
                };
                self.paste_place = (place, ctx.cumulative_frame_nr());
                // The text arrives as an event in the next frame.
                ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
            }
            Command::DevMode => {
                self.editor.run(command);
                self.renaming = None;
                if self.left_panel.is_some() {
                    self.left_panel = Some(LeftPanel::File);
                }
            }
            _ => self.editor.run(command),
        }
    }

    /// The key that opened the palette or a dialog closes it again.
    pub(super) fn close_with_same_key(&mut self, ui: &Ui) {
        if self.show_palette && shortcuts::take(ui, Command::Palette) {
            self.show_palette = false;
            // Otherwise, the field would still get the keys of the next frame.
            ui.memory_mut(|memory| memory.stop_text_input());
        }
        if self.shortcuts_dialog.is_some() && shortcuts::take(ui, Command::Shortcuts) {
            self.shortcuts_dialog = None;
        }
        if self.settings_dialog.is_some() && shortcuts::take(ui, Command::Settings) {
            // A number that is being typed counts once its field loses the focus. The dialog
            // needs one more frame for that.
            if let Some(id) = ui.memory(|memory| memory.focused()) {
                ui.memory_mut(|memory| memory.surrender_focus(id));
            }
            self.closes_settings = true;
        }
    }

    pub(super) fn palette(&mut self, ctx: &Context) {
        if let Some(command) = self.chosen.take() {
            self.run(ctx, command);
        }
        if !self.show_palette {
            return;
        }
        let items: Vec<_> = COMMANDS
            .iter()
            .map(|info| menus::item(&self.editor, info.command))
            .collect();
        let find = |query: &str| {
            let found = self.editor.find_commands(query, &self.recent).into_iter();
            let index = |command| items.iter().position(|item| item.action == command);
            found.filter_map(index).collect()
        };
        let (hint, empty) = ("Search actions", "No matching action");
        let result = palette(ctx, &self.theme, hint, empty, &items, find);
        self.show_palette = result == PaletteResult::Open;
        if !self.show_palette {
            // Otherwise, the field would still get the keys of the next frame.
            ctx.memory_mut(|memory| memory.stop_text_input());
        }
        if let PaletteResult::Chosen(command) = result {
            self.recent.retain(|other| *other != command);
            self.recent.insert(0, command);
            self.chosen = Some(command);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::Document;
    use eframe::App;
    use eframe::egui::{Event, Key, Modifiers, RawInput};

    #[test]
    fn the_key_that_opens_a_dialog_closes_it() {
        let ctx = Context::default();
        let theme = draftnook_ui::tokens::DARK;
        draftnook_ui::apply(&ctx, &theme, draftnook_text::INTER);
        let mut app = EditorApp::new(&ctx, theme, Document::new());
        let mut frame = eframe::Frame::_new_kittest();
        let mut press = |app: &mut EditorApp, key, modifiers| {
            for pressed in [true, false] {
                let event = Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers,
                };
                let input = RawInput {
                    events: vec![event],
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
                output.drop_without_applying_deltas();
            }
        };
        let is_open = |app: &EditorApp| {
            [
                app.show_palette,
                app.shortcuts_dialog.is_some(),
                app.settings_dialog.is_some(),
            ]
        };
        #[cfg(target_os = "macos")]
        let ctrl = Modifiers::MAC_CMD | Modifiers::COMMAND;
        #[cfg(not(target_os = "macos"))]
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for (index, key, modifiers) in [
            (0, Key::K, ctrl),
            (1, Key::F1, Modifiers::NONE),
            (2, Key::Comma, ctrl),
        ] {
            for _ in 0..2 {
                press(&mut app, key, modifiers);
                assert_eq!(is_open(&app), [0, 1, 2].map(|other| other == index));
                press(&mut app, key, modifiers);
                assert_eq!(is_open(&app), [false; 3]);
            }
        }

        // A number that somebody was typing is not lost.
        press(&mut app, Key::Comma, ctrl);
        for _ in 0..20 {
            if !ctx.text_edit_focused() {
                press(&mut app, Key::Tab, Modifiers::NONE);
            }
        }
        press(&mut app, Key::A, ctrl);
        let input = RawInput {
            events: vec![Event::Text("7".to_owned())],
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()));
        output.drop_without_applying_deltas();
        press(&mut app, Key::Comma, ctrl);
        assert_eq!(app.settings.step, 7.0);
        assert_eq!(is_open(&app), [false; 3]);
    }
}
