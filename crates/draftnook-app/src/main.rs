//! The DraftNook desktop app: opens the window and wires the other crates together.
//!
//! `editor_view` is the window with an open file. Around its `canvas` are the `panels` and
//! the `inspector`, `dialogs` appear in front, and `screens` take its place. The other files
//! help several of them.

// Release builds open without an extra console window. Debug builds keep it for messages.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent_config;
mod agents;
mod ago;
mod canvas;
mod crash;
mod dialogs;
mod editor_view;
mod exporter;
mod font_preview;
mod google_drive;
mod importer;
mod inspector;
#[cfg(target_os = "macos")]
mod macos_menu;
mod menus;
mod panels;
mod previews;
mod saver;
mod screens;
mod settings;
mod shortcuts;
mod thumbnails;
mod updater;

use std::path::PathBuf;

use crash::CrashLog;
use draftnook_doc::{Document, sample};
use draftnook_ui::tokens;
use editor_view::EditorApp;
use eframe::egui;
use eframe::egui_wgpu::RenderState;
use screens::gallery::GalleryApp;
use settings::data_folder;

fn main() -> eframe::Result {
    let crash_log = data_folder().map(|folder| CrashLog::new(&folder.join("crashes")));
    if let Some(log) = &crash_log {
        log.watch_panics();
    }
    let has_flag = |flag: &str| std::env::args_os().any(|argument| argument == flag);
    let show_gallery = has_flag("--gallery");
    let updater::Launch::Editor(session) = updater::startup(show_gallery) else {
        return Ok(());
    };
    let many_layers = has_flag("--many-layers");
    // Not as text, because the name of a file can contain characters that are not valid.
    let path = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|path| !path.as_os_str().as_encoded_bytes().starts_with(b"--"));
    let title = if show_gallery {
        "DraftNook widget gallery"
    } else {
        "DraftNook"
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let icon = icon.expect("the icon is a valid picture");
    let wgpu_options = eframe::egui_wgpu::WgpuConfiguration {
        surface: eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY,
        ..Default::default()
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0])
            .with_icon(icon),
        wgpu_options,
        ..Default::default()
    };
    // Keep the shared installation lock until the entire event loop exits.
    let session = session.as_ref();
    eframe::run_native(
        title,
        options,
        Box::new(move |creation_context| {
            let ctx = &creation_context.egui_ctx;
            if let (Some(log), Some(state)) = (crash_log, &creation_context.wgpu_render_state) {
                watch_graphics(log, state);
            }
            draftnook_ui::apply(ctx, &tokens::DARK, draftnook_text::INTER);
            // egui would use Ctrl+0 for the size of its texts. Here it zooms the canvas.
            ctx.options_mut(|options| options.zoom_with_keyboard = false);
            Ok(if show_gallery {
                Box::new(GalleryApp::new(tokens::DARK))
            } else {
                let document = if many_layers {
                    sample::cards(1000)
                } else {
                    Document::new()
                };
                let mut app = EditorApp::new(ctx, tokens::DARK, document);
                if let Some(session) = session {
                    session.ready()?;
                }
                #[cfg(target_os = "macos")]
                app.install_macos_menu(ctx);
                app.load_fonts(ctx);
                if let Some(folder) = data_folder() {
                    app.start_recovery(&folder.join("recovery"));
                }
                if let Some(settings) = settings::Settings::path() {
                    app.start_library(ctx, settings);
                }
                if let Some(path) = path {
                    app.open(path);
                } else if many_layers {
                    app.close_library();
                }
                Box::new(app)
            })
        }),
    )
}

/// Without the graphics card, the next picture ends the app. Only this says why it is gone.
fn watch_graphics(log: CrashLog, state: &RenderState) {
    let card = state.adapter.get_info();
    state
        .device
        .set_device_lost_callback(move |reason, message| {
            log.write(&format!(
                "lost the graphics card ({reason:?}): {message}\n{card:?}"
            ));
        });
}
