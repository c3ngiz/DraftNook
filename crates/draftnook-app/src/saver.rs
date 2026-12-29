//! Saves on a separate thread, so a slow disk never stops the window.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use draftnook_doc::Document;
use draftnook_file::{FileError, Stamp, stamp};
use draftnook_text::Fonts;
use eframe::egui::Context;

/// Unsaved changes wait this long, in seconds, so many quick changes lead to one save.
const DELAY: f64 = 2.0;

pub enum Target {
    File(PathBuf),
    /// A copy in case the app crashes.
    Recovery {
        path: PathBuf,
        original: Option<PathBuf>,
    },
}

struct Job {
    tab: u64,
    document: Document,
    target: Target,
    position: u64,
}

pub struct Saved {
    /// Identifies which open tab initiated this save, so late completions after a tab
    /// switch never corrupt another tab's file state.
    pub tab: u64,
    pub target: Target,
    /// The place in the history that was saved.
    pub position: u64,
    /// With the new state of the file on the disk.
    pub result: Result<Option<Stamp>, FileError>,
}

/// One thread does all the saving, in order. So two saves never mix, and the newest
/// state is always the one that stays.
pub struct Saver {
    jobs: Sender<Job>,
    results: Receiver<Saved>,
    pending: usize,
}

impl Saver {
    pub fn new(ctx: &Context, fonts: Arc<Fonts>) -> Self {
        let (jobs, next_job) = channel::<Job>();
        let (send_result, results) = channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            // Ends when the app drops its side of the channel.
            for Job {
                tab,
                document,
                target,
                position,
            } in next_job
            {
                let result = match &target {
                    Target::File(path) => {
                        let picture = draftnook_export::thumbnail(&document, &fonts);
                        draftnook_file::save(&document, picture.as_deref(), path)
                            .map(|()| stamp(path))
                    }
                    Target::Recovery { path, original } => {
                        draftnook_file::save_copy(&document, original.as_deref(), path)
                            .map(|()| None)
                    }
                };
                let saved = Saved {
                    tab,
                    target,
                    position,
                    result,
                };
                if send_result.send(saved).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            jobs,
            results,
            pending: 0,
        }
    }

    pub fn save(&mut self, tab: u64, document: Document, target: Target, position: u64) {
        let job = Job {
            tab,
            document,
            target,
            position,
        };
        if self.jobs.send(job).is_ok() {
            self.pending += 1;
        }
    }

    pub fn is_busy(&self) -> bool {
        self.pending > 0
    }

    /// A save that is finished, if there is one.
    pub fn next_result(&mut self) -> Option<Saved> {
        let saved = self.results.try_recv().ok()?;
        self.pending -= 1;
        Some(saved)
    }

    /// Waits until everything is saved.
    pub fn finish(&mut self) -> Vec<Saved> {
        let count = std::mem::take(&mut self.pending);
        self.results.iter().take(count).collect()
    }
}

/// Decides when to save automatically.
#[derive(Default)]
pub struct Timer {
    waiting_since: Option<f64>,
    /// The state that was handed over last. If saving it failed, it is tried again
    /// after the next change.
    handed_over: Option<u64>,
}

impl Timer {
    /// Returns true once, when it is time to save. Time is in seconds.
    pub fn is_due(&mut self, position: u64, is_changed: bool, now: f64) -> bool {
        if !is_changed || self.handed_over == Some(position) {
            self.waiting_since = None;
            return false;
        }
        // Counts from the first change, so constant work does not put it off forever.
        let since = *self.waiting_since.get_or_insert(now);
        let due = now - since >= DELAY;
        if due {
            self.handed_over = Some(position);
            self.waiting_since = None;
        }
        due
    }

    /// How long to wait before asking again.
    pub fn remaining(&self, now: f64) -> Option<f64> {
        let since = self.waiting_since?;
        Some((since + DELAY - now).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;

    #[test]
    fn quick_changes_lead_to_one_save() {
        let mut timer = Timer::default();
        let mut saved = vec![];
        // A change every 0.5 seconds, and then a pause.
        for tenth in 0..60 {
            let position = (tenth / 5 + 1).min(6);
            if timer.is_due(position, true, tenth as f64 / 10.0) {
                saved.push(position);
            }
        }
        assert_eq!(saved, [5, 6]);
    }

    #[test]
    fn a_failed_save_waits_for_the_next_change() {
        let mut timer = Timer::default();
        assert!(!timer.is_due(1, true, 0.0));
        assert!(timer.is_due(1, true, 2.0));
        assert!(!timer.is_due(1, true, 10.0));
        assert!(!timer.is_due(2, true, 11.0));
        assert!(timer.is_due(2, true, 13.0));
    }

    #[test]
    fn the_newest_state_stays() {
        let path = std::env::temp_dir().join(format!("draftnook-{}.dnk", std::process::id()));
        let mut saver = Saver::new(&Context::default(), Arc::new(Fonts::new()));
        for cards in [5, 10, 15] {
            let target = Target::File(path.clone());
            saver.save(1, sample::cards(cards), target, cards as u64);
        }
        let saved = saver.finish();
        assert_eq!(saved.last().map(|saved| saved.position), Some(15));
        let document = draftnook_file::open(&path).unwrap();
        assert_eq!(document.pages()[0].children.len(), 15);
        std::fs::remove_file(path).unwrap();
    }
}
