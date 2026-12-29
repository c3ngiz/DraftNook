//! Saving, also by itself and for the case of a crash.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use draftnook_file::{InUse, Leftover, Lock, Recovery, stamp};
use eframe::egui::Context;

use super::EditorApp;
use super::files::file_dialog;
use super::tabs::TabId;
use super::{CurrentFile, Message, Question};
use crate::ago::ago;
use crate::saver::{Saved, Target};

pub(super) fn recovery_text(leftover: &Leftover, now: SystemTime) -> String {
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

impl EditorApp {
    pub(super) fn save_automatically(&mut self, ctx: &Context) {
        while let Some(saved) = self.saver.next_result() {
            self.after_saving(saved);
        }
        // The state of the file is known again when the save is finished.
        if self.saver.is_busy() || self.in_library {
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
        let tab = self.active_tab.unwrap_or(0);
        self.hand_over_for(tab, target);
    }

    pub(super) fn hand_over_for(&mut self, tab: TabId, target: Target) {
        let document = self.editor.source().clone();
        self.saver
            .save(tab, document, target, self.editor.position());
    }

    pub(super) fn save_copy(&mut self) {
        if let Some(recovery) = &self.recovery {
            self.hand_over(Target::Recovery {
                path: recovery.path().to_owned(),
                original: self.file.path.clone(),
            });
        }
    }

    /// From now on, unsaved work is protected. Asks about work that an earlier crash left.
    pub fn start_recovery(&mut self, folder: &Path) {
        self.question = Leftover::find(folder).map(Question::Recover);
        match Recovery::new(folder) {
            Ok(recovery) => self.recovery = Some(recovery),
            Err(error) => {
                let text = format!("Unsaved work cannot be recovered after a crash. {error}");
                self.tell(text);
            }
        }
    }

    pub(super) fn recover(&mut self, leftover: Leftover) {
        let document = match draftnook_file::open(leftover.recovery.path()) {
            Ok(document) => document,
            Err(error) => {
                let text = format!("The copy could not be opened. {error}");
                self.tell(text);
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

    /// Returns whether the document is saved now.
    pub(super) fn save(&mut self, frame: &eframe::Frame) -> bool {
        match self.file.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(frame),
        }
    }

    pub(super) fn save_as(&mut self, frame: &eframe::Frame) -> bool {
        let dialog = file_dialog(frame).set_file_name(self.file.name());
        let Some(path) = dialog.save_file() else {
            return false;
        };
        if self.file.path.as_deref() == Some(&path) {
            return self.write(path);
        }
        let Ok(lock) = Lock::take(&path) else {
            let text = format!("{} is open in another window.", path.display());
            self.tell(text);
            return false;
        };
        let is_saved = self.write(path);
        if is_saved {
            self.file.lock = lock;
        }
        is_saved
    }

    /// Saves in the place of the file, unless another program has changed it.
    pub(super) fn save_to(&mut self, path: PathBuf) -> bool {
        self.finish_saving();
        if self.file.is_changed_on_disk() {
            self.question = Some(Question::ChangedOnDisk);
            return false;
        }
        self.write(path)
    }

    pub(super) fn write(&mut self, path: PathBuf) -> bool {
        self.hand_over(Target::File(path));
        self.finish_saving();
        !self.file.is_changed(&self.editor)
    }

    pub(super) fn finish_saving(&mut self) {
        for saved in self.saver.finish() {
            self.after_saving(saved);
        }
    }

    fn after_saving(&mut self, saved: Saved) {
        let Saved {
            tab,
            target,
            position,
            result,
        } = saved;
        match (target, result) {
            (Target::File(path), Ok(stamp)) => {
                self.google_drive.sync_if_enabled(path.clone());
                self.apply_saved_to_tab(tab, path, position, stamp);
                if self.active_tab == Some(tab) || self.active_tab.is_none() {
                    self.message = None;
                }
            }
            (Target::Recovery { .. }, Ok(_)) => {}
            (target, Err(error)) => {
                let what = match target {
                    Target::File(path) => {
                        if self.active_tab == Some(tab) || self.active_tab.is_none() {
                            self.save_copy();
                        }
                        path.display().to_string()
                    }
                    Target::Recovery { .. } => "The recovery copy".to_owned(),
                };
                self.message = Some(Message {
                    save_as: true,
                    ..Message::new(format!("{what} could not be saved. {error}"))
                });
            }
        }
    }
}
