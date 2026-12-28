//! The settings (S-11), with tabs for General, Google Drive, and Agents.

mod agents;
mod google_drive;

use draftnook_doc::Color;
use draftnook_ui::tokens::space;
use draftnook_ui::{
    ButtonKind, Theme, button, color_button, dialog_with, dropdown, number_field, tabs,
};
use eframe::egui::{Context, Ui};

use crate::agent_config::Client;
use crate::agents::Agents;
use crate::google_drive::GoogleDrive;
use crate::inspector::colors::rgba;
use crate::settings::{SCALES, STEPS, Settings};

const BODY_HEIGHT: f32 = 360.0;

const TABS: [(Tab, &str); 3] = [
    (Tab::General, "General"),
    (Tab::GoogleDrive, "Google Drive"),
    (Tab::Agents, "Agents"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    General,
    GoogleDrive,
    Agents,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    Close,
    ChooseLibrary,
    SetUpClient(Client),
    SignInGoogleDrive,
    ImportGoogleDriveOAuthJson,
    OpenGoogleCloudConsole,
    CancelGoogleDriveSignIn,
    DisconnectGoogleDrive,
    SyncGoogleDriveNow,
}

pub struct SettingsDialog {
    tab: Tab,
    /// The values before the current drag of a number.
    before: Settings,
    client_status: Option<(Client, Result<(), String>)>,
}

impl SettingsDialog {
    pub fn new(settings: &Settings, tab: Tab) -> Self {
        Self {
            tab,
            before: settings.clone(),
            client_status: None,
        }
    }

    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
    }

    pub fn client_setup_finished(&mut self, client: Client, result: Result<(), String>) {
        self.client_status = Some((client, result));
    }

    pub fn ask(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        settings: &mut Settings,
        agents: &mut Agents,
        drive: &mut GoogleDrive,
        has_saved_file: bool,
    ) -> Option<Answer> {
        let mut answer = None;
        let has_primary = self.tab == Tab::GoogleDrive && google_drive::has_primary_action(drive);
        let done_kind = if has_primary {
            ButtonKind::Secondary
        } else {
            ButtonKind::Primary
        };
        let choices = [(Answer::Close, "Done", done_kind)];
        let closed = dialog_with(
            ctx,
            theme,
            "Settings",
            "They count for all designs.",
            &choices,
            |ui| {
                tabs(ui, theme, &mut self.tab, &TABS);
                ui.separator();
                ui.add_space(space::M);
                ui.push_id(self.tab, |ui| {
                    super::scroll_list(ui, BODY_HEIGHT, |ui| {
                        answer = match self.tab {
                            Tab::General => self.general(ui, theme, settings),
                            Tab::GoogleDrive => {
                                google_drive::show(ui, theme, drive, has_saved_file)
                            }
                            Tab::Agents => {
                                agents::show(ui, theme, settings, agents, &mut self.client_status)
                            }
                        };
                    });
                });
            },
        );
        answer.or(closed)
    }

    fn general(&mut self, ui: &mut Ui, theme: &Theme, settings: &mut Settings) -> Option<Answer> {
        let mut answer = None;
        ui.weak("Library folder");
        let folder = settings.library.as_deref();
        let folder = folder.map_or("None yet".to_owned(), |path| path.display().to_string());
        ui.label(folder);
        if button(ui, theme, "Choose another folder…", ButtonKind::Secondary).clicked() {
            answer = Some(Answer::ChooseLibrary);
        }
        ui.add_space(space::M);
        self.fields(ui, theme, settings);
        answer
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

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_ui::tokens::DARK;
    use eframe::egui::{Event, Key, Modifiers, RawInput};

    #[test]
    fn opens_on_requested_tab_and_preserves_state_when_switching() {
        let settings = Settings::default();
        let mut dialog = SettingsDialog::new(&settings, Tab::GoogleDrive);
        assert_eq!(dialog.tab, Tab::GoogleDrive);

        dialog.show_tab(Tab::Agents);
        assert_eq!(dialog.tab, Tab::Agents);

        dialog.client_setup_finished(Client::Codex, Ok(()));
        dialog.show_tab(Tab::General);
        assert_eq!(dialog.tab, Tab::General);
        assert!(matches!(
            dialog.client_status,
            Some((Client::Codex, Ok(())))
        ));
    }

    #[test]
    fn renders_all_tabs_and_closes_on_escape() {
        let ctx = Context::default();
        draftnook_ui::apply(&ctx, &DARK, draftnook_text::INTER);
        let mut settings = Settings::default();
        let mut agents = Agents::default();
        let mut drive = GoogleDrive::new(&ctx, None);
        let mut dialog = SettingsDialog::new(&settings, Tab::General);

        for tab in [Tab::General, Tab::GoogleDrive, Tab::Agents] {
            dialog.show_tab(tab);
            let mut answer = None;
            let output = ctx.run_ui(RawInput::default(), |ui| {
                let ctx = ui.ctx();
                answer = dialog.ask(ctx, &DARK, &mut settings, &mut agents, &mut drive, false);
            });
            output.drop_without_applying_deltas();
            assert_eq!(answer, None);
        }

        let escape = Event::Key {
            key: Key::Escape,
            physical_key: Some(Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut answer = None;
        let input = RawInput {
            events: vec![escape],
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx();
            answer = dialog.ask(ctx, &DARK, &mut settings, &mut agents, &mut drive, false);
        });
        output.drop_without_applying_deltas();
        assert_eq!(answer, Some(Answer::Close));
    }
}
