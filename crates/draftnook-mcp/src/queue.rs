//! The way from the thread of the server to the app and back.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use draftnook_doc::NodeId;
use draftnook_editor::Editor;
use tokio::sync::oneshot;
use tokio::time::timeout;

/// Agents give up after about a minute, and nobody wants to wait that long.
const PATIENCE: Duration = Duration::from_secs(10);

/// The open design, for as long as a request is answered.
pub struct Design<'a> {
    pub(crate) editor: &'a mut Editor,
    /// The name of the file.
    pub(crate) name: &'a str,
    pub(crate) changes: Vec<Change>,
}

impl<'a> Design<'a> {
    pub fn new(editor: &'a mut Editor, name: &'a str) -> Self {
        Self {
            editor,
            name,
            changes: vec![],
        }
    }

    /// Tells the user what the last step in the history was.
    pub(crate) fn record(&mut self, text: String, layers: Vec<NodeId>) {
        let step = self.editor.position();
        self.changes.push(Change { text, layers, step });
    }
}

/// What an agent has done in one request, for the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub text: String,
    pub layers: Vec<NodeId>,
    /// See `Editor::way_back`.
    pub step: u64,
}

/// Something to do with the design. Without one, it only answers that there is none.
pub(crate) type Job = Box<dyn FnOnce(Option<&mut Design>) + Send>;

/// The side of the server. The app has the other end of the channel.
#[derive(Clone)]
pub(crate) struct Queue {
    pub jobs: mpsc::Sender<Job>,
    /// Tells the app that there is something to do.
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

impl Queue {
    /// Lets the app do the work, and waits for the result.
    pub async fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Design) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (sender, answer) = oneshot::channel();
        let job = move |design: Option<&mut Design>| {
            // Nobody waits any more. A late change would surprise everyone.
            if sender.is_closed() {
                return;
            }
            let result = match design {
                Some(design) => work(design),
                None => Err("No design is open. Ask the user to open one.".to_owned()),
            };
            // The other side can have given up just now.
            let _ = sender.send(result);
        };
        let gone = || "DraftNook is closing.".to_owned();
        self.jobs.send(Box::new(job)).map_err(|_| gone())?;
        (self.wake)();
        match timeout(PATIENCE, answer).await {
            Ok(answer) => answer.unwrap_or_else(|_| Err(gone())),
            Err(_) => Err("Nothing was done, because the user is busy in DraftNook, \
                           for example dragging or typing. Try again later."
                .to_owned()),
        }
    }
}
