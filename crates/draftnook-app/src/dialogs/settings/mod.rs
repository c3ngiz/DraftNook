//! The settings (S-11), with tabs for General, Google Drive, and Agents.

mod agents;
mod google_drive;

use draftnook_doc::Color;
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    ButtonKind, Theme, button, color_button, dialog_sized, draw_with_font, dropdown, fonts,
    number_field, tabs,
};
use eframe::egui::{
    Align, Color32, Context, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Ui, vec2,
};

use crate::agent_config::Client;
use crate::agents::Agents;
use crate::google_drive::GoogleDrive;
use crate::inspector::colors::rgba;
use crate::settings::{IconSet, SCALES, STEPS, Settings};

const SETTINGS_WIDTH: f32 = 500.0;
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
        let closed = dialog_sized(
            ctx,
            theme,
            SETTINGS_WIDTH,
            "Settings",
            "They count for all designs.",
            &choices,
            |ui| {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    tabs(ui, theme, &mut self.tab, &TABS);
                    let (rule, _) =
                        ui.allocate_exact_size(vec2(SETTINGS_WIDTH, 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [rule.left_center(), rule.right_center()],
                        Stroke::new(1.0, theme.border_subtle),
                    );
                });
                ui.add_space(space::M);
                // Lock the tab body to an exact size so switching tabs or toggling
                // options never resizes or re-centers the modal.
                ui.allocate_ui_with_layout(
                    vec2(SETTINGS_WIDTH, BODY_HEIGHT),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt(self.tab)
                            .auto_shrink([false, false])
                            .max_height(BODY_HEIGHT)
                            .show(ui, |ui| {
                                ui.set_width((ui.available_width() - 8.0).max(0.0));
                                answer = match self.tab {
                                    Tab::General => self.general(ui, theme, settings),
                                    Tab::GoogleDrive => {
                                        google_drive::show(ui, theme, drive, has_saved_file)
                                    }
                                    Tab::Agents => agents::show(
                                        ui,
                                        theme,
                                        settings,
                                        agents,
                                        &mut self.client_status,
                                    ),
                                };
                            });
                    },
                );
                ui.add_space(space::M);
            },
        );
        answer.or(closed)
    }

    fn general(&mut self, ui: &mut Ui, theme: &Theme, settings: &mut Settings) -> Option<Answer> {
        let mut answer = None;
        field_label(ui, theme, "Library folder");
        ui.add_space(space::XS);
        let folder = settings.library.as_deref();
        let folder = folder.map_or("None yet".to_owned(), |path| path.display().to_string());
        Frame::new()
            .fill(theme.surface_field)
            .stroke(Stroke::new(1.0, theme.border_subtle))
            .corner_radius(radius::CONTROL)
            .inner_margin(Margin::symmetric(space::S as i8, 0))
            .show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    vec2(ui.available_width().max(0.0), height::CONTROL),
                    Sense::hover(),
                );
                draw_with_font(
                    ui,
                    rect,
                    &folder,
                    fonts::regular(fonts::size::BODY),
                    theme.text_primary,
                );
            });
        ui.add_space(space::S);
        if button(ui, theme, "Choose another folder…", ButtonKind::Secondary).clicked() {
            answer = Some(Answer::ChooseLibrary);
        }
        ui.add_space(space::L);
        self.fields(ui, theme, settings);
        answer
    }

    fn fields(&mut self, ui: &mut Ui, theme: &Theme, settings: &mut Settings) {
        field_label(ui, theme, "Arrow keys move a layer by");
        ui.add_space(space::XS);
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
        ui.add_space(space::L);
        field_label(ui, theme, "Canvas of new designs");
        ui.add_space(space::XS);
        let color = rgba(settings.canvas);
        if let Some(edit) = color_button(ui, theme, "Canvas of new designs", Some(color), &[]) {
            settings.canvas = Color::new(edit.color);
        }
        ui.add_space(space::L);
        field_label(ui, theme, "Size of the interface");
        ui.add_space(space::XS);
        let mut scale = Some(settings.scale);
        let names = SCALES.map(|scale| format!("{:.0}%", scale * 100.0));
        let options: Vec<_> = SCALES
            .into_iter()
            .zip(names.iter().map(String::as_str))
            .collect();
        if dropdown(ui, theme, "Size of the interface", &mut scale, &options) {
            settings.scale = scale.unwrap_or(settings.scale);
        }
        ui.add_space(space::L);
        field_label(ui, theme, "Default icon set");
        ui.add_space(space::XS);
        let mut icon_set = Some(settings.icon_set);
        let icon_options: Vec<_> = IconSet::ALL
            .into_iter()
            .map(|set| (set, set.name()))
            .collect();
        if dropdown(ui, theme, "Default icon set", &mut icon_set, &icon_options) {
            settings.icon_set = icon_set.unwrap_or(settings.icon_set);
        }
    }
}

pub(super) fn field_label(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        RichText::new(text)
            .font(fonts::semibold(fonts::size::BODY))
            .color(theme.text_primary),
    );
}

/// Subtle framed callout for connection / sync status inside settings tabs.
pub(super) fn status_box(ui: &mut Ui, theme: &Theme, dot: Color32, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme.surface_field)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .corner_radius(radius::CONTROL)
        .inner_margin(Margin::symmetric(space::M as i8, space::S as i8))
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(0.0));
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.5, dot);
                ui.vertical(content);
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_ui::tokens::DARK;
    use eframe::egui::{Event, Id, Key, Modifiers, Pos2, RawInput, Rect};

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

    #[test]
    fn modal_position_and_size_stay_fixed_across_tabs() {
        let ctx = Context::default();
        draftnook_ui::apply(&ctx, &DARK, draftnook_text::INTER);
        let mut settings = Settings::default();
        let mut agents = Agents::default();
        let mut drive = GoogleDrive::new(&ctx, None);
        let mut dialog = SettingsDialog::new(&settings, Tab::General);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));

        let mut measure = |tab: Tab, agents_enabled: bool| -> Rect {
            dialog.show_tab(tab);
            settings.agents = agents_enabled;
            // Run two frames so egui settles the modal layout.
            for _ in 0..2 {
                let input = RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| {
                    dialog.ask(
                        ui.ctx(),
                        &DARK,
                        &mut settings,
                        &mut agents,
                        &mut drive,
                        false,
                    );
                });
                output.drop_without_applying_deltas();
            }
            ctx.memory(|memory| memory.area_rect(Id::unique("dialog")))
                .expect("dialog area rect")
        };

        let general = measure(Tab::General, false);
        let google_drive = measure(Tab::GoogleDrive, false);
        let agents_off = measure(Tab::Agents, false);
        let agents_on = measure(Tab::Agents, true);

        for (name, rect) in [
            ("Google Drive", google_drive),
            ("Agents (off)", agents_off),
            ("Agents (on)", agents_on),
        ] {
            assert!(
                (rect.min.x - general.min.x).abs() < 0.5
                    && (rect.min.y - general.min.y).abs() < 0.5
                    && (rect.width() - general.width()).abs() < 0.5
                    && (rect.height() - general.height()).abs() < 0.5,
                "{name} rect {rect:?} shifted from General rect {general:?}"
            );
        }
    }
}
