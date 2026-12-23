//! Connects the library with the editor in the same window.

use std::path::PathBuf;

use draftnook_doc::Document;
use draftnook_editor::Command;
use eframe::egui::{Context, Ui};
use rfd::FileDialog;

use super::EditorApp;
use super::files::{CurrentFile, Message, Next};
use crate::library_screen::{LibraryScreen, Request};
use crate::settings::Settings;
use crate::shortcuts;

impl EditorApp {
    /// Shows the library first, until a file is opened.
    pub fn start_library(&mut self, ctx: &Context, settings_path: PathBuf) {
        match Settings::load(&settings_path) {
            Ok(settings) => {
                self.settings = settings;
                self.settings_path = Some(settings_path);
            }
            // Without a path, nothing overwrites the file, so it can still be repaired.
            Err(error) => {
                let path = settings_path.display();
                let text =
                    format!("The default settings are used, because {path} is unreadable. {error}");
                self.message = Some(Message::new(text));
            }
        }
        self.library = Some(LibraryScreen::new(ctx, self.settings.library.clone()));
        self.in_library = true;
    }

    pub fn close_library(&mut self) {
        self.in_library = false;
    }

    pub(super) fn show_library(&mut self) {
        if let Some(library) = &mut self.library {
            library.refresh();
            self.in_library = true;
        }
    }

    pub(super) fn library(&mut self, ui: &mut Ui) {
        let allowed = [Command::NewFile, Command::OpenFile, Command::NewWindow];
        let mut commands = shortcuts::pressed(ui).into_iter();
        self.file_command = commands.find(|command| allowed.contains(command));
        if let Some(library) = &mut self.library {
            self.library_request = library.show(ui, &self.theme);
        }
    }

    /// Runs at the end of the frame, like everything that can open a dialog of Windows.
    pub(super) fn handle_library(&mut self, ctx: &Context, frame: &eframe::Frame) {
        match self.library_request.take() {
            Some(Request::Open(path)) => self.open(path),
            Some(Request::OpenInNewWindow(path)) => self.open_window(Some(path)),
            Some(Request::New) => self.go_on(Next::New, ctx, frame),
            Some(Request::OpenOther) => self.go_on(Next::Open, ctx, frame),
            Some(Request::UseFolder(folder)) => self.use_library(ctx, folder),
            Some(Request::ChooseFolder) => {
                if let Some(folder) = FileDialog::new().set_parent(frame).pick_folder() {
                    self.use_library(ctx, folder);
                }
            }
            Some(Request::Tell(text)) => self.message = Some(Message::new(text)),
            None => {}
        }
    }

    /// Each window is a program of its own. So a crash affects only one design.
    pub(super) fn open_window(&mut self, path: Option<PathBuf>) {
        let started = std::env::current_exe()
            .and_then(|program| std::process::Command::new(program).args(path).spawn());
        if let Err(error) = started {
            let text = format!("The window could not be opened. {error}");
            self.message = Some(Message::new(text));
        }
    }

    fn use_library(&mut self, ctx: &Context, folder: PathBuf) {
        if let Err(error) = std::fs::create_dir_all(&folder) {
            let text = format!("{} cannot be used. {error}", folder.display());
            self.message = Some(Message::new(text));
            return;
        }
        self.library = Some(LibraryScreen::new(ctx, Some(folder.clone())));
        self.settings.library = Some(folder);
        self.save_settings();
    }

    pub(super) fn save_settings(&mut self) {
        if let Some(path) = &self.settings_path
            && let Err(error) = self.settings.save(path)
        {
            let text = format!("The settings could not be saved. {error}");
            self.message = Some(Message::new(text));
        }
    }

    /// In the library, a design is a file from the start. So it saves itself, and nobody
    /// has to think of a name first.
    pub(super) fn create_design(&mut self) {
        let folder = self.library.as_ref().and_then(LibraryScreen::folder);
        let Some(folder) = folder else {
            self.show_document(Document::new(), CurrentFile::default());
            return;
        };
        let path = draftnook_library::free_path(folder, "Untitled.dnk");
        let mut document = Document::new();
        document.add_page("Page 1");
        match draftnook_file::save(&document, None, &path) {
            Ok(()) => self.open(path),
            Err(error) => {
                let text = format!("{} could not be created. {error}", path.display());
                self.message = Some(Message::new(text));
            }
        }
    }
}
