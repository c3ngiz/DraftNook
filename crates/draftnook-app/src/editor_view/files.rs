//! Creating, opening and saving files, and the question before unsaved work is left.
//!
//! A file that has a place on the disk is saved automatically. The app only asks if
//! there is no place yet, or if saving failed. Until then, a copy in the recovery folder
//! protects the work.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use draftnook_doc::{Document, DocumentKind};
use draftnook_editor::{Command, Editor};
use draftnook_file::{InUse, Leftover, Lock, Recovery, Stamp, stamp};
use draftnook_import::FILE_ENDINGS;
use draftnook_ui::{ButtonKind, MessageKind, MessageResult, dialog, message};
use eframe::egui::{Context, ViewportCommand};
use rfd::FileDialog;

use super::EditorApp;
use crate::ago::ago;
use crate::layer_tree::LayerTree;
use crate::page_list::PageList;
use crate::saver::{Saved, Target, Timer};
use crate::tokens_dialog::TokensDialog;

/// Where the document of the editor belongs on the disk.
#[derive(Default)]
pub struct CurrentFile {
    /// Unknown until the file is saved for the first time.
    path: Option<PathBuf>,
    /// The place in the history that was saved last.
    saved: u64,
    /// The state of the file after we read or wrote it.
    stamp: Option<Stamp>,
    /// Keeps other windows from opening the same file.
    lock: Option<Lock>,
}

impl CurrentFile {
    fn is_changed(&self, editor: &Editor) -> bool {
        self.saved != editor.position()
    }

