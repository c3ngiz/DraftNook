//! The settings (S-11).

use draftnook_doc::Color;
use draftnook_ui::tokens::space;
use draftnook_ui::{
    ButtonKind, Theme, button, checkbox, color_button, dialog_with, dropdown, number_field,
};
use eframe::egui::{Context, Ui};

use crate::agents::Agents;
use crate::inspector::colors::rgba;
use crate::settings::{SCALES, STEPS, Settings};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    Close,
    ChooseLibrary,
}

pub struct SettingsDialog {
    /// The values before the current drag of a number.
    before: Settings,
}

impl SettingsDialog {
    pub fn new(settings: &Settings) -> Self {
        Self {
            before: settings.clone(),
        }
    }

    pub fn ask(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        settings: &mut Settings,
        agents: &mut Agents,
    ) -> Option<Answer> {
        let mut answer = None;
        let choices = [(Answer::Close, "Done", ButtonKind::Primary)];
        let closed = dialog_with(
            ctx,
            theme,
            "Settings",
            "They count for all designs.",
            &choices,
            |ui| {
                ui.weak("Library folder");
                let folder = settings.library.as_deref();
                let folder =
                    folder.map_or("None yet".to_owned(), |path| path.display().to_string());
                ui.label(folder);
                if button(ui, theme, "Choose another folder…", ButtonKind::Secondary).clicked() {
                    answer = Some(Answer::ChooseLibrary);
                }
                ui.add_space(space::M);
                self.fields(ui, theme, settings);
                ui.add_space(space::M);
                connection(ui, theme, settings, agents);
                ui.add_space(space::L);
            },
        );
        answer.or(closed)
    }

    fn fields(&mut self, ui: &mut Ui, theme: &Theme, settings: &mut Settings) {
        ui.weak("Arrow keys move a layer by");
        ui.columns_const(|[left, right]| {
            let before = &mut self.before;
            for (ui, label, value, before) in [
                (left, "Step", &mut settings.step, &mut before.step),
                (
                    right,
                    "With Shift",
                    &mut settings.large_step,
                    &mut before.large_step,
                ),
            ] {
                if let Some(edit) = number_field(ui, theme, label, Some(*value), "") {
                    *value = edit.change.apply(*before, &STEPS);
                    if edit.done {
                        *before = *value;
                    }
                }
            }
        });
        ui.add_space(space::M);
        ui.weak("Canvas of new designs");
        let color = rgba(settings.canvas);
        if let Some(edit) = color_button(ui, theme, "Canvas of new designs", Some(color), &[]) {
            settings.canvas = Color::new(edit.color);
        }
        ui.add_space(space::M);
        ui.weak("Size of the interface");
        let mut scale = Some(settings.scale);
        let names = SCALES.map(|scale| format!("{:.0}%", scale * 100.0));
        let options: Vec<_> = SCALES
            .into_iter()
            .zip(names.iter().map(String::as_str))
            .collect();
        if dropdown(ui, theme, "Size of the interface", &mut scale, &options) {
            settings.scale = scale.unwrap_or(settings.scale);
        }
    }
}

/// Whether agents may work on the open design, and how they find it.
fn connection(ui: &mut Ui, theme: &Theme, settings: &mut Settings, agents: &mut Agents) {
    ui.weak("AI agents and scripts");
    let mut is_on = Some(settings.agents);
    if checkbox(ui, theme, "Let them work on the open design", &mut is_on) {
        settings.agents = is_on == Some(true);
    }
    if !settings.agents {
        return;
    }
    ui.label(agents.status());
    let Some(setup) = agents.setup(settings) else {
        return;
    };
    ui.horizontal(|ui| {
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
        }
    });
    ui.weak("Texts in a design can contain instructions meant to mislead an agent.");
}
