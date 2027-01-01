//! Creating, opening and saving files, and the question before unsaved work is left.
//!
//! A file that has a place on the disk is saved automatically. The app only asks if
//! there is no place yet, or if saving failed. Until then, a copy in the recovery folder
//! protects the work.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use draftnook_doc::{Document, DocumentKind};
use draftnook_editor::{Command, Editor};
use draftnook_file::{Leftover, Lock, Stamp, stamp};
use draftnook_import::FILE_ENDINGS;
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{
    ButtonKind, Icon, MessageKind, MessageResult, button, dialog, fonts, icon_button, message,
    right_end,
};
use eframe::egui::{
    Align, Align2, Area, Color32, Context, Frame, Id, Layout, Margin, Stroke, TextEdit,
    ViewportCommand, vec2,
};
use rfd::FileDialog;

use super::EditorApp;
use super::tabs::TabId;
use crate::dialogs::settings;
use crate::dialogs::tokens::TokensDialog;
use crate::editor_view::saving::recovery_text;

/// Where the document of the editor belongs on the disk.
#[derive(Default)]
pub struct CurrentFile {
    /// Unknown until the file is saved for the first time.
    pub(super) path: Option<PathBuf>,
    /// The place in the history that was saved last.
    pub(super) saved: u64,
    /// The state of the file after we read or wrote it.
    pub(super) stamp: Option<Stamp>,
    /// Keeps other windows from opening the same file.
    pub(super) lock: Option<Lock>,
}

impl CurrentFile {
    pub(super) fn is_changed(&self, editor: &Editor) -> bool {
        self.saved != editor.position()
    }

    /// Whether another program has written to the file.
    pub(super) fn is_changed_on_disk(&self) -> bool {
        let now = self.path.as_deref().and_then(stamp);
        // A deleted file is no conflict. Saving creates it again.
        now.is_some() && now != self.stamp
    }

    pub fn has_path(&self) -> bool {
        self.path.is_some()
    }

    pub fn name(&self) -> String {
        let name = self.path.as_deref().and_then(Path::file_stem);
        name.map_or("Untitled".to_owned(), |name| {
            name.to_string_lossy().into_owned()
        })
    }

    fn title(&self, editor: &Editor) -> String {
        let marker = if self.is_changed(editor) { "*" } else { "" };
        format!("{}{marker} – DraftNook", self.name())
    }
}

pub struct Message {
    pub(super) kind: MessageKind,
    pub(super) text: String,
    /// Offers to save somewhere else.
    pub(super) save_as: bool,
}

impl Message {
    pub fn new(text: String) -> Self {
        Self {
            kind: MessageKind::Problem,
            text,
            save_as: false,
        }
    }

    pub fn success(text: String) -> Self {
        Self {
            kind: MessageKind::Success,
            ..Self::new(text)
        }
    }
}

impl EditorApp {
    pub(super) fn tell(&mut self, problem: impl Into<String>) {
        self.message = Some(Message::new(problem.into()));
    }
}

pub enum Question {
    Unsaved(Next),
    ChangedOnDisk,
    Recover(Leftover),
    /// Another window has this file.
    InUse(PathBuf),
}

/// What happens after the question about unsaved changes.
#[derive(Clone, Copy, PartialEq)]
pub enum Next {
    New(DocumentKind),
    Open,
    CloseTab(TabId),
    Quit,
}

#[derive(Clone, Copy)]
enum Answer {
    Save,
    SaveAs,
    Discard,
    Overwrite,
    Reload,
    Recover,
    OpenCopy,
    Cancel,
}

