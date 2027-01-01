//! Connects the library with the editor in the same window.

use std::path::PathBuf;

use draftnook_doc::{Document, DocumentKind, Op, PageProp};
use draftnook_editor::Command;
use eframe::egui::{Context, Ui};
use rfd::FileDialog;

use super::EditorApp;
use super::files::{CurrentFile, Next};
use crate::agent_config::Client;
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
        self.ensure_active_tab();
        self.in_library = false;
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
            self.library_request = library.show(ui, &self.theme, &self.google_drive);
        }
    }

    /// Runs at the end of the frame, like everything that can open a dialog of Windows.
    pub(super) fn handle_library(&mut self, ctx: &Context, frame: &eframe::Frame) {
        match self.library_request.take() {
            Some(Request::Open(path)) => self.open(path),
            Some(Request::OpenInNewWindow(path)) => self.open_window(Some(path)),
            Some(Request::New(kind)) => self.go_on(Next::New(kind), ctx, frame),
            Some(Request::NewInDrive(kind)) => self.create_drive_file(kind),
            Some(Request::OpenOther) => self.go_on(Next::Open, ctx, frame),
            Some(Request::UseFolder(folder)) => self.use_library(ctx, folder),
            Some(Request::ChooseFolder) => self.choose_library(ctx, frame),
            Some(Request::ConnectGoogleDrive) => {
                if self.google_drive.has_oauth_app() {
                    self.drive_error = None;
                    self.google_drive.connect(ctx);
                } else {
                    self.open_settings(settings::Tab::GoogleDrive);
                }
            }
            Some(Request::CancelGoogleDriveSignIn) => {
                self.google_drive.cancel_connect();
            }
            Some(Request::RefreshDriveFiles) => {
                self.drive_error = None;
                self.google_drive.refresh_files();
            }
            Some(Request::OpenDriveFile(file)) => {
                self.drive_error = None;
                let dest = self.drive_workspace_dir();
                self.google_drive.open_file(file, dest);
            }
            Some(Request::About) => self.about_dialog = true,
            Some(Request::Settings) => self.run(ctx, Command::Settings),
            Some(Request::ToggleTheme) => self.run(ctx, Command::ToggleTheme),
            Some(Request::Tell(text)) => self.tell(text),
            None => {}
        }
        if let Some(dialog) = &mut self.settings_dialog {
            let has_saved_file = self.file.path.is_some();
            let answer = dialog.ask(
                ctx,
                &self.theme,
                &mut self.settings,
                &mut self.agents,
                &mut self.google_drive,
                has_saved_file,
            );
            let is_closed = std::mem::take(&mut self.closes_settings);
            match answer.or(is_closed.then_some(settings::Answer::Close)) {
                Some(settings::Answer::ChooseLibrary) => self.choose_library(ctx, frame),
                Some(settings::Answer::SetUpClient(client)) => {
                    let result = self.set_up_client(client);
                    if let Some(dialog) = &mut self.settings_dialog {
                        dialog.client_setup_finished(client, result);
                    }
                }
                Some(settings::Answer::SignInGoogleDrive) => {
                    self.drive_error = None;
                    self.google_drive.connect(ctx);
                }
                Some(settings::Answer::ImportGoogleDriveOAuthJson) => {
                    let picker = FileDialog::new()
                        .set_parent(frame)
                        .add_filter("Google OAuth credentials", &["json"]);
                    if let Some(path) = picker.pick_file() {
                        self.drive_error = None;
                        self.google_drive.import_oauth_json_and_connect(ctx, &path);
                    }
                }
                Some(settings::Answer::OpenGoogleCloudConsole) => {
                    self.google_drive.open_cloud_console();
                }
                Some(settings::Answer::CancelGoogleDriveSignIn) => {
                    self.google_drive.cancel_connect();
                }
                Some(settings::Answer::DisconnectGoogleDrive) => {
                    self.drive_error = None;
                    self.google_drive.disconnect();
                }
                Some(settings::Answer::SyncGoogleDriveNow) => {
                    if let Some(path) = self.file.path.clone() {
                        self.drive_error = None;
                        self.google_drive.sync_now(path);
                    }
                }
                Some(settings::Answer::Close) => {
                    self.settings_dialog = None;
                    self.save_settings();
                    self.google_drive.save_config();
                }
                None => {}
            }
            // egui ignores this when nothing changed.
            ctx.set_zoom_factor(self.settings.scale);
        }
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
        if let Err(error) = self.write_settings() {
            self.tell(format!("The settings could not be saved. {error}"));
        }
    }

    fn write_settings(&mut self) -> Result<(), draftnook_file::FileError> {
        let Some(path) = &self.settings_path else {
            return Ok(());
        };
        self.settings.save(&self.saved_settings, path)?;
        self.saved_settings = self.settings.clone();
        Ok(())
    }

    fn set_up_client(&mut self, client: Client) -> Result<(), String> {
        if self.settings_path.is_none() {
            return Err(
                "DraftNook settings are unavailable. Fix them before setting up the connection."
                    .to_owned(),
            );
        }
        self.write_settings()
            .map_err(|error| format!("DraftNook settings could not be saved. {error}"))?;
        self.agents
            .setup_client(&self.settings, client)
            .map_err(|error| format!("{} setup failed. {error}", client.name()))
    }

    /// Local staging folder for designs opened from or created inside Google Drive.
    fn drive_workspace_dir(&self) -> PathBuf {
        self.settings
            .library
            .clone()
            .or_else(|| crate::settings::data_folder().map(|dir| dir.join("drive_cache")))
            .unwrap_or_else(|| std::env::temp_dir().join("draftnook-drive"))
    }

    /// Creates a new design file and immediately queues an upload into the scoped
    /// `Draftnook` folder in Google Drive.
    fn create_drive_file(&mut self, kind: DocumentKind) {
        let dir = self.drive_workspace_dir();
        if let Err(error) = std::fs::create_dir_all(&dir) {
            self.tell(format!("{} cannot be used. {error}", dir.display()));
            return;
        }
        let path = draftnook_library::free_path(&dir, "Untitled.dnk");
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
            Ok(()) => {
                self.google_drive.sync_if_enabled(path.clone());
                self.open(path);
            }
            Err(error) => {
                let text = format!("{} could not be created. {error}", path.display());
                self.tell(text);
            }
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
            Ok(()) => {
                self.google_drive.sync_if_enabled(path.clone());
                self.open(path);
            }
            Err(error) => {
                let text = format!("{} could not be created. {error}", path.display());
                self.tell(text);
            }
        }
    }
}
