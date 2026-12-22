//! Creating, opening and saving files, and the question before unsaved work is left.
//!
//! A file that has a place on the disk is saved automatically. The app only asks if
//! there is no place yet, or if saving failed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use draftnook_doc::Document;
use draftnook_editor::{Command, Editor};
use draftnook_ui::{ButtonKind, MessageResult, dialog, message};
use eframe::egui::{Context, ViewportCommand};
use rfd::FileDialog;

use super::EditorApp;
use crate::layer_tree::LayerTree;
use crate::page_list::PageList;
use crate::saver::{Saved, Timer};

/// Where the document of the editor belongs on the disk.
#[derive(Default)]
pub struct CurrentFile {
    /// Unknown until the file is saved for the first time.
    path: Option<PathBuf>,
    /// The place in the history that was saved last.
    saved: u64,
}

impl CurrentFile {
    fn is_changed(&self, editor: &Editor) -> bool {
        self.saved != editor.position()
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
    text: String,
    /// Offers to save somewhere else.
    save_as: bool,
}

/// What happens after the question about unsaved changes.
#[derive(Clone, Copy, PartialEq)]
pub enum Next {
    New,
    Open,
    Quit,
}

#[derive(Clone, Copy)]
enum Answer {
    Save,
    Discard,
    Cancel,
}

impl EditorApp {
    /// Runs at the end of each frame, because the file dialogs of Windows need the
    /// window and stop everything else.
    pub(super) fn handle_files(&mut self, ctx: &Context, frame: &eframe::Frame) {
        match self.file_command.take() {
            Some(Command::NewFile) => self.leave(Next::New, ctx, frame),
            Some(Command::OpenFile) => self.leave(Next::Open, ctx, frame),
            Some(Command::Save) => _ = self.save(frame),
            Some(Command::SaveAs) => _ = self.save_as(frame),
            _ => {}
        }
        let wants_close = ctx.input(|input| input.viewport().close_requested());
        if wants_close && !self.quitting && !self.is_safe_to_leave() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.question = Some(Next::Quit);
        }
        if let Some(next) = self.question {
            self.ask(next, ctx, frame);
        }
        if let Some(Message { text, save_as }) = &self.message {
            match message(ctx, &self.theme, text, save_as.then_some("Save as")) {
                MessageResult::Open => {}
                MessageResult::Closed => self.message = None,
                MessageResult::Action => _ = self.save_as(frame),
            }
        }
        self.save_automatically(ctx);
        let title = self.file.title(&self.editor);
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn save_automatically(&mut self, ctx: &Context) {
        while let Some(saved) = self.saver.next_result() {
            self.after_saving(saved);
        }
        let Some(path) = &self.file.path else {
            return;
        };
        let now = ctx.input(|input| input.time);
        let position = self.editor.position();
        let is_changed = self.file.is_changed(&self.editor);
        if self.save_timer.is_due(position, is_changed, now) {
            let document = self.editor.document().clone();
            self.saver.save(document, path.clone(), position);
        } else if let Some(remaining) = self.save_timer.remaining(now) {
            // Without input, nothing else would wake the window up.
            ctx.request_repaint_after(Duration::from_secs_f64(remaining));
        }
    }

    fn leave(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        if self.is_safe_to_leave() {
            self.go_on(next, ctx, frame);
        } else {
            self.question = Some(next);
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

    fn ask(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        let title = format!("Save changes to {}?", self.file.name());
        let text = "If you do not save, the changes since the last save are lost.";
        let choices = [
            (Answer::Save, "Save", ButtonKind::Primary),
            (Answer::Discard, "Discard", ButtonKind::Danger),
            (Answer::Cancel, "Cancel", ButtonKind::Secondary),
        ];
        let Some(answer) = dialog(ctx, &self.theme, &title, text, &choices) else {
            return;
        };
        self.question = None;
        let go_on = match answer {
            Answer::Save => self.save(frame),
            Answer::Discard => true,
            Answer::Cancel => false,
        };
        if go_on {
            self.go_on(next, ctx, frame);
        }
    }

    fn go_on(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        match next {
            Next::New => self.show_document(Document::new(), CurrentFile::default()),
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
        match draftnook_file::open(&path) {
            Ok(document) => {
                let path = Some(path);
                self.show_document(document, CurrentFile { path, saved: 0 });
            }
            Err(error) => {
                let text = format!("{} could not be opened. {error}", path.display());
                self.message = Some(Message {
                    text,
                    save_as: false,
                });
            }
        }
    }

    fn show_document(&mut self, document: Document, file: CurrentFile) {
        // A late result must not be mistaken for one of the new document.
        self.saver.finish();
        self.save_timer = Timer::default();
        self.editor = Editor::new(document);
        self.file = file;
        self.message = None;
        self.page_list = PageList::default();
        self.layer_tree = LayerTree::default();
        self.renaming = None;
    }

    /// Returns whether the document is saved now.
    fn save(&mut self, frame: &eframe::Frame) -> bool {
        match self.file.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(frame),
        }
    }

    fn save_as(&mut self, frame: &eframe::Frame) -> bool {
        let dialog = file_dialog(frame).set_file_name(self.file.name());
        dialog.save_file().is_some_and(|path| self.save_to(path))
    }

    fn save_to(&mut self, path: PathBuf) -> bool {
        let document = self.editor.document().clone();
        self.saver.save(document, path, self.editor.position());
        for saved in self.saver.finish() {
            self.after_saving(saved);
        }
        !self.file.is_changed(&self.editor)
    }

    fn after_saving(&mut self, saved: Saved) {
        let Saved {
            path,
            position,
            result,
        } = saved;
        self.message = match result {
            Ok(()) => {
                self.file = CurrentFile {
                    path: Some(path),
                    saved: position,
                };
                None
            }
            Err(error) => Some(Message {
                text: format!("{} could not be saved. {error}", path.display()),
                save_as: true,
            }),
        };
    }
}

fn file_dialog(frame: &eframe::Frame) -> FileDialog {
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