    /// Whether another program has written to the file.
    fn is_changed_on_disk(&self) -> bool {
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
    kind: MessageKind,
    text: String,
    /// Offers to save somewhere else.
    save_as: bool,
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
    Library,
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
                self.leave(Next::New(DocumentKind::Design), ctx, frame);
            }
            Some(Command::NewBoard) => {
                self.leave(Next::New(DocumentKind::Board), ctx, frame);
            }
            Some(Command::NewDeck) => self.leave(Next::New(DocumentKind::Deck), ctx, frame),
            Some(Command::OpenFile) => self.leave(Next::Open, ctx, frame),
            Some(Command::ShowLibrary) => self.leave(Next::Library, ctx, frame),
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
        if wants_close && !self.quitting && !self.is_safe_to_leave() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.question = Some(Question::Unsaved(Next::Quit));
        }
        if let Some(question) = self.question.take() {
            self.ask(question, ctx, frame);
        } else if let Some(fonts) = &mut self.missing_fonts
            && fonts.ask(ctx, &self.theme, &mut self.editor)
        {
            self.missing_fonts = None;
        }
        if let Some(dialog) = &mut self.shortcuts_dialog
            && dialog.show(ctx, &self.theme)
        {
            self.shortcuts_dialog = None;
        }
        if let Some(dialog) = &self.tokens_dialog
            && dialog.show(ctx, &self.theme, &mut self.editor)
        {
            self.tokens_dialog = None;
        }
        if let Some(deleting) = &self.deleting
            && let Some(answer) = deleting.ask(ctx, &self.theme, &mut self.editor)
        {
            self.deleting = None;
            if answer == crate::deleting::Answer::ShowLayers {
                self.variables = None;
            }
        }
        self.sharing(ctx, frame);
        if let Some(dialog) = &mut self.renaming_dialog
            && dialog.show(ctx, &self.theme, &mut self.editor)
        {
            self.renaming_dialog = None;
        }
        if let Some(dialog) = &mut self.simplify_dialog
            && dialog.show(ctx, &self.theme, &mut self.editor)
        {
            self.simplify_dialog = None;
        }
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

    fn save_automatically(&mut self, ctx: &Context) {
        while let Some(saved) = self.saver.next_result() {
            self.after_saving(saved);
        }
        // The state of the file is known again when the save is finished.
        if self.saver.is_busy() {
            return;
        }
        let now = ctx.input(|input| input.time);
        let position = self.editor.position();
        let is_changed = self.file.is_changed(&self.editor);
        if self.save_timer.is_due(position, is_changed, now) {
            match self.file.path.clone() {
                None => self.save_copy(),
                Some(_) if self.file.is_changed_on_disk() => {
                    self.save_copy();
                    self.question.get_or_insert(Question::ChangedOnDisk);
                }
                Some(path) => self.hand_over(Target::File(path)),
            }
        } else if let Some(remaining) = self.save_timer.remaining(now) {
            // Without input, nothing else would wake the window up.
            ctx.request_repaint_after(Duration::from_secs_f64(remaining));
        }
    }

    fn hand_over(&mut self, target: Target) {
        let document = self.editor.source().clone();
        self.saver.save(document, target, self.editor.position());
    }

    fn save_copy(&mut self) {
        if let Some(recovery) = &self.recovery {
            self.hand_over(Target::Recovery {
                path: recovery.path().to_owned(),
                original: self.file.path.clone(),
            });
        }
    }

    fn leave(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        if self.is_safe_to_leave() {
            self.go_on(next, ctx, frame);
        } else {
            self.question = Some(Question::Unsaved(next));
        }
    }

    /// Saves if that is possible without a question.
    fn is_safe_to_leave(&mut self) -> bool {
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
            (Question::Unsaved(next), Answer::Save) => {
                if self.save(frame) {
                    self.go_on(next, ctx, frame);
                }
            }
            (Question::Unsaved(next), Answer::Discard) => self.go_on(next, ctx, frame),
            (Question::ChangedOnDisk, Answer::SaveAs) => _ = self.save_as(frame),
            (Question::ChangedOnDisk, Answer::Overwrite) => {
                if let Some(path) = self.file.path.clone() {
                    self.write(path);
                }
            }
            (Question::ChangedOnDisk, Answer::Reload) => {
                if let Some(path) = self.file.path.clone() {
                    self.open(path);
                }
            }
            (Question::InUse(path), Answer::OpenCopy) => {
                match draftnook_library::duplicate(&path) {
                    Ok(copy) => self.open(copy),
                    Err(error) => self.message = Some(Message::new(error.to_string())),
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

    /// From now on, unsaved work is protected. Asks about work that an earlier crash left.
    pub fn start_recovery(&mut self, folder: &Path) {
        self.question = Leftover::find(folder).map(Question::Recover);
        match Recovery::new(folder) {
            Ok(recovery) => self.recovery = Some(recovery),
            Err(error) => {
                let text = format!("Unsaved work cannot be recovered after a crash. {error}");
                self.message = Some(Message::new(text));
            }
        }
    }

    fn recover(&mut self, leftover: Leftover) {
        let document = match draftnook_file::open(leftover.recovery.path()) {
            Ok(document) => document,
            Err(error) => {
                let text = format!("The copy could not be opened. {error}");
                self.message = Some(Message::new(text));
                return;
            }
        };
        let lock = leftover.original.as_deref().map(Lock::take);
        // If another window has the file now, the work gets a new place.
        let original = leftover
            .original
            .filter(|_| !matches!(lock, Some(Err(InUse))));
        let file = CurrentFile {
            stamp: original.as_deref().and_then(stamp),
            lock: lock.and_then(Result::ok).flatten(),
            path: original,
            // No position of a new history, so the document counts as unsaved.
            saved: u64::MAX,
        };
        self.show_document(document, file);
        // The copy must stay until the work is saved, so this app takes it over.
        if let Some(unused) = self.recovery.replace(leftover.recovery) {
            unused.remove();
        }
    }

    fn read_tokens(&mut self, paths: &[PathBuf]) {
        match TokensDialog::read(paths, &self.editor) {
            Ok(dialog) => self.tokens_dialog = Some(dialog),
            Err(error) => self.message = Some(Message::new(error)),
        }
    }

    pub(super) fn go_on(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        match next {
            Next::New(kind) => self.create_file(kind),
            Next::Library => {
                self.show_document(Document::new(), CurrentFile::default());
                self.show_library();
            }
            Next::Open => {
                if let Some(path) = file_dialog(frame).pick_file() {
                    self.open(path);
                }
            }
            Next::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    pub fn open(&mut self, path: PathBuf) {
        let is_same = self.file.path.as_deref() == Some(&path);
        let lock = match is_same {
            true => Ok(self.file.lock.take()),
            false => Lock::take(&path),
        };
        let Ok(lock) = lock else {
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
                self.show_document(document, file);
                self.library_request = problem;
            }
            Err(error) => {
                if is_same {
                    self.file.lock = lock;
                }
                let text = format!("{} could not be opened. {error}", path.display());
                self.message = Some(Message::new(text));
            }
        }
    }

    pub(super) fn show_document(&mut self, document: Document, file: CurrentFile) {
        // A late result must not be mistaken for one of the new document.
        self.saver.finish();
        if let Some(recovery) = &self.recovery {
            recovery.clear();
        }
        self.save_timer = Timer::default();
        self.editor = Editor::with_fonts(document, Arc::clone(&self.fonts));
        self.file = file;
        self.fonts_checked = false;
        self.missing_fonts = None;
        self.deleting = None;
        self.renaming_dialog = None;
        self.simplify_dialog = None;
        self.message = None;
        self.page_list = PageList::default();
        self.layer_tree = LayerTree::default();
        self.renaming = None;
        self.in_library = false;
    }

    /// Returns whether the document is saved now.
    pub(super) fn save(&mut self, frame: &eframe::Frame) -> bool {
        match self.file.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(frame),
        }
    }

    fn save_as(&mut self, frame: &eframe::Frame) -> bool {
        let dialog = file_dialog(frame).set_file_name(self.file.name());
        let Some(path) = dialog.save_file() else {
            return false;
        };
        if self.file.path.as_deref() == Some(&path) {
            return self.write(path);
        }
        let Ok(lock) = Lock::take(&path) else {
            let text = format!("{} is open in another window.", path.display());
            self.message = Some(Message::new(text));
            return false;
        };
        let is_saved = self.write(path);
        if is_saved {
            self.file.lock = lock;
        }
        is_saved
    }

    /// Saves in the place of the file, unless another program has changed it.
    fn save_to(&mut self, path: PathBuf) -> bool {
        self.finish_saving();
        if self.file.is_changed_on_disk() {
            self.question = Some(Question::ChangedOnDisk);
            return false;
        }
        self.write(path)
    }

    fn write(&mut self, path: PathBuf) -> bool {
        self.hand_over(Target::File(path));
        self.finish_saving();
        !self.file.is_changed(&self.editor)
    }

    fn finish_saving(&mut self) {
        for saved in self.saver.finish() {
            self.after_saving(saved);
        }
    }

    fn after_saving(&mut self, saved: Saved) {
        let Saved {
            target,
            position,
            result,
        } = saved;
        self.message = match (target, result) {
            (Target::File(path), Ok(stamp)) => {
                self.file.path = Some(path);
                self.file.saved = position;
                self.file.stamp = stamp;
                if let Some(recovery) = &self.recovery {
                    recovery.clear();
                }
                None
            }
            (Target::File(path), Err(error)) => {
                self.save_copy();
                let text = format!("{} could not be saved. {error}", path.display());
                Some(Message {
                    save_as: true,
                    ..Message::new(text)
                })
            }
            (Target::Recovery { .. }, Err(error)) => {
                let text = format!("The recovery copy could not be saved. {error}");
                Some(Message {
                    save_as: true,
                    ..Message::new(text)
                })
            }
            (Target::Recovery { .. }, Ok(_)) => return,
        };
    }
}

fn recovery_text(leftover: &Leftover, now: SystemTime) -> String {
    let path = leftover.original.as_deref();
    let name = path.map_or("an unsaved file".to_owned(), |path| {
        path.display().to_string()
    });
    let recovered = ago(leftover.recovered_at, now);
    let saved = match leftover.saved_at {
        Some(time) => format!("saved {}", ago(time, now)),
        None => "never saved".to_owned(),
    };
    format!(
        "DraftNook ended unexpectedly while you worked on {name}. The recovered copy was \
         made {recovered}. The file itself was {saved}."
    )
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
