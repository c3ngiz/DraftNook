//! What agents have done in this design, and how to take it back.

use std::time::{Duration, SystemTime};

use draftnook_doc::{Document, NodeId, PageId, Parent};
use draftnook_editor::{Editor, WayBack};
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    ButtonKind, Icon, Theme, TreeRow, button, entry, fonts, icon_button, tree_row, wide_button,
};
use eframe::egui::{
    Align, Frame, Label, Layout, Margin, Response, RichText, ScrollArea, Sense, Ui, vec2,
};

use super::layers;
use crate::agents::{Agents, Change, State};
use crate::ago::ago;

/// More names would push the older changes out of the panel.
const MAX_NAMES: usize = 5;
const MINUTE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct AgentsPanel {
    /// The step of the older change that shows its button.
    open: Option<u64>,
}

impl AgentsPanel {
    /// Returns whether the settings should open.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        agents: &Agents,
        editor: &mut Editor,
    ) -> bool {
        // The times get older.
        ui.ctx().request_repaint_after(MINUTE);
        let mut settings = header(ui, theme);
        settings |= state(ui, theme, agents);
        let changes: Vec<_> = agents.changes(editor).collect();
        let Some(((newest, way), earlier)) = changes.split_first() else {
            if agents.state() != State::Off {
                ui.add_space(space::S);
                ui.horizontal_top(|ui| {
                    ui.add_space(space::S);
                    ui.vertical(|ui| ui.weak("What agents change in this design appears here."));
                });
            }
            return settings;
        };
        let mut undo = None;
        ui.add_space(space::XS);
        ScrollArea::vertical().show(ui, |ui| {
            if card(ui, theme, editor, newest, *way) {
                undo = Some(newest.step);
            }
            undo = undo.or(self.earlier(ui, theme, editor, earlier));
        });
        if let Some(step) = undo {
            editor.undo_agents_to(step);
        }
        settings
    }

    fn earlier(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        editor: &Editor,
        changes: &[(&Change, WayBack)],
    ) -> Option<u64> {
        if changes.is_empty() {
            return None;
        }
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.set_min_height(height::CONTROL);
            ui.add_space(space::S);
            ui.label(RichText::new("Earlier").font(fonts::semibold(fonts::size::BODY)));
        });
        ui.spacing_mut().item_spacing.y = 0.0;
        let (mut active, mut undo) = (None, None);
        for (index, (change, way)) in changes.iter().enumerate() {
            let is_open = self.open == Some(change.step);
            let content = |ui: &mut Ui| {
                if let Some(reason) = blocked(editor, *way) {
                    ui.small(reason);
                    return None;
                }
                // The newest one is not in this list.
                ui.small(match index {
                    0 => "Takes back this change and the one after it.".to_owned(),
                    _ => format!("Takes back this change and the {} after it.", index + 1),
                });
                ui.add_space(space::XS);
                let fill = theme.surface_field;
                Some(wide_button(ui, theme, Icon::Undo2, "Undo to here", fill))
            };
            let text = (change.text.as_str(), &*when(change.time));
            let shown = ui.push_id(change.step, |ui| entry(ui, theme, text, is_open, content));
            let shown = shown.inner;
            if shown.is_active() {
                active = Some(change.step);
            }
            if shown.button.is_some_and(|button| button.clicked()) {
                undo = Some(change.step);
            }
        }
        if active != self.open {
            self.open = active;
            ui.ctx().request_repaint();
        }
        undo
    }
}

fn header(ui: &mut Ui, theme: &Theme) -> bool {
    let row = ui.horizontal(|ui| {
        ui.add_space(space::S);
        ui.label(RichText::new("Agents").font(fonts::semibold(fonts::size::TITLE)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let name = "Settings of the connection";
            icon_button(ui, theme, Icon::SlidersHorizontal, name, None, false).clicked()
        })
        .inner
    });
    row.inner
}