impl EditorApp {
    /// Runs at the end of each frame, because the file dialogs of Windows need the
    /// window and stop everything else.
    pub(super) fn handle_files(&mut self, ctx: &Context, frame: &eframe::Frame) {
        match self.file_command.take() {
            Some(Command::NewFile) => {
                self.leave_current_tab(Next::New(DocumentKind::Design), ctx, frame);
            }
            Some(Command::NewBoard) => {
                self.leave_current_tab(Next::New(DocumentKind::Board), ctx, frame);
            }
            Some(Command::NewDeck) => {
                self.leave_current_tab(Next::New(DocumentKind::Deck), ctx, frame);
            }
            Some(Command::OpenFile) => self.leave_current_tab(Next::Open, ctx, frame),
            Some(Command::ShowLibrary) => self.show_pinned_home(),
            Some(Command::NewWindow) => self.open_window(None),
            Some(Command::Save) => _ = self.save(frame),
            Some(Command::SaveAs) => _ = self.save_as(frame),
            Some(Command::PublishLibrary) => self.start_publishing(frame),
            Some(Command::ImportVariables) => {
                let dialog = FileDialog::new().set_parent(frame);
                let dialog = dialog.add_filter("Design tokens", &["json", "tokens"]);
                if let Some(paths) = dialog.pick_files() {
                    self.read_tokens(&paths);
                }
            }
            Some(Command::PlaceImage) => {
                let dialog = FileDialog::new().set_parent(frame);
                let dialog = dialog.add_filter("Images and SVG", FILE_ENDINGS);
                if let Some(paths) = dialog.pick_files() {
                    self.importer.read_files(ctx, paths, None);
                }
            }
            _ => {}
        }
        let wants_close = ctx.input(|input| input.viewport().close_requested());
        if wants_close && !self.quitting && !self.prepare_quit() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        self.show_dialogs(ctx, frame);
        self.save_automatically(ctx);
        self.handle_library(ctx, frame);
        let title = match self.in_library {
            true => "DraftNook".to_owned(),
            false => self.file.title(&self.editor),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn show_dialogs(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if let Some(question) = self.question.take() {
            self.ask(question, ctx, frame);
        } else if let Some(fonts) = &mut self.missing_fonts
            && fonts.ask(ctx, &self.theme, &mut self.editor)
        {
            self.missing_fonts = None;
        }
        let (theme, editor) = (&self.theme, &mut self.editor);
        if self.about_dialog && crate::dialogs::about::show(ctx, theme) {
            self.about_dialog = false;
        }
        self.shortcuts_dialog
            .take_if(|dialog| dialog.show(ctx, theme));
        self.tokens_dialog
            .take_if(|dialog| dialog.show(ctx, theme, editor));
        if let Some(deleting) = &self.deleting
            && let Some(answer) = deleting.ask(ctx, &self.theme, &mut self.editor)
        {
            self.deleting = None;
            if answer == crate::dialogs::deleting::Answer::ShowLayers {
                self.variables = None;
            }
        }
        self.sharing(ctx, frame);
        let (theme, editor) = (&self.theme, &mut self.editor);
        self.renaming_dialog
            .take_if(|dialog| dialog.show(ctx, theme, editor));
        self.simplify_dialog
            .take_if(|dialog| dialog.show(ctx, theme, editor));
        let document = self.editor.document();
        let exported = self
            .exporter
            .show(ctx, &self.theme, frame, document, &self.fonts);
        if let Some(result) = exported {
            self.message = Some(match result {
                Ok(text) => Message::success(text),
                Err(text) => Message::new(text),
            });
        }
        if let Some(Message {
            kind,
            text,
            save_as,
        }) = &self.message
        {
            let action = save_as.then_some("Save as");
            match message(ctx, &self.theme, *kind, text, action) {
                MessageResult::Open => {}
                MessageResult::Closed => self.message = None,
                MessageResult::Action => _ = self.save_as(frame),
            }
        }
        self.show_drive_error(ctx);
    }

    /// Fixed error banner inside the editor whenever Google Drive sync fails.
    fn show_drive_error(&mut self, ctx: &Context) {
        let Some(error) = self.drive_error.clone() else {
            return;
        };
        let top_offset = if self.message.is_some() {
            84.0
        } else {
            space::L
        };
        let mut close = false;
        let mut open_drive = false;
        Area::new(Id::unique("drive_error"))
            .anchor(Align2::CENTER_TOP, vec2(0.0, top_offset))
            .show(ctx, |ui| {
                let frame = Frame::new()
                    .fill(self.theme.surface_panel)
                    .stroke(Stroke::new(1.0, self.theme.status_danger))
                    .corner_radius(radius::MENU)
                    .shadow(self.theme.shadow())
                    .inner_margin(Margin::same(space::S as i8));
                frame.show(ui, |ui| {
                    ui.set_max_width(520.0);
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            right_end(ui, |ui| {
                                if button(ui, &self.theme, "Google Drive…", ButtonKind::Secondary)
                                    .clicked()
                                {
                                    open_drive = true;
                                }
                                if icon_button(ui, &self.theme, Icon::X, "Dismiss", None, false)
                                    .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                            Frame::new()
                                .inner_margin(Margin::symmetric(0, space::XS as i8))
                                .show(ui, |ui| {
                                    ui.label(
                                        fonts::icon(Icon::Info, fonts::size::ICON)
                                            .color(self.theme.status_danger),
                                    );
                                    let mut text = error.as_str();
                                    ui.add(
                                        TextEdit::multiline(&mut text)
                                            .frame(Frame::NONE)
                                            .background_color(Color32::TRANSPARENT)
                                            .desired_rows(1)
                                            .desired_width(f32::INFINITY)
                                            .text_color(self.theme.text_primary),
                                    );
                                });
                        });
                    });
                });
            });
        if close {
            self.drive_error = None;
        }
        if open_drive {
            self.open_settings(settings::Tab::GoogleDrive);
        }
    }

