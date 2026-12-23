use draftnook_doc::{MAX_LENGTH, Node, NodeKind, Prop, TextContent};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_text::FontFamily;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Icon, Theme, dropdown, icon_button, pair, search_dropdown, section};
use eframe::egui::{Align, Layout, Ui, vec2};

use super::Number;
use crate::font_preview;

/// Only for text layers.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| content(node).is_some()) {
        return None;
    }
    let families = editor.fonts().families();
    let (_, edit) = section(ui, theme, "Typography", None, |ui| {
        let family = family(ui, theme, editor, layers, &families);
        let (weight, size) = pair(
            ui,
            |ui| weight(ui, theme, layers, &families),
            |ui| {
                let get = |text: &TextContent| text.size;
                number("Size", TextContent::SIZES, "").show(
                    ui,
                    theme,
                    layers,
                    |node| content(node).map_or(0.0, get),
                    |node, size| change(node, |text| text.size = size),
                )
            },
        );
        let (line_height, italic) = pair(
            ui,
            |ui| line_height(ui, theme, layers),
            |ui| {
                // Otherwise, the button would become as wide as the column.
                ui.horizontal(|ui| {
                    let is_italic =
                        layers.all(|node| content(node).is_some_and(|text| text.italic));
                    let button = icon_button(ui, theme, Icon::Italic, "Italic", None, is_italic);
                    button.clicked().then(|| Edit {
                        ops: layers.change(|node| change(node, |text| text.italic = !is_italic)),
                        done: true,
                    })
                })
                .inner
            },
        );
        let (letters, paragraphs) = pair(
            ui,
            |ui| {
                number("Letters", TextContent::LETTER_SPACINGS, "%").show(
                    ui,
                    theme,
                    layers,
                    |node| content(node).map_or(0.0, |text| text.letter_spacing),
                    |node, spacing| change(node, |text| text.letter_spacing = spacing),
                )
            },
            |ui| {
                number("Paragraphs", 0.0..=MAX_LENGTH, "").show(
                    ui,
                    theme,
                    layers,
                    |node| content(node).map_or(0.0, |text| text.paragraph_spacing),
                    |node, spacing| change(node, |text| text.paragraph_spacing = spacing),
                )
            },
        );
        let edits = [
            family,
            weight,
            size,
            line_height,
            italic,
            letters,
            paragraphs,
        ];
        edits.into_iter().flatten().next()
    });
    edit
}

fn content(node: &Node) -> Option<&TextContent> {
    match &node.kind {
        NodeKind::Text(content) => Some(content),
        _ => None,
    }
}

fn change(node: &Node, change: impl FnOnce(&mut TextContent)) -> Vec<Prop> {
    let Some(mut content) = content(node).cloned() else {
        return vec![];
    };
    change(&mut content);
    vec![Prop::Kind(NodeKind::Text(content))]
}

fn number<'a>(label: &'a str, range: std::ops::RangeInclusive<f64>, unit: &'a str) -> Number<'a> {
    Number { label, range, unit }
}

fn family(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    layers: &Layers,
    families: &[FontFamily],
) -> Option<Edit> {
    let chosen = layers.common(|node| content(node).map(|text| text.family.clone()));
    let chosen = chosen.flatten();
    let current = families
        .iter()
        .position(|family| Some(&family.name) == chosen.as_ref());
    let label = chosen.as_deref().unwrap_or("Mixed");
    let names: Vec<_> = families.iter().map(|family| family.name.as_str()).collect();
    let new = search_dropdown(
        ui,
        theme,
        "Font",
        label,
        &names,
        current,
        |ui, area, index| {
            font_preview::draw(ui, theme, editor.fonts(), names[index], area);
        },
    )?;
    let ops = layers.change(|node| change(node, |text| text.family = names[new].to_owned()));
    Some(Edit { ops, done: true })
}

fn weight(ui: &mut Ui, theme: &Theme, layers: &Layers, families: &[FontFamily]) -> Option<Edit> {
    let name = layers.common(|node| content(node).map(|text| text.family.clone()));
    let name = name.flatten();
    let family = families
        .iter()
        .find(|family| Some(&family.name) == name.as_ref());
    let steps: Vec<u16> = (100..=900).step_by(100).collect();
    let mut weights = family.map_or(steps, |family| family.weights.clone());
    let mut value = layers
        .common(|node| content(node).map(|text| text.weight))
        .flatten();
    // The document can ask for a weight that this font does not have.
    if let Some(value) = value
        && !weights.contains(&value)
    {
        weights.push(value);
        weights.sort_unstable();
    }
    let labels: Vec<_> = weights.iter().map(|weight| weight_name(*weight)).collect();
    let options: Vec<_> = weights
        .iter()
        .zip(&labels)
        .map(|(weight, label)| (*weight, label.as_str()))
        .collect();
    let changed = dropdown(ui, theme, "Weight", &mut value, &options);
    let weight = value.filter(|_| changed)?;
    Some(Edit {
        ops: layers.change(|node| change(node, |text| text.weight = weight)),
        done: true,
    })
}

fn weight_name(weight: u16) -> String {
    let name = match weight {
        100 => "Thin",
        200 => "Extra light",
        300 => "Light",
        400 => "Regular",
        500 => "Medium",
        600 => "Semibold",
        700 => "Bold",
        800 => "Extra bold",
        900 => "Black",
        _ => return weight.to_string(),
    };
    name.to_owned()
}

/// The height in use, and a button that lets it follow the size of the font.
fn line_height(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let show = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let is_automatic =
            layers.all(|node| content(node).is_some_and(|text| text.line_height.is_none()));
        let name = "Automatic line height";
        let button = icon_button(ui, theme, Icon::WandSparkles, name, None, is_automatic);
        if button.clicked() && !is_automatic {
            let ops = layers.change(|node| change(node, |text| text.line_height = None));
            return Some(Edit { ops, done: true });
        }
        let size = vec2(ui.available_width(), height::CONTROL);
        let field = ui.allocate_ui(size, |ui| {
            number("Line", 1.0..=MAX_LENGTH, "").show(
                ui,
                theme,
                layers,
                |node| content(node).map_or(0.0, TextContent::used_line_height),
                |node, height| change(node, |text| text.line_height = Some(height)),
            )
        });
        field.inner
    };
    let size = vec2(ui.available_width(), height::CONTROL);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Min), show)
        .inner
}
