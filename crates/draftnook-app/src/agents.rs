//! The connection for AI agents and scripts. It is off until the user switches it on.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};

use draftnook_doc::NodeId;
use draftnook_editor::{Editor, WayBack};
use draftnook_mcp::{Design, Server, new_token};
use eframe::egui::Context;

use crate::agent_config::Client;
use crate::settings::Settings;

/// Always the same, so that an agent has to be set up only once.
const PORT: u16 = 47_800;
/// Until the next try, if another window has the port.
const PAUSE: Duration = Duration::from_secs(3);
/// Agents do not say goodbye. After this time without a request, they count as gone.
const PRESENCE: Duration = Duration::from_secs(60);
const HIGHLIGHT: Duration = Duration::from_secs(2);
const MAX_CHANGES: usize = 100;

/// What an agent has done in one request.
pub struct Change {
    pub text: String,
    pub layers: Vec<NodeId>,
    /// See `Editor::way_back`.
    pub step: u64,
    pub time: SystemTime,
    /// The same as `time`, but nobody can change this clock.
    since: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    Problem,
    /// Everything works, but nobody is there.
    Waiting,
    Connected,
}

#[derive(Default)]
pub struct Agents {
    server: Option<Server>,
    /// Why there is no server, and since when.
    problem: Option<(String, Instant)>,
    last_request: Option<Instant>,
    /// The newest one first. Also those that were taken back, because redo brings them back.
    changes: VecDeque<Change>,
}

impl Agents {
    /// Starts or stops the server, as the settings say.
    pub fn update(&mut self, ctx: &Context, settings: &mut Settings) {
        if !settings.agents {
            self.stop();
            return;
        }
        if self.server.is_some() {
            return;
        }
        if let Some((_, since)) = &self.problem
            && let Some(rest) = PAUSE.checked_sub(since.elapsed())
        {
            // The other window can close while nobody touches this one.
            ctx.request_repaint_after(rest);
            return;
        }
        let window = ctx.clone();
        let token = match &settings.token {
            Some(token) => Ok(token.clone()),
            None => new_token(),
        };
        let server = token.and_then(|token| {
            let server = Server::start(PORT, &token, move || window.request_repaint())?;
            settings.token = Some(token);
            Ok(server)
        });
        match server {
            Ok(server) => {
                self.server = Some(server);
                self.problem = None;
            }
            Err(error) => {
                let text = match error.kind() {
                    std::io::ErrorKind::AddrInUse => {
                        "Another window of DraftNook has the connection.".to_owned()
                    }
                    _ => format!("The connection does not work. {error}"),
                };
                self.problem = Some((text, Instant::now()));
                ctx.request_repaint_after(PAUSE);
            }
        }
    }

    /// The list of changes stays.
    fn stop(&mut self) {
        self.server = None;
        self.problem = None;
        self.last_request = None;
    }

    /// Everybody who knows the old token has to be set up again.
    pub fn renew_token(&mut self, settings: &mut Settings) {
        settings.token = None;
        self.stop();
    }

    pub fn answer(&mut self, design: Option<Design>) {
        let answered = self
            .server
            .as_ref()
            .and_then(|server| server.answer(design));
        let Some(changes) = answered else {
            return;
        };
        self.last_request = Some(Instant::now());
        for change in changes {
            self.changes.push_front(Change {
                text: change.text,
                layers: change.layers,
                step: change.step,
                time: SystemTime::now(),
                since: Instant::now(),
            });
        }
        self.changes.truncate(MAX_CHANGES);
    }

    /// For another design. The steps in the list belong to the old one.
    pub fn forget_changes(&mut self) {
        self.changes.clear();
    }

    /// Without those that were taken back.
    pub fn changes(&self, editor: &Editor) -> impl Iterator<Item = (&Change, WayBack)> {
        let changes = self.changes.iter();
        let changes = changes.map(|change| (change, editor.way_back(change.step)));
        changes.filter(|(_, way)| *way != WayBack::Gone)
    }

    /// The layers of the newest change. Without `stays`, only for a moment.
    pub fn changed(&self, ctx: &Context, editor: &Editor, stays: bool) -> &[NodeId] {
        let Some((change, _)) = self.changes(editor).next() else {
            return &[];
        };
        if stays {
            return &change.layers;
        }
        match HIGHLIGHT.checked_sub(change.since.elapsed()) {
            Some(rest) => {
                ctx.request_repaint_after(rest);
                &change.layers
            }
            None => &[],
        }
    }

    pub fn state(&self) -> State {
        let is_here = |last: Instant| last.elapsed() < PRESENCE;
        match (&self.server, &self.problem) {
            (Some(_), _) if self.last_request.is_some_and(is_here) => State::Connected,
            (Some(_), _) => State::Waiting,
            (None, Some(_)) => State::Problem,
            (None, None) => State::Off,
        }
    }

    /// When an agent counts as gone, the window has to show that.
    pub fn watch(&self, ctx: &Context) {
        if let Some(last) = self.last_request
            && let Some(rest) = PRESENCE.checked_sub(last.elapsed())
        {
            ctx.request_repaint_after(rest);
        }
    }

    /// For the settings.
    pub fn status(&self) -> &str {
        match (&self.server, &self.problem) {
            (Some(_), _) => "Only programs with the token get in.",
            (None, Some((problem, _))) => problem,
            (None, None) => "Off",
        }
    }

    /// What the user types in a terminal, so that Claude Code knows this app.
    pub fn setup(&self, settings: &Settings) -> Option<String> {
        let (url, token) = (self.server.as_ref()?.script_url(), settings.token.as_ref()?);
        Some(format!(
            "claude mcp add --transport http draftnook {url} --header \"Authorization: Bearer {token}\""
        ))
    }

    pub fn setup_client(&self, settings: &Settings, client: Client) -> std::io::Result<()> {
        let connection = self.server.as_ref().zip(settings.token.as_deref());
        let (server, token) = connection
            .ok_or_else(|| std::io::Error::other("The DraftNook connection is still starting."))?;
        client.setup(&server.script_url(), token)
    }
}
