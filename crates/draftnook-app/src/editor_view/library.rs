//! Connects the library with the editor in the same window.

use std::path::PathBuf;

use draftnook_doc::{Document, DocumentKind, Op, PageProp};
use draftnook_editor::Command;
use eframe::egui::{Context, Ui};
use rfd::FileDialog;

use super::EditorApp;
use super::files::{CurrentFile, Next};
use crate::dialogs::settings;
use crate::screens::library::{LibraryScreen, Request};
use crate::settings::Settings;
use crate::shortcuts;

impl EditorApp {
    /// Shows the library first, until a file is opened.
    pub fn start_library(&mut self, ctx: &Context, settings_path: PathBuf) {
        match Settings::load(&settings_path) {
            Ok(settings) => {
                self.saved_settings = settings.clone();
                self.settings = settings;
                self.settings_path = Some(settings_path);
            }
            // Without a path, nothing overwrites the file, so it can still be repaired.
            Err(error) => {
                let path = settings_path.display();
                let text =
                    format!("The default settings are used, because {path} is unreadable. {error}");
                self.tell(text);
            }
        }
        ctx.set_zoom_factor(self.settings.scale);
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
        let allowed = [
            Command::NewFile,
            Command::NewBoard,
            Command::NewDeck,
            Command::OpenFile,
            Command::NewWindow,
            Command::Settings,
        ];
        let mut commands = shortcuts::pressed(ui).into_iter();
        match commands.find(|command| allowed.contains(command)) {
            Some(Command::Settings) => self.run(ui.ctx(), Command::Settings),
            command => self.file_command = command,
        }
        if let Some(library) = &mut self.library {
            self.library_request = library.show(ui, &self.theme);
        }
    }

    /// Runs at the end of the frame, like everything that can open a dialog of Windows.
    pub(super) fn handle_library(&mut self, ctx: &Context, frame: &eframe::Frame) {
        match self.library_request.take() {
            Some(Request::Open(path)) => self.open(path),
            Some(Request::OpenInNewWindow(path)) => self.open_window(Some(path)),
            Some(Request::New(kind)) => self.go_on(Next::New(kind), ctx, frame),
            Some(Request::OpenOther) => self.go_on(Next::Open, ctx, frame),
            Some(Request::UseFolder(folder)) => self.use_library(ctx, folder),
            Some(Request::ChooseFolder) => self.choose_library(ctx, frame),
            Some(Request::Settings) => self.run(ctx, Command::Settings),
            Some(Request::ToggleTheme) => self.run(ctx, Command::ToggleTheme),
            Some(Request::Tell(text)) => self.tell(text),
            None => {}
        }
        let Some(dialog) = &mut self.settings_dialog else {
            return;
        };
        let answer = dialog.ask(ctx, &self.theme, &mut self.settings, &mut self.agents);
        let is_closed = std::mem::take(&mut self.closes_settings);
        match answer.or(is_closed.then_some(settings::Answer::Close)) {
            Some(settings::Answer::ChooseLibrary) => self.choose_library(ctx, frame),
            Some(settings::Answer::Close) => {
                self.settings_dialog = None;
                self.save_settings();
            }
            None => {}
        }
        // egui ignores this when nothing changed.
        ctx.set_zoom_factor(self.settings.scale);
    }

    fn choose_library(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if let Some(folder) = FileDialog::new().set_parent(frame).pick_folder() {
            self.use_library(ctx, folder);
        }
    }

    /// Each window is a program of its own. So a crash affects only one design.
    pub(super) fn open_window(&mut self, path: Option<PathBuf>) {
        let started = std::env::current_exe()
            .and_then(|program| std::process::Command::new(program).args(path).spawn());
        if let Err(error) = started {
            let text = format!("The window could not be opened. {error}");
            self.tell(text);
        }
    }

    fn use_library(&mut self, ctx: &Context, folder: PathBuf) {
        if let Err(error) = std::fs::create_dir_all(&folder) {
            let text = format!("{} cannot be used. {error}", folder.display());
            self.tell(text);
            return;
        }
        self.library = Some(LibraryScreen::new(ctx, Some(folder.clone())));
        self.settings.library = Some(folder);
        self.save_settings();
    }

    pub(super) fn save_settings(&mut self) {
        let Some(path) = &self.settings_path else {
            return;
        };
        match self.settings.save(&self.saved_settings, path) {
            Ok(()) => self.saved_settings = self.settings.clone(),
            Err(error) => self.tell(format!("The settings could not be saved. {error}")),
        }
    }

    /// In the library, a design is a file from the start. So it saves itself, and nobody
    /// has to think of a name first.
    pub(super) fn create_file(&mut self, kind: DocumentKind) {
        let folder = self.library.as_ref().and_then(LibraryScreen::folder);
        let Some(folder) = folder else {
            self.show_document(Document::of_kind(kind), CurrentFile::default());
            return;
        };
        let path = draftnook_library::free_path(folder, "Untitled.dnk");
        let mut document = Document::of_kind(kind);
        let page = document.add_page("Page 1");
        let op = Op::SetPage {
            page,
            prop: PageProp::Background(self.settings.canvas),
        };
        if let Err(error) = document.apply(op).and_then(|_| document.tidy_slides()) {
            self.tell(error.to_string());
            return;
        }
        match draftnook_file::save(&document, None, &path) {
            Ok(()) => self.open(path),
            Err(error) => {
                let text = format!("{} could not be created. {error}", path.display());
                self.tell(text);
            }
        }
    }
}
