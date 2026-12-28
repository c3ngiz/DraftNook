//! Separate window for connecting and syncing designs with Google Drive via OAuth.

use std::time::SystemTime;

use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, button, checkbox, fonts};
use eframe::egui::{
    CentralPanel, Color32, Context, Frame, Key, Margin, RichText, ScrollArea, TextEdit,
    ViewportBuilder, ViewportCommand, ViewportId,
};

use crate::ago::ago;
use crate::google_drive::{GoogleDrive, SyncStatus};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    Close,
    SignIn,
    ImportOAuthJson,
    OpenCloudConsole,
    CancelSignIn,
    Disconnect,
    SyncNow,
}

#[derive(Default)]
pub struct GoogleDriveDialog;

impl GoogleDriveDialog {
    pub fn viewport_id() -> ViewportId {
        ViewportId::from_hash_of("connect_google_drive")
    }

    pub fn focus(ctx: &Context) {
        ctx.send_viewport_cmd_to(Self::viewport_id(), ViewportCommand::Focus);
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        drive: &mut GoogleDrive,
        has_saved_file: bool,
    ) -> Option<Answer> {
        let builder = ViewportBuilder::default()
            .with_title("Connect Google Drive")
            .with_inner_size([440.0, 340.0])
            .with_min_inner_size([380.0, 260.0]);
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
                    RichText::new("Connect Google Drive")
                        .font(fonts::semibold(fonts::size::DIALOG_TITLE)),
                );
                ui.add_space(space::XS);
                ui.weak(format!(
                    "Automatically back up saved designs to the \"{}\" folder in Google Drive.",
                    drive.config.folder_name
                ));
                ui.add_space(space::L);

                ScrollArea::vertical().show(ui, |ui| {
                    if drive.is_connected() {
                        let email = drive.account_email().unwrap_or("Google Drive");
                        ui.label(format!("Connected as {email}"));
                        ui.add_space(space::S);
                        let mut auto = Some(drive.config.auto_sync);
                        if checkbox(ui, theme, "Sync designs automatically on save", &mut auto) {
                            drive.config.auto_sync = auto == Some(true);
                            drive.save_config();
                        }
                        ui.add_space(space::S);
                        ui.horizontal_wrapped(|ui| {
                            let sync = ui
                                .add_enabled_ui(has_saved_file, |ui| {
                                    button(ui, theme, "Sync now", ButtonKind::Secondary)
                                })
                                .inner;
                            if sync.clicked() {
                                answer = Some(Answer::SyncNow);
                            }
                            if button(ui, theme, "Disconnect", ButtonKind::Danger).clicked() {
                                answer = Some(Answer::Disconnect);
                            }
                        });
                    } else if drive.is_connecting() {
                        ui.label("Complete sign-in in your browser…");
                        ui.add_space(space::S);
                        if button(ui, theme, "Cancel sign-in", ButtonKind::Secondary).clicked() {
                            answer = Some(Answer::CancelSignIn);
                        }
                    } else if drive.has_oauth_app() {
                        ui.label(
                            "Sign in with your Google account to grant access to DraftNook files.",
                        );
                        ui.add_space(space::S);
                        ui.horizontal_wrapped(|ui| {
                            if button(ui, theme, "Sign in with Google", ButtonKind::Primary)
                                .clicked()
                            {
                                answer = Some(Answer::SignIn);
                            }
                            if button(ui, theme, "Change OAuth JSON…", ButtonKind::Secondary)
                                .clicked()
                            {
                                answer = Some(Answer::ImportOAuthJson);
                            }
                        });
                    } else {
                        ui.label(
                            "Google OAuth needs a Desktop app credentials JSON file from Google Cloud Console once. After importing it, DraftNook signs in directly through your browser.",
                        );
                        ui.add_space(space::S);
                        if button(
                            ui,
                            theme,
                            "Import OAuth credentials JSON…",
                            ButtonKind::Primary,
                        )
                        .clicked()
                        {
                            answer = Some(Answer::ImportOAuthJson);
                        }
                    }

                    ui.add_space(space::M);
                    ui.weak("Google Cloud OAuth client");
                    ui.horizontal_wrapped(|ui| {
                        if button(ui, theme, "Open Google Cloud Console", ButtonKind::Secondary)
                            .clicked()
                        {
                            answer = Some(Answer::OpenCloudConsole);
                        }
                        if drive.is_connected()
                            && button(ui, theme, "Change OAuth JSON…", ButtonKind::Secondary)
                                .clicked()
                        {
                            answer = Some(Answer::ImportOAuthJson);
                        }
                    });

                    ui.add_space(space::M);
                    match drive.status() {
                        SyncStatus::Disconnected => {
                            ui.weak("Uses Google OAuth 2.0 (PKCE) with drive.file scope only.");
                        }
                        SyncStatus::Connecting => {
                            ui.weak("Waiting for Google OAuth redirect on localhost…");
                        }
                        SyncStatus::Idle => {
                            ui.weak("Ready to sync automatically when you save.");
                        }
                        SyncStatus::Syncing(file) => {
                            ui.label(format!("Syncing {file}…"));
                        }
                        SyncStatus::Synced { file, at } => {
                            let when = ago(*at, SystemTime::now());
                            ui.label(format!("Synced {file} ({when})."));
                        }
                        SyncStatus::Error(error) => {
                            let mut text = error.as_str();
                            ui.add(
                                TextEdit::multiline(&mut text)
                                    .frame(Frame::NONE)
                                    .background_color(Color32::TRANSPARENT)
                                    .desired_rows(1)
                                    .desired_width(f32::INFINITY)
                                    .text_color(theme.status_danger),
                            );
                        }
                    }

                    ui.add_space(space::L);
                    if button(ui, theme, "Done", ButtonKind::Secondary).clicked() {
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
