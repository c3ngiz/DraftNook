//! The connection for AI agents and scripts. It is off until the user switches it on.

use std::time::{Duration, Instant};

use draftnook_mcp::{Design, Server, new_token};
use eframe::egui::Context;

use crate::settings::Settings;

/// Always the same, so that an agent has to be set up only once.
const PORT: u16 = 47_800;
/// Until the next try, if another window has the port.
const PAUSE: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Agents {
    server: Option<Server>,
    /// Why there is no server, and since when.
    problem: Option<(String, Instant)>,
}

impl Agents {
    /// Starts or stops the server, as the settings say.
    pub fn update(&mut self, ctx: &Context, settings: &mut Settings) {
        if !settings.agents {
            *self = Self::default();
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
                *self = Self {
                    server: Some(server),
                    problem: None,
                }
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

    pub fn answer(&self, design: Option<Design>) {
        if let Some(server) = &self.server {
            server.answer(design);
        }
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