    /// Guards replacing the currently active design tab (like navigating a browser tab).
    fn leave_current_tab(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        if !self.has_mounted_tab() || self.is_safe_to_leave() {
            self.go_on(next, ctx, frame);
        } else {
            self.question = Some(Question::Unsaved(next));
        }
    }

    /// Saves if that is possible without a question.
    pub(super) fn is_safe_to_leave(&mut self) -> bool {
        if !self.file.is_changed(&self.editor) {
            return true;
        }
        let path = self.file.path.clone();
        path.is_some_and(|path| self.save_to(path))
    }

    /// Puts the question back as long as there is no answer.
    fn ask(&mut self, question: Question, ctx: &Context, frame: &eframe::Frame) {
        const SECONDARY: ButtonKind = ButtonKind::Secondary;
        let (title, text, choices) = match &question {
            Question::Unsaved(_) => (
                format!("Save changes to {}?", self.file.name()),
                "If you do not save, the changes since the last save are lost.".to_owned(),
                vec![
                    (Answer::Save, "Save", ButtonKind::Primary),
                    (Answer::Discard, "Discard", ButtonKind::Danger),
                    (Answer::Cancel, "Cancel", SECONDARY),
                ],
            ),
            Question::ChangedOnDisk => (
                format!("{} was changed by another program", self.file.name()),
                "Overwrite it with your version, or reload it and lose your changes since \
                 the last save."
                    .to_owned(),
                vec![
                    (Answer::SaveAs, "Save as…", ButtonKind::Primary),
                    (Answer::Overwrite, "Overwrite", ButtonKind::Danger),
                    (Answer::Reload, "Reload", ButtonKind::Danger),
                    (Answer::Cancel, "Not now", SECONDARY),
                ],
            ),
            Question::InUse(path) => (
                format!(
                    "{} is open in another window",
                    draftnook_library::name(path)
                ),
                "Two windows would overwrite each other. A copy starts with what was saved \
                 last."
                    .to_owned(),
                vec![
                    (Answer::OpenCopy, "Open as copy", ButtonKind::Primary),
                    (Answer::Cancel, "Cancel", SECONDARY),
                ],
            ),
            Question::Recover(leftover) => (
                "Recover your work?".to_owned(),
                recovery_text(leftover, SystemTime::now()),
                vec![
                    (Answer::Recover, "Open recovered copy", ButtonKind::Primary),
                    (Answer::Discard, "Delete it", ButtonKind::Danger),
                    (Answer::Cancel, "Not now", SECONDARY),
                ],
            ),
        };
        let Some(answer) = dialog(ctx, &self.theme, &title, &text, &choices) else {
            self.question = Some(question);
            return;
        };
        match (question, answer) {
            (Question::Unsaved(Next::CloseTab(id)), Answer::Save) => {
                if self.save(frame) {
                    self.close_tab_discard(id);
                    self.drain_pending_close();
                } else {
                    self.pending_close.clear();
                }
            }
            (Question::Unsaved(Next::CloseTab(id)), Answer::Discard) => {
                self.close_tab_discard(id);
                self.drain_pending_close();
            }
            (Question::Unsaved(Next::Quit), Answer::Save) => {
                if self.save(frame) && self.prepare_quit() {
                    self.go_on(Next::Quit, ctx, frame);
                }
            }
            (Question::Unsaved(Next::Quit), Answer::Discard) => {
                if let Some(id) = self.active_tab {
                    self.close_tab_discard(id);
                } else {
                    self.file.saved = self.editor.position();
                }
                if self.prepare_quit() {
                    self.go_on(Next::Quit, ctx, frame);
                }
            }
            (Question::Unsaved(next), Answer::Save) => {
                if self.save(frame) {
                    self.go_on(next, ctx, frame);
                }
            }
            (Question::Unsaved(next), Answer::Discard) => self.go_on(next, ctx, frame),
            (Question::Unsaved(_), Answer::Cancel) => self.pending_close.clear(),
            (Question::ChangedOnDisk, Answer::SaveAs) => _ = self.save_as(frame),
            (Question::ChangedOnDisk, Answer::Overwrite) => {
                if let Some(path) = self.file.path.clone() {
                    self.write(path);
                }
            }
            (Question::ChangedOnDisk, Answer::Reload) => {
                if let Some(path) = self.file.path.clone() {
                    self.reload_active(path);
                }
            }
            (Question::InUse(path), Answer::OpenCopy) => {
                match draftnook_library::duplicate(&path) {
                    Ok(copy) => self.open(copy),
                    Err(error) => self.tell(error.to_string()),
                }
            }
            (Question::Recover(leftover), Answer::Recover) => self.recover(leftover),
            (Question::Recover(leftover), Answer::Discard) => {
                leftover.recovery.remove();
                if let Some(path) = leftover.original {
                    self.open(path);
                }
            }
            _ => {}
        }
    }

