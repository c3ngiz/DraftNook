//! Native macOS application menu bar (`DraftNook`, `File`, `Agents`, `Connections`, `Window`).

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use draftnook_editor::Command;
use eframe::egui::Context;
use muda::{AboutMetadata, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Command(Command),
    ConnectAgents,
    ShowAgentsPanel,
    ConnectGoogleDrive,
    SyncGoogleDrive,
}

pub struct MacOsMenu {
    /// Must stay alive for the lifetime of the app so NSApp keeps the menu bar.
    _menu: Menu,
    rx: Receiver<MenuAction>,
}

impl MacOsMenu {
    pub fn install(ctx: &Context) -> Option<Self> {
        let menu = Menu::new();
        let mut actions: HashMap<MenuId, MenuAction> = HashMap::new();

        let mut item = |label: &str, action: MenuAction| {
            let entry = MenuItem::new(label, true, None);
            actions.insert(entry.id().clone(), action);
            entry
        };

        let app_menu = Submenu::new("DraftNook", true);
        let settings_item = item("Settings…", MenuAction::Command(Command::Settings));
        let about = AboutMetadata {
            name: Some("DraftNook".to_owned()),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            ..Default::default()
        };
        app_menu
            .append_items(&[
                &PredefinedMenuItem::about(Some("About DraftNook"), Some(about)),
                &PredefinedMenuItem::separator(),
                &settings_item,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(Some("Hide DraftNook")),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::quit(Some("Quit DraftNook")),
            ])
            .ok()?;

        let file_menu = Submenu::new("File", true);
        let new_file = item("New Design", MenuAction::Command(Command::NewFile));
        let new_board = item("New Board", MenuAction::Command(Command::NewBoard));
        let new_deck = item("New Deck", MenuAction::Command(Command::NewDeck));
        let open_file = item("Open…", MenuAction::Command(Command::OpenFile));
        let library = item("Library", MenuAction::Command(Command::ShowLibrary));
        let new_window = item("New Window", MenuAction::Command(Command::NewWindow));
        let save = item("Save", MenuAction::Command(Command::Save));
        let save_as = item("Save As…", MenuAction::Command(Command::SaveAs));
        let file_agents = item("Connect Agents…", MenuAction::ConnectAgents);
        let file_drive = item("Connect Google Drive…", MenuAction::ConnectGoogleDrive);
        file_menu
            .append_items(&[
                &new_file,
                &new_board,
                &new_deck,
                &open_file,
                &library,
                &new_window,
                &PredefinedMenuItem::separator(),
                &save,
                &save_as,
                &PredefinedMenuItem::separator(),
                &file_agents,
                &file_drive,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::close_window(None),
            ])
            .ok()?;

        let agents_menu = Submenu::new("Agents", true);
        let connect_agents = item("Connect Agents…", MenuAction::ConnectAgents);
        let agents_panel = item("Agents Panel", MenuAction::ShowAgentsPanel);
        agents_menu
            .append_items(&[&connect_agents, &agents_panel])
            .ok()?;

        let connections_menu = Submenu::new("Connections", true);
        let connect_drive = item("Connect Google Drive…", MenuAction::ConnectGoogleDrive);
        let sync_drive = item("Sync to Google Drive", MenuAction::SyncGoogleDrive);
        connections_menu
            .append_items(&[&connect_drive, &sync_drive])
            .ok()?;

        let window_menu = Submenu::new("Window", true);
        window_menu
            .append_items(&[
                &PredefinedMenuItem::minimize(None),
                &PredefinedMenuItem::maximize(None),
            ])
            .ok()?;

        menu.append_items(&[
            &app_menu,
            &file_menu,
            &agents_menu,
            &connections_menu,
            &window_menu,
        ])
        .ok()?;

        menu.init_for_nsapp();
        window_menu.set_as_windows_menu_for_nsapp();

        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            if let Some(action) = actions.get(event.id()).copied() {
                if let Ok(sender) = tx.lock() {
                    let _ = sender.send(action);
                }
                ctx.request_repaint();
            }
        })));

        Some(Self { _menu: menu, rx })
    }

    pub fn poll(&self) -> Vec<MenuAction> {
        let mut pending = Vec::new();
        while let Ok(action) = self.rx.try_recv() {
            pending.push(action);
        }
        pending
    }
}
