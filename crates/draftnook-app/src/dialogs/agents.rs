//! Separate window for connecting AI agents and scripts.

use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, button, checkbox, fonts};
use eframe::egui::{
    CentralPanel, Color32, Context, Frame, Key, Margin, RichText, ScrollArea, TextEdit, Ui,
    ViewportBuilder, ViewportCommand, ViewportId,
};

use crate::agent_config::Client;
use crate::agents::{Agents, State};
use crate::settings::Settings;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    Close,
    SetUpClient(Client),
}

#[derive(Default)]
pub struct AgentsDialog {
    client_status: Option<(Client, Result<(), String>)>,
}

impl AgentsDialog {
    pub fn viewport_id() -> ViewportId {
        ViewportId::from_hash_of("connect_agents")
    }

    pub fn focus(ctx: &Context) {
        ctx.send_viewport_cmd_to(Self::viewport_id(), ViewportCommand::Focus);
    }

    pub fn client_setup_finished(&mut self, client: Client, result: Result<(), String>) {
        self.client_status = Some((client, result));
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        settings: &mut Settings,
        agents: &mut Agents,
    ) -> Option<Answer> {
        let builder = ViewportBuilder::default()
            .with_title("Connect Agents")
            .with_inner_size([440.0, 360.0])
            .with_min_inner_size([380.0, 280.0]);
        ctx.show_viewport_immediate(Self::viewport_id(), builder, |ui, _| {
            let mut answer = None;
            let close_requested = ui.input(|input| {
                input.viewport().close_requested() || input.key_pressed(Key::Escape)
            });
            let frame = Frame::new()
                .fill(theme.surface_panel)
                .inner_margin(Margin::same(space::L as i8));
            CentralPanel::no_frame().frame(frame).show(ui, |ui| {
                ui.label(
                    RichText::new("Connect Agents")
                        .font(fonts::semibold(fonts::size::DIALOG_TITLE)),
                );
                ui.add_space(space::XS);
                ui.weak("Let AI agents read and edit the open design over the local MCP server.");
                ui.add_space(space::L);

                ScrollArea::vertical().show(ui, |ui| {
                    if let Some(client) =
                        connection(ui, theme, settings, agents, &mut self.client_status)
                    {
                        answer = Some(Answer::SetUpClient(client));
                    }
                    ui.add_space(space::L);
                    if button(ui, theme, "Done", ButtonKind::Primary).clicked() {
                        answer = Some(Answer::Close);
                    }
                });
            });
            if close_requested {
                Some(Answer::Close)
            } else {
                answer
            }
        })
    }
}

fn connection(
    ui: &mut Ui,
    theme: &Theme,
    settings: &mut Settings,
    agents: &mut Agents,
    client_status: &mut Option<(Client, Result<(), String>)>,
) -> Option<Client> {
    let mut is_on = Some(settings.agents);
    if checkbox(
        ui,
        theme,
        "Let agents read and edit the open design",
        &mut is_on,
    ) {
        settings.agents = is_on == Some(true);
        *client_status = None;
    }
    if !settings.agents {
        return None;
    }
    ui.add_space(space::S);
    ui.label(match agents.state() {
        State::Off => "Starting the local connection…",
        State::Waiting => "Ready for an agent to connect.",
        State::Connected => "An agent is connected.",
        State::Problem => agents.status(),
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
    client
}