/// A point and a text. Returns whether the settings should open.
fn state(ui: &mut Ui, theme: &Theme, agents: &Agents) -> bool {
    let state = agents.state();
    let (color, title) = match state {
        State::Off => (theme.text_muted, "The connection is off"),
        State::Problem => (theme.status_danger, "The connection has a problem"),
        State::Waiting => (theme.text_muted, "No agent is connected"),
        State::Connected => (theme.status_success, "An agent is connected"),
    };
    let text = match state {
        State::Off => "Switch it on, and AI agents can work on the open design with you.",
        _ => agents.status(),
    };
    let row = ui.horizontal_top(|ui| {
        ui.add_space(space::S);
        let line = ui.text_style_height(&eframe::egui::TextStyle::Body);
        let (point, _) = ui.allocate_exact_size(vec2(space::S, line), Sense::hover());
        ui.painter().circle_filled(point.center(), space::XS, color);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = space::XXS;
            ui.label(RichText::new(title).font(fonts::medium(fonts::size::BODY)));
            ui.weak(text);
            if state != State::Off {
                return false;
            }
            ui.add_space(space::XS);
            button(ui, theme, "Settings…", ButtonKind::Secondary).clicked()
        })
        .inner
    });
    row.inner
}

/// The newest change with its layers. Returns whether to take it back.
fn card(ui: &mut Ui, theme: &Theme, editor: &mut Editor, change: &Change, way: WayBack) -> bool {
    let frame = Frame::new()
        .fill(theme.surface_field)
        .corner_radius(radius::MENU)
        .inner_margin(Margin::same(space::M as i8));
    let card = frame.show(ui, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.weak(when(change.time));
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                let title = RichText::new(&change.text).font(fonts::semibold(fonts::size::BODY));
                ui.add(Label::new(title).truncate());
            });
        });
        names(ui, theme, editor, &change.layers);
        match blocked(editor, way) {
            Some(reason) => {
                ui.weak(reason);
                None
            }
            None => {
                let fill = theme.surface_selected;
                Some(wide_button(ui, theme, Icon::Undo2, "Undo", fill))
            }
        }
    });
    card.inner.is_some_and(|button: Response| button.clicked())
}

/// A click on a name selects the layer.
fn names(ui: &mut Ui, theme: &Theme, editor: &mut Editor, layers: &[NodeId]) {
    // The others were deleted since then.
    let known = layers
        .iter()
        .filter_map(|id| Some((*id, page_of(editor.document(), *id)?)));
    let known: Vec<_> = known.collect();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (id, page) in known.iter().take(MAX_NAMES) {
            let document = editor.document();
            let Some(node) = document.node(*id) else {
                continue;
            };
            let row = TreeRow {
                name: &node.name,
                icon: layers::icon(document, *id),
                icon_color: layers::icon_color(theme, document, *id),
                depth: 0,
                open: None,
                selected: editor.selection().contains(id),
                masked: false,
                muted: !node.visible,
                actions: &[],
            };
            let row = ui.push_id(id, |ui| tree_row(ui, theme, &row)).inner;
            if row.response.on_hover_text("Select this layer").clicked() {
                if editor.page() != *page {
                    editor.show_page(*page);
                }
                editor.select(*id);
            }
        }
    });
    if known.len() > MAX_NAMES {
        ui.weak(format!("and {} more", known.len() - MAX_NAMES));
    }
}

fn page_of(document: &Document, layer: NodeId) -> Option<PageId> {
    match document.node(layer)?.parent {
        Parent::Page(page) => Some(page),
        Parent::Node(parent) => page_of(document, parent),
    }
}

/// Why a change cannot be taken back here.
fn blocked(editor: &Editor, way: WayBack) -> Option<&'static str> {
    match way {
        _ if editor.is_dev_mode() => Some("Leave the dev mode to take it back."),
        WayBack::Steps(_) => None,
        WayBack::Blocked | WayBack::Gone => Some("You have changed something since."),
    }
}

fn when(time: SystemTime) -> String {
    let now = SystemTime::now();
    match now.duration_since(time) {
        Ok(age) if age >= MINUTE => ago(time, now),
        _ => "Just now".to_owned(),
    }
}
