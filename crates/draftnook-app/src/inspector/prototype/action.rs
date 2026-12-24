//! The settings of one action.

use draftnook_doc::{
    Action, Branch, Collection, CollectionId, ExpressionError, MAX_CONDITIONS, Mode, ModeId,
    Overlay, OverlayPlace, web_link,
};
use draftnook_editor::Editor;
use draftnook_ui::{Theme, checkbox, dropdown, text_field};
use eframe::egui::Ui;

use super::named_row;
use super::warn;
use crate::inspector::prototype::{kind, names};

const PLACES: [(OverlayPlace, &str); 6] = [
    (OverlayPlace::Center, "Center"),
    (OverlayPlace::Top, "Top"),
    (OverlayPlace::Bottom, "Bottom"),
    (OverlayPlace::Left, "Left"),
    (OverlayPlace::Right, "Right"),
    (OverlayPlace::Below, "Below the layer"),
];

pub(super) fn action_rows(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    action: &mut Action,
    depth: usize,
) {
    let old = action.clone();
    // Another action keeps as much as it can use.
    let target = old.target().flatten();
    let transition = old.transition().copied().unwrap_or_default();
    let overlay = Overlay::default();
    let url = "https://".to_owned();
    let mut actions = vec![
        (Action::Navigate { target, transition }, "Navigate to"),
        (Action::Back, "Back"),
        (Action::ScrollTo { target, transition }, "Scroll to"),
        (Action::OpenLink { url }, "Open link"),
        (
            Action::OpenOverlay {
                target,
                overlay,
                transition,
            },
            "Open overlay",
        ),
        (Action::SwapOverlay { target, transition }, "Swap overlay"),
        (Action::CloseOverlay, "Close overlay"),
    ];
    let change = Action::ChangeTo { target, transition };
    let layer = editor.selection().first();
    let has_variants = layer.is_some_and(|layer| !editor.targets(*layer, &change).is_empty());
    if has_variants || matches!(old, Action::ChangeTo { .. }) {
        actions.push((change, "Change to"));
    }
    let collections = editor.document().collections();
    let variables = collections.iter().flat_map(|all| &all.variables);
    let variables = variables.map(|variable| (Some(variable.id), variable.name.as_str()));
    let variables: Vec<_> = variables.collect();
    let set = Action::SetVariable {
        variable: None,
        to: String::new(),
    };
    if !variables.is_empty() || matches!(old, Action::SetVariable { .. }) {
        actions.push((set, "Set variable"));
    }
    let modes = mode_names(collections);
    if !modes.is_empty() || matches!(old, Action::SetMode { .. }) {
        actions.push((Action::SetMode { mode: None }, "Set mode"));
    }
    if depth < MAX_CONDITIONS || matches!(old, Action::If { .. }) {
        // What happened always until now happens under a condition.
        let branch = Branch {
            condition: String::new(),
            actions: vec![old],
        };
        let condition = Action::If {
            branches: vec![branch],
            otherwise: vec![],
        };
        actions.push((condition, "If"));
    }
    kind(ui, theme, "Action", action, &actions);
    if let Action::OpenLink { url } = action {
        let error = web_link(url)
            .is_none()
            .then_some("Needs https:// or http://");
        text_field(ui, theme, "Address", url, error);
    }
    let Some(layer) = layer else {
        return;
    };
    match action {
        Action::SetVariable { variable, to } => {
            chosen(ui, theme, "Variable", variable, variables);
            if let Some(variable) = *variable {
                let modes = editor.document().modes_at(*layer);
                formula(
                    ui,
                    theme,
                    editor,
                    "New value, like count + 1",
                    to,
                    |typed| editor.document().new_value(variable, typed, &modes).err(),
                );
            }
        }
        Action::SetMode { mode } => {
            let modes = modes
                .iter()
                .map(|(mode, name)| (Some(*mode), name.as_str()));
            chosen(ui, theme, "Mode", mode, modes.collect());
        }
        _ => {}
    }
    let targets = editor.targets(*layer, action);
    let is_possible = editor.document().is_possible(editor.page(), action);
    if let Some(target) = action.target_mut() {
        let mut options = vec![(None, "Choose…")];
        options.extend(names(editor, &targets, Some));
        if target.is_some_and(|target| !targets.contains(&target)) {
            options.push((*target, "Not on this page"));
        }
        let mut chosen = Some(*target);
        if dropdown(ui, theme, "Target", &mut chosen, &options) {
            *target = chosen.flatten();
        }
        if target.is_some() && !is_possible {
            warn(ui, theme, "Its target is gone, so nothing happens.");
        }
    }
    if let Action::OpenOverlay { overlay, .. } = action {
        let mut place = Some(overlay.place);
        named_row(ui, "Place", |ui| {
            if dropdown(ui, theme, "Place", &mut place, &PLACES) {
                overlay.place = place.unwrap_or_default();
            }
        });
        for (label, value) in [
            ("Dim background", &mut overlay.dims),
            ("Close when clicking outside", &mut overlay.closes_outside),
        ] {
            let mut state = Some(*value);
            if checkbox(ui, theme, label, &mut state) {
                *value = state.unwrap_or(*value);
            }
        }
    }
}

/// Like "Colors: Dark". A collection with a single mode has nothing to choose.
fn mode_names(collections: &[Collection]) -> Vec<((CollectionId, ModeId), String)> {
    let choices = collections.iter().filter(|all| all.modes.len() > 1);
    let modes = choices.flat_map(|all| {
        let name = |mode: &Mode| format!("{}: {}", all.name, mode.name);
        all.modes
            .iter()
            .map(move |mode| ((all.id, mode.id), name(mode)))
    });
    modes.collect()
}

/// A dropdown for something that is not decided at first, and that can be deleted later.
pub(super) fn chosen<T: Copy + PartialEq>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    value: &mut Option<T>,
    mut options: Vec<(Option<T>, &str)>,
) {
    options.insert(0, (None, "Choose…"));
    if !options.iter().any(|(option, _)| option == value) {
        options.push((*value, "Deleted"));
    }
    let mut now = Some(*value);
    if dropdown(ui, theme, name, &mut now, &options) {
        *value = now.flatten();
    }
}

pub(super) fn formula(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    name: &str,
    stored: &mut String,
    check: impl Fn(&str) -> Option<ExpressionError>,
) {
    let old = editor.document().typed_formula(stored);
    let mut typed = old.clone();
    // An error says at which character of the shown text it is.
    let error = check(&typed).map(|error| error.to_string());
    text_field(ui, theme, name, &mut typed, error.as_deref());
    if typed != old {
        *stored = editor.document().stored_formula(&typed);
    }
}
