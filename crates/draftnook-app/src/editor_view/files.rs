//! Creating, opening and saving files, and the question before unsaved work is left.

use std::path::{Path, PathBuf};

use draftnook_doc::Document;
use draftnook_editor::{Command, Editor};
use draftnook_ui::{ButtonKind, MessageResult, dialog, message};
use eframe::egui::{Context, ViewportCommand};
use rfd::FileDialog;

use super::EditorApp;
use crate::layer_tree::LayerTree;
use crate::page_list::PageList;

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
        if wants_close && self.file.is_changed(&self.editor) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.question = Some(Next::Quit);
        }
        if let Some(next) = self.question {
            self.ask(next, ctx, frame);
        }
        if let Some(text) = &self.message
            && message(ctx, &self.theme, text, None) == MessageResult::Closed
        {
            self.message = None;
        }
        let title = self.file.title(&self.editor);
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn leave(&mut self, next: Next, ctx: &Context, frame: &eframe::Frame) {
        if self.file.is_changed(&self.editor) {
            self.question = Some(next);
        } else {
            self.go_on(next, ctx, frame);
        }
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
                self.message = Some(format!("{} could not be opened. {error}", path.display()));
            }
        }
    }

    fn show_document(&mut self, document: Document, file: CurrentFile) {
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
        match draftnook_file::save(self.editor.document(), &path) {
            Ok(()) => {
                self.file = CurrentFile {
                    path: Some(path),
                    saved: self.editor.position(),
                };
                self.message = None;
                true
            }
            Err(error) => {
                self.message = Some(format!("{} could not be saved. {error}", path.display()));
                false
            }
        }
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
