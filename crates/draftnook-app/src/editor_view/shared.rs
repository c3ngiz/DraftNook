//! Connects shared libraries with the editor.

use std::path::PathBuf;

use eframe::egui::Context;

use super::EditorApp;
use super::files::Message;
use crate::publish_dialog::{Answer, PublishDialog};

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

    pub(super) fn publishing(&mut self, ctx: &Context, frame: &eframe::Frame) {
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
