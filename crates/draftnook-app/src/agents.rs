//! The connection for AI agents and scripts. It is off until the user switches it on.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};

use draftnook_doc::NodeId;
use draftnook_mcp::{Change, Design, Server, new_token};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Icon, Theme, large_icon_button};
use eframe::egui::{Context, Popup, Ui};

use crate::ago::ago;
use crate::settings::Settings;

/// Always the same, so that an agent has to be set up only once.
const PORT: u16 = 47_800;
/// Until the next try, if another window has the port.
const PAUSE: Duration = Duration::from_secs(3);
/// Agents do not say goodbye. After this time without a request, they count as gone.
const PRESENCE: Duration = Duration::from_secs(60);
const HIGHLIGHT: Duration = Duration::from_secs(2);
const MAX_CHANGES: usize = 20;

#[derive(Default)]
pub struct Agents {
    server: Option<Server>,
    /// Why there is no server, and since when.
    problem: Option<(String, Instant)>,
    last_request: Option<Instant>,
    /// The newest one first.
    changes: VecDeque<(SystemTime, String)>,
    /// The layers that were changed last.
    changed: Option<(Vec<NodeId>, Instant)>,
}

impl Agents {
    /// Starts or stops the server, as the settings say.
    pub fn update(&mut self, ctx: &Context, settings: &mut Settings) {
        if !settings.agents {
            self.stop();
            return;
        }
        let waits = |(_, since): &(String, Instant)| since.elapsed() < PAUSE;
        if self.server.is_some() || self.problem.as_ref().is_some_and(waits) {
            return;
        }
        let ctx = ctx.clone();
        let token = match &settings.token {
            Some(token) => Ok(token.clone()),
            None => new_token(),
        };
        let server = token.and_then(|token| {
            let server = Server::start(PORT, &token, move || ctx.request_repaint())?;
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
        for Change { text, layers } in changes {
            self.changes.push_front((SystemTime::now(), text));
            self.changed = Some((layers, Instant::now()));
        }
        self.changes.truncate(MAX_CHANGES);
    }

    /// The layers to highlight now.
    pub fn changed(&self, ctx: &Context) -> &[NodeId] {
        match &self.changed {
            Some((layers, since)) if since.elapsed() < HIGHLIGHT => {
                ctx.request_repaint_after(HIGHLIGHT - since.elapsed());
                layers
            }
            _ => &[],
        }
    }

    /// The sign in the rail. A click shows what agents have done. Returns whether the
    /// settings should open, to switch the connection on.
    pub fn sign(&self, ui: &mut Ui, theme: &Theme) -> bool {
        let is_off = self.server.is_none() && self.problem.is_none();
        let rest = self
            .last_request
            .and_then(|last| PRESENCE.checked_sub(last.elapsed()));
        if let Some(rest) = rest {
            ui.ctx().request_repaint_after(rest);
        }
        let name = match rest {
            Some(_) => "An agent is connected",
            None => "Agents",
        };
        let button = large_icon_button(ui, theme, Icon::Bot, name, None, rest.is_some());
        let shown = Popup::menu(&button).gap(space::XS).show(|ui| {
            ui.label(name);
            if is_off {
                ui.weak("AI agents can work on the open design with you.");
                return draftnook_ui::button(ui, theme, "Settings…", ButtonKind::Secondary)
                    .clicked();
            }
            ui.weak(self.status());
            if !self.changes.is_empty() {
                ui.separator();
            }
            let now = SystemTime::now();
            for (time, text) in &self.changes {
                ui.horizontal(|ui| {
                    ui.label(text);
                    ui.weak(ago(*time, now));
                });
            }
            false
        });
        shown.is_some_and(|shown| shown.inner)
    }

    /// For the settings.
    pub fn status(&self) -> &str {
        match (&self.server, &self.problem) {
            (Some(_), _) => "Ready. Only programs with the token get in.",
            (None, Some((problem, _))) => problem,
            (None, None) => "Off",
        }
    }

    /// What the user types in a terminal, so that Claude Code knows this app.
    pub fn setup(&self, settings: &Settings) -> Option<String> {
        let (url, token) = (self.server.as_ref()?.url(), settings.token.as_ref()?);
        Some(format!(
            "claude mcp add --transport http draftnook {url} --header \"Authorization: Bearer {token}\""
        ))
    }
}
