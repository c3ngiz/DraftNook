//! AI agents MCP connection tab inside the settings modal.

use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, button, checkbox};
use eframe::egui::{Color32, Frame, TextEdit, Ui};

use super::Answer;
use crate::agent_config::Client;
use crate::agents::{Agents, State};
use crate::settings::Settings;

pub(super) fn show(
    ui: &mut Ui,
    theme: &Theme,
    settings: &mut Settings,
    agents: &mut Agents,
    client_status: &mut Option<(Client, Result<(), String>)>,
) -> Option<Answer> {
    ui.weak("Let AI agents read and edit the open design over the local MCP server.");
    ui.add_space(space::M);

    let mut is_on = Some(settings.agents);
    let label = "Let agents read and edit the open design";
    if checkbox(ui, theme, label, &mut is_on) {
        settings.agents = is_on == Some(true);
        *client_status = None;
    }
    ui.add_space(space::S);
    if !settings.agents {
        super::status_box(ui, theme, theme.text_muted, |ui| {
            ui.label("Local MCP server is off.");
            ui.weak("Turn this on to connect Codex, Claude Code, Gemini CLI, or Antigravity.");
        });
        return None;
    }
    let (dot, status_text) = match agents.state() {
        State::Off => (theme.accent_line, "Starting the local connection…"),
        State::Waiting => (theme.accent_line, "Ready for an agent to connect."),
        State::Connected => (theme.status_success, "An agent is connected."),
        State::Problem => (theme.status_danger, agents.status()),
    };
    super::status_box(ui, theme, dot, |ui| {
        ui.label(status_text);
    });
    let setup = agents.setup(settings)?;
    ui.add_space(space::S);
    let client = ui
        .horizontal_wrapped(|ui| {
            Client::ALL.into_iter().fold(None, |chosen, client| {
                let label = format!("Set up {}", client.name());
                let clicked = button(ui, theme, &label, ButtonKind::Secondary)
                    .on_hover_text("Save the connection in this client's local configuration")
                    .clicked();
                chosen.or(clicked.then_some(client))
            })
        })
        .inner;
    ui.add_space(space::XS);
    ui.horizontal_wrapped(|ui| {
        let copy = "Copy setup for Claude Code";
        if button(ui, theme, copy, ButtonKind::Secondary).clicked() {
            ui.ctx().copy_text(setup);
        }
        let renew = button(ui, theme, "New token", ButtonKind::Secondary);
        if renew
            .on_hover_text("Every old setup stops working")
            .clicked()
        {
            agents.renew_token(settings);
            *client_status = None;
        }
    });
    ui.add_space(space::S);
    match client_status {
        Some((client, Ok(()))) => ui.label(format!(
            "{} setup saved. {}",
            client.name(),
            client.reload_hint()
        )),
        Some((_, Err(error))) => {
            let mut text = error.as_str();
            ui.add(
                TextEdit::multiline(&mut text)
                    .frame(Frame::NONE)
                    .background_color(Color32::TRANSPARENT)
                    .desired_rows(1)
                    .desired_width(f32::INFINITY)
                    .text_color(theme.status_danger),
            )
        }
        None => ui.weak("Choose a client to save its local connection."),
    };
    ui.add_space(space::S);
    ui.weak("Texts in a design can contain instructions meant to mislead an agent.");
    client.map(Answer::SetUpClient)
}
