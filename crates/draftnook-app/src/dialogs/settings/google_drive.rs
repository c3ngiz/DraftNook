//! Google Drive OAuth tab inside the settings modal.

use std::time::SystemTime;

use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, button, checkbox};
use eframe::egui::{Color32, Frame, TextEdit, Ui};

use super::Answer;
use crate::ago::ago;
use crate::google_drive::{GoogleDrive, SyncStatus};

pub(super) fn has_primary_action(drive: &GoogleDrive) -> bool {
    !drive.is_connected() && !drive.is_connecting()
}

pub(super) fn show(
    ui: &mut Ui,
    theme: &Theme,
    drive: &mut GoogleDrive,
    has_saved_file: bool,
) -> Option<Answer> {
    let mut answer = None;
    ui.weak(format!(
        "Automatically back up saved designs to the \"{}\" folder in Google Drive.",
        drive.config.folder_name
    ));
    ui.add_space(space::M);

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
                answer = Some(Answer::SyncGoogleDriveNow);
            }
            if button(ui, theme, "Disconnect", ButtonKind::Danger).clicked() {
                answer = Some(Answer::DisconnectGoogleDrive);
            }
        });
    } else if drive.is_connecting() {
        ui.label("Complete sign-in in your browser…");
        ui.add_space(space::S);
        if button(ui, theme, "Cancel sign-in", ButtonKind::Secondary).clicked() {
            answer = Some(Answer::CancelGoogleDriveSignIn);
        }
    } else if drive.has_oauth_app() {
        ui.label("Sign in with your Google account to grant access to DraftNook files.");
        ui.add_space(space::S);
        ui.horizontal_wrapped(|ui| {
            if button(ui, theme, "Sign in with Google", ButtonKind::Primary).clicked() {
                answer = Some(Answer::SignInGoogleDrive);
            }
            if button(ui, theme, "Change OAuth JSON…", ButtonKind::Secondary).clicked() {
                answer = Some(Answer::ImportGoogleDriveOAuthJson);
            }
        });
    } else {
        ui.label(
            "Google OAuth needs a Desktop app credentials JSON file from Google Cloud Console once. After importing it, DraftNook signs in directly through your browser.",
        );
        ui.add_space(space::S);
        let label = "Import OAuth credentials JSON…";
        if button(ui, theme, label, ButtonKind::Primary).clicked() {
            answer = Some(Answer::ImportGoogleDriveOAuthJson);
        }
    }

    ui.add_space(space::L);
    super::field_label(ui, theme, "Google Cloud OAuth client");
    ui.add_space(space::XS);
    ui.horizontal_wrapped(|ui| {
        let label = "Open Google Cloud Console";
        if button(ui, theme, label, ButtonKind::Secondary).clicked() {
            answer = Some(Answer::OpenGoogleCloudConsole);
        }
        if drive.is_connected()
            && button(ui, theme, "Change OAuth JSON…", ButtonKind::Secondary).clicked()
        {
            answer = Some(Answer::ImportGoogleDriveOAuthJson);
        }
    });

    ui.add_space(space::M);
    let dot = match drive.status() {
        SyncStatus::Disconnected => theme.text_muted,
        SyncStatus::Connecting | SyncStatus::Syncing(_) => theme.accent_line,
        SyncStatus::Idle | SyncStatus::Synced { .. } => theme.status_success,
        SyncStatus::Error(_) => theme.status_danger,
    };
    super::status_box(ui, theme, dot, |ui| match drive.status() {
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
    });

    answer
}
