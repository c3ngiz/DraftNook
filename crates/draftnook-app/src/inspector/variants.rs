//! Which variant an instance shows, and the values of a set.

use draftnook_editor::{Editor, VariantChoice, VariantEdit};
use draftnook_ui::{
    ButtonKind, FieldResult, Icon, Theme, button, dropdown, icon_button, section_with, text_field,
    toggle,
};
use eframe::egui::{Align, Layout, RichText, Ui};

use super::named_row;

/// The words that make a property look like a switch.
const SWITCHES: [[&str; 2]; 3] = [["true", "false"], ["yes", "no"], ["on", "off"]];

/// One control for each property of the set that the selected instances belong to.
pub fn choose(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<VariantEdit> {
    let mut edit = None;
    for choice in editor.variant_choices() {
        let new = named_row(ui, &choice.name, |ui| value(ui, theme, &choice));
        if let Some(value) = new {
            edit = Some(VariantEdit::Choose(choice.name, value));
        }
    }
    edit
}

/// Returns a new value.
fn value(ui: &mut Ui, theme: &Theme, choice: &VariantChoice) -> Option<String> {
    let current = choice.current.as_deref();
    if let Some([on, off]) = switch(&choice.values) {
        let mut state = current.map(|current| current == on);
        // The row already shows the name.
        let changed = toggle(ui, theme, "", &mut state);
        return changed.then(|| if state == Some(true) { on } else { off }.to_owned());
    }
    let options: Vec<_> = choice
        .values
        .iter()
        .map(|value| (value.as_str(), value.as_str()))
        .collect();
    let mut current = current;
    let changed = dropdown(ui, theme, &choice.name, &mut current, &options);
    current.filter(|_| changed).map(str::to_owned)
}

/// The values for on and off, as they are written in the set.
fn switch(values: &[String]) -> Option<[&str; 2]> {
    let [first, second] = values else {
        return None;
    };
    let is = |value: &String, word| value.eq_ignore_ascii_case(word);
    SWITCHES.iter().find_map(|[on, off]| match () {
        () if is(first, on) && is(second, off) => Some([first.as_str(), second.as_str()]),
        () if is(first, off) && is(second, on) => Some([second.as_str(), first.as_str()]),
        () => None,
    })
}

/// For a selected set or its variants.
pub fn set(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<VariantEdit> {
    let set = editor.selected_set()?;
    let document = editor.document();
    let variant = match editor.selection() {
        [id] if *id != set => Some(*id),
        _ => None,
    };
    let add = |ui: &mut Ui| {
        let clicked = icon_button(ui, theme, Icon::Plus, "Add property", None, false).clicked();
        clicked.then_some(VariantEdit::AddProperty)
    };
    let (added, edit) = section_with(ui, "Variants", add, |ui| {
        let mut edit = None;
        for (index, (name, _)) in document.variant_options(set).into_iter().enumerate() {
            let row = ui.push_id(index, |ui| match variant {
                Some(id) => {
                    let pairs = document
                        .variants(set)
                        .into_iter()
                        .find(|(other, _)| *other == id);
                    let pairs = pairs.map(|(_, pairs)| pairs).unwrap_or_default();
                    let pair = pairs.into_iter().find(|(other, _)| *other == name);
                    let mut value = pair.map(|(_, value)| value).unwrap_or_default();
                    let changed = named_row(ui, &name, |ui| {
                        text_field(ui, theme, &name, &mut value, None) == FieldResult::Committed
                    });
                    changed.then_some(VariantEdit::SetValue(id, name, value))
                }
                None => property(ui, theme, name),
            });
            edit = edit.or(row.inner);
        }
        let conflicts = document.variant_conflicts(set);
        if !conflicts.is_empty() {
            let text = format!(
                "{} variants cannot be chosen, because they have the same values as another \
                 one, or none.",
                conflicts.len()
            );
            ui.label(RichText::new(text).color(theme.status_danger));
        }
        if button(ui, theme, "Add variant", ButtonKind::Secondary).clicked() {
            edit = Some(VariantEdit::AddVariant);
        }
        edit
    });
    added.or(edit)
}

/// The name of a property, and a button that removes it from all variants.
fn property(ui: &mut Ui, theme: &Theme, name: String) -> Option<VariantEdit> {
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        let remove = icon_button(ui, theme, Icon::Trash2, "Remove property", None, false);
        let mut new = name.clone();
        let field = text_field(ui, theme, "Property", &mut new, None);
        match field {
            FieldResult::Committed => Some(VariantEdit::RenameProperty(name, new)),
            _ => remove
                .clicked()
                .then_some(VariantEdit::RemoveProperty(name)),
        }
    })
    .inner
}

#[cfg(test)]
mod tests {

    #[test]
    fn two_opposite_words_are_a_switch() {
        let switch = |values: &[&str]| {
            let values: Vec<_> = values.iter().map(|value| (*value).to_owned()).collect();
            super::switch(&values).map(|words| words.map(str::to_owned))
        };
        assert_eq!(
            switch(&["False", "True"]),
            Some(["True", "False"].map(str::to_owned))
        );
        assert_eq!(switch(&["On", "No"]), None);
        assert_eq!(switch(&["on"]), None);
    }
}
