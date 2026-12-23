//! Connects shared libraries with the editor.

use std::path::PathBuf;

use draftnook_doc::FileId;
use eframe::egui::Context;

use super::EditorApp;
use super::files::Message;
use crate::libraries_dialog::{Answer as Libraries, LibrariesDialog};
use crate::publish_dialog::{Answer, PublishDialog};
use crate::updates_dialog::UpdatesDialog;

const NO_FOLDER: &str = "Choose a folder for your library in the settings first.";

impl EditorApp {
    /// The folder of the managed library. Without one, nothing can be shared.
    fn shared_folder(&mut self) -> Option<PathBuf> {
        let folder = self.settings.library.clone();
        if folder.is_none() {
            self.message = Some(Message::new(NO_FOLDER.to_owned()));
        }
        folder
    }

    pub(super) fn show_libraries(&mut self) {
        if let Some(folder) = self.shared_folder() {
            let available = draftnook_library::available(&folder);
            self.libraries_dialog = Some(LibrariesDialog::new(available, &self.editor));
        }
    }

    /// Reads the libraries that the document has enabled, whenever that changes.
    fn load_libraries(&mut self, ctx: &Context) {
        if let Some(ids) = self.editor.libraries_to_load() {
            self.read_libraries(ids);
            let updates = UpdatesDialog::new(ctx, &self.editor);
            self.updates_dialog = Some(updates).filter(|updates| !updates.is_empty());
        }
    }

    fn read_libraries(&mut self, ids: Vec<FileId>) {
        let mut found = vec![];
        for id in ids {
            let folder = self.settings.library.as_deref();
            match folder.map(|folder| draftnook_library::load(folder, id)) {
                Some(Ok(library)) => found.extend(library),
                // Missing ones show up in the dialog, and the file works without them.
                None => {}
                Some(Err(error)) => self.message = Some(Message::new(error.to_string())),
            }
        }
        self.editor.set_libraries(found);
    }

    /// Another window can have published something since the file was opened.
    fn find_updates(&mut self, ctx: &Context) {
        let enabled = self.editor.source().libraries().enabled.iter();
        let ids = enabled.map(|library| library.id).collect();
        self.read_libraries(ids);
        self.updates_dialog = Some(UpdatesDialog::new(ctx, &self.editor));
    }

    /// The name of the library is that of the file, so the file needs one.
    pub(super) fn start_publishing(&mut self, frame: &eframe::Frame) {
        let Some(folder) = self.shared_folder() else {
            return;
        };
        if !self.file.has_path() && !self.save(frame) {
            return;
        }
        let (id, name) = (self.editor.file_id(), self.file.name());
        match PublishDialog::new(&folder, self.editor.source(), id, &name) {
            Ok(dialog) => self.publish_dialog = Some(dialog),
            Err(error) => self.message = Some(Message::new(error.to_string())),
        }
    }

    pub(super) fn sharing(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if self.in_library {
            return;
        }
        self.load_libraries(ctx);
        if let Some(dialog) = &self.libraries_dialog {
            match dialog.show(ctx, &self.theme, &mut self.editor) {
                Some(Libraries::FindUpdates) => {
                    self.libraries_dialog = None;
                    self.find_updates(ctx);
                }
                Some(Libraries::Close) => self.libraries_dialog = None,
                None => {}
            }
        } else if let Some(dialog) = &mut self.updates_dialog
            // One question after the other.
            && self.question.is_none()
            && self.missing_fonts.is_none()
            && let Some(result) = dialog.show(ctx, &self.theme, &mut self.editor)
        {
            self.updates_dialog = None;
            if let Err(error) = result {
                self.message = Some(Message::new(error));
            }
        }
        self.publishing(ctx, frame);
    }

    fn publishing(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let Some(dialog) = &self.publish_dialog else {
            return;
        };
        let Some(answer) = dialog.show(ctx, &self.theme) else {
            return;
        };
        let Some(dialog) = self.publish_dialog.take() else {
            return;
        };
        match answer {
            // The file remembers which library it is. Without that, the next publishing
            // would create another one, so saving comes first.
            Answer::Publish if self.save(frame) => {
                self.message = Some(match dialog.publish() {
                    Ok(()) => Message::success(format!("“{}” is published.", self.file.name())),
                    Err(error) => Message::new(error.to_string()),
                });
            }
            Answer::PublishAsNew => {
                self.editor.renew_file_id();
                self.start_publishing(frame);
            }
            Answer::Publish | Answer::Close => {}
        }
    }
}
