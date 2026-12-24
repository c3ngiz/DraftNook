//! What dev mode adds to layers: notes, and frames that are ready to be built.

use std::time::{Duration, SystemTime};

use draftnook_doc::{Annotation, NodeId, Topic, web_link};
use draftnook_editor::{Editor, ReadyFrame};
use draftnook_ui::fonts::Icon;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, FieldResult, Theme, button, dropdown, fonts, icon_button, section, text_field,
};
use eframe::egui::{Align2, OpenUrl, Rect, Sense, Ui, vec2};

use crate::ago::ago;
use crate::canvas::overlay::position;

/// Whether a frame is ready, and buttons to change that.
pub fn status(ui: &mut Ui, theme: &Theme, editor: &mut Editor, frame: NodeId) {
    if !editor.can_be_ready(frame) {
        return;
    }
    let ready = editor
        .ready_frames()
        .iter()
        .find(|ready| ready.node == frame);
    let ready = ready.cloned();
    if let Some(ready) = &ready {
        let color = match ready.changed {
            true => theme.status_danger,
            false => theme.status_success,
        };
        ui.colored_label(color, state(ready));
    }
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.unwrap_or_default().as_secs();
    ui.horizontal(|ui| {
        let label = match &ready {
            None => Some("Mark as ready"),
            Some(ready) if ready.changed => Some("Ready again"),
            Some(_) => None,
        };
        if let Some(label) = label
            && button(ui, theme, label, ButtonKind::Secondary).clicked()
        {
            editor.mark_ready(frame, Some(now));
        }
        if ready.is_some() && button(ui, theme, "Not ready", ButtonKind::Secondary).clicked() {
            editor.mark_ready(frame, None);
        }
    });
}

fn state(ready: &ReadyFrame) -> String {
    let since = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(ready.since));
    // A file can contain any number.
    let since = since.unwrap_or(SystemTime::UNIX_EPOCH);
    let since = ago(since, SystemTime::now());
    match ready.changed {
        true => format!("Ready {since}, changed since"),
        false => format!("Ready {since}"),
    }
}

/// All ready frames. A click shows one.
pub fn ready_list(ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
    let frames = editor.ready_frames().to_vec();
    section(ui, theme, "Ready to build", None, |ui| {
        if frames.is_empty() {
            ui.weak("Nothing yet. Select a frame to mark it.");
        }
        for frame in frames {
            let Some(name) = editor
                .document()
                .node(frame.node)
                .map(|node| node.name.clone())
            else {
                continue;
            };
            ui.push_id(frame.node, |ui| {
                if button(ui, theme, &name, ButtonKind::Secondary).clicked() {
                    editor.show_layer(frame.page, frame.node);
                }
                ui.weak(state(&frame));
            });
        }
    });
}

/// The notes of a layer, which can be changed here.
pub fn notes(ui: &mut Ui, theme: &Theme, editor: &mut Editor, layer: NodeId) {
    if editor.document().is_inside_instance(layer) {
        return;
    }
    let Some(node) = editor.source().node(layer) else {
        return;
    };
    let mut notes = node.annotations.clone();
    let before = notes.clone();
    let action = Some((Icon::Plus, "Add a note"));
    let (added, removed) = section(ui, theme, "Notes", action, |ui| {
        let mut removed = None;
        for (index, note) in notes.iter_mut().enumerate() {
            let remove = ui.push_id((layer, index), |ui| edit(ui, theme, note)).inner;
            if remove {
                removed = Some(index);
            }
        }
        removed
    });
    if let Some(index) = removed {
        notes.remove(index);
    }
    if added {
        notes.push(Annotation::default());
    }
    if notes != before {
        editor.annotate(layer, notes);
    }
}

/// Returns whether the note should be removed.
fn edit(ui: &mut Ui, theme: &Theme, note: &mut Annotation) -> bool {
    let mut remove = false;
    ui.horizontal(|ui| {
        let width = ui.available_width() - height::CONTROL - space::S;
        ui.allocate_ui(vec2(width, height::CONTROL), |ui| {
            let names = Topic::ALL.map(|topic| topic.to_string());
            let options = Topic::ALL.iter().zip(&names);
            let options: Vec<_> = options
                .map(|(topic, name)| (*topic, name.as_str()))
                .collect();
            let mut topic = Some(note.topic);
            dropdown(ui, theme, "About", &mut topic, &options);
            note.topic = topic.unwrap_or_default();
        });
        remove = icon_button(ui, theme, Icon::Minus, "Remove the note", None, false).clicked();
    });
    let mut text = note.text.clone();
    if text_field(ui, theme, "Note", &mut text, None) == FieldResult::Committed {
        note.text = text;
    }
    let mut link = note.link.clone();
    let is_wrong = !link.is_empty() && web_link(&link).is_none();
    let error = is_wrong.then_some("Needs https://");
    if text_field(ui, theme, "Link", &mut link, error) == FieldResult::Committed {
        note.link = link;
    }
    if let Some(link) = web_link(&note.link) {
        let open = button(ui, theme, "Open the link", ButtonKind::Secondary);
        if open.on_hover_text(link).clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(link));
        }
    }
    ui.add_space(space::S);
    remove
}

/// A numbered sign at every layer with notes. Returns the layer of the clicked one.
pub fn signs(ui: &Ui, theme: &Theme, editor: &Editor) -> Option<NodeId> {
    let mut clicked = None;
    for (index, layer) in editor.annotated().into_iter().enumerate() {
        // Hidden layers are not in the scene.
        let Some(item) = editor.scene().item(layer) else {
            continue;
        };
        let bounds = item.bounds();
        let corner = position(ui, editor, (bounds.x1, bounds.y0).into());
        let rect = Rect::from_center_size(corner, vec2(space::XL, space::XL));
        let id = ui.scope_id().with(("note", layer));
        let sign = ui.interact(rect, id, Sense::CLICK);
        ui.painter()
            .circle_filled(corner, rect.width() / 2.0, theme.accent);
        let font = fonts::semibold(fonts::size::LABEL);
        let number = (index + 1).to_string();
        let color = theme.text_on_accent;
        ui.painter()
            .text(corner, Align2::CENTER_CENTER, number, font, color);
        if sign.clicked() {
            clicked = Some(layer);
        }
        let notes = editor.document().node(layer).map(|node| &node.annotations);
        sign.on_hover_ui(|ui| {
            for note in notes.into_iter().flatten() {
                ui.label(format!("{}: {}", note.topic, note.text));
            }
        });
    }
    clicked
}