    fn read_tokens(&mut self, paths: &[PathBuf]) {
        match TokensDialog::read(paths, &self.editor) {
            Ok(dialog) => self.tokens_dialog = Some(dialog),
            Err(error) => self.tell(error),
        }
    }

    pub(super) fn go_on(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        match next {
            Next::New(kind) => self.create_file(kind),
            Next::Open => {
                if let Some(path) = file_dialog(frame).pick_file() {
                    self.open(path);
                }
            }
            Next::CloseTab(id) => {
                self.close_tab_discard(id);
                self.drain_pending_close();
            }
            Next::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    pub fn open(&mut self, path: PathBuf) {
        if let Some(existing) = self.find_tab_by_path(&path) {
            self.focus_existing_tab(existing);
            return;
        }
        let Ok(lock) = Lock::take(&path) else {
            self.question = Some(Question::InUse(path));
            return;
        };
        match draftnook_file::open(&path) {
            Ok(document) => {
                let file = CurrentFile {
                    stamp: stamp(&path),
                    path: Some(path),
                    saved: 0,
                    lock,
                };
                let library = self.library.as_mut();
                let path = file.path.as_deref();
                let problem = library
                    .zip(path)
                    .and_then(|(library, path)| library.opened(path));
                self.open_in_current_or_new_tab(document, file);
                self.library_request = problem;
            }
            Err(error) => {
                let text = format!("{} could not be opened. {error}", path.display());
                self.tell(text);
            }
        }
    }

    fn reload_active(&mut self, path: PathBuf) {
        let lock = self.file.lock.take();
        match draftnook_file::open(&path) {
            Ok(document) => {
                let file = CurrentFile {
                    stamp: stamp(&path),
                    path: Some(path),
                    saved: 0,
                    lock,
                };
                self.replace_active_tab(document, file);
            }
            Err(error) => {
                self.file.lock = lock;
                let text = format!("{} could not be opened. {error}", path.display());
                self.tell(text);
            }
        }
    }

    pub(super) fn show_document(&mut self, document: Document, file: CurrentFile) {
        self.open_in_current_or_new_tab(document, file);
    }
}

pub(super) fn file_dialog(frame: &eframe::Frame) -> FileDialog {
    FileDialog::new()
        .set_parent(frame)
        .add_filter("DraftNook design", &["dnk"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;

    #[test]
    fn the_marker_follows_changes_and_undo() {
        let mut editor = Editor::new(sample::cards(5));
        let node = editor.scene().items[0].node;
        let mut file = CurrentFile::default();
        assert_eq!(file.title(&editor), "Untitled – DraftNook");
        editor.rename(node, "First");
        assert_eq!(file.title(&editor), "Untitled* – DraftNook");
        file.saved = editor.position();
        file.path = Some("C:/designs/app.v2.dnk".into());
        assert_eq!(file.title(&editor), "app.v2 – DraftNook");
        editor.run(Command::Undo);
        assert!(file.is_changed(&editor));
        editor.run(Command::Redo);
        assert!(!file.is_changed(&editor));
        // The same number of steps, but a different change.
        editor.run(Command::Undo);
        editor.rename(node, "Second");
        assert!(file.is_changed(&editor));
    }
}
