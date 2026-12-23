use std::cell::RefCell;

use draftnook_doc::{
    BindTarget, MAX_LENGTH, Node, Prop, StyleKind, TextAlign, TextCase, TextContent, TextList,
    TextSizing, VerticalAlign,
};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_text::FontFamily;
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    Icon, Theme, dropdown, icon_button, pair, search_dropdown, section, section_with,
};
use eframe::egui::{Align, Layout, Ui, vec2};

use super::paints::Look;
use super::variables::{bindable, only_variable};
use super::{Number, styles};
use crate::font_preview;

/// Only for text layers.
pub fn show(ui: &mut Ui, look: &mut Look, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| content(node).is_some()) {
        return None;
    }
    let theme = look.theme;
    let kind = StyleKind::Text;
    let is_styled = styles::common(layers, kind).is_some();
    let look = RefCell::new(look);
    let button = |ui: &mut Ui| match is_styled {
        true => None,
        false => styles::open_button(ui, &mut look.borrow_mut(), layers, kind),
    };
    let (chosen, edit) = section_with(ui, "Typography", button, |ui| {
        let font = match is_styled {
            true => styles::current(ui, &mut look.borrow_mut(), layers, kind).flatten(),
            false => font(ui, theme, layers),
        };
        let (paragraphs, case) = pair(
            ui,
            |ui| {
                number("Paragraphs", 0.0..=MAX_LENGTH, "").show(
                    ui,
                    theme,
                    layers,
                    |node| content(node).map_or(0.0, |text| text.paragraph_spacing),
                    |node, spacing| change(node, |text| text.paragraph_spacing = spacing),
                )
            },
            |ui| choice(ui, theme, layers, "Case", &CASES, |text| &mut text.case),
        );
        let alignment = buttons(ui, theme, layers, &ALIGNMENT);
        let style = buttons(ui, theme, layers, &STYLE);
        let (sizing, truncate) = pair(
            ui,
            |ui| choice(ui, theme, layers, "Size", &SIZINGS, |text| &mut text.sizing),
            |ui| truncate(ui, theme, layers),
        );
        let words = only_variable(ui, theme, layers, BindTarget::Content, "Text");
        let edits = [
            font, paragraphs, case, alignment, style, sizing, truncate, words,
        ];
        edits.into_iter().flatten().next()
    });
    edit.or(chosen)
}

/// What matters on a board, where all texts of a layer have the same look.
pub fn on_board(ui: &mut Ui, look: &Look, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| content(node).is_some()) {
        return None;
    }
    let theme = look.theme;
    section(ui, theme, "Text", None, |ui| {
        let size = number("Size", TextContent::SIZES, "").show(
            ui,
            theme,
            layers,
            |node| content(node).map_or(0.0, |text| text.size),
            |node, size| change(node, |text| text.size = size),
        );
        let alignment = buttons(ui, theme, layers, &ALIGNMENT[..3]);
        let style = buttons(ui, theme, layers, &[BOLD, STYLE[0], STYLE[1], STYLE[2]]);
        size.or(alignment).or(style)
    })
    .1
}

/// The part that a text style contains.
pub fn font(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let editor = layers.editor();
    let families = editor.fonts().families();
    let family = family(ui, theme, editor, layers, &families);
    let (weight, size) = pair(
        ui,
        |ui| weight(ui, theme, layers, &families),
        |ui| {
            bindable(ui, theme, layers, &[BindTarget::FontSize], "Size", |ui| {
                number("Size", TextContent::SIZES, "").show(
                    ui,
                    theme,
                    layers,
                    |node| content(node).map_or(0.0, |text| text.size),
                    |node, size| change(node, |text| text.size = size),
                )
            })
        },
    );
    let (line_height, letters) = pair(
        ui,
        |ui| line_height(ui, theme, layers),
        |ui| {
            number("Letters", TextContent::LETTER_SPACINGS, "%").show(
                ui,
                theme,
                layers,
                |node| content(node).map_or(0.0, |text| text.letter_spacing),
                |node, spacing| change(node, |text| text.letter_spacing = spacing),
            )
        },
    );
    family.or(weight).or(size).or(line_height).or(letters)
}

const CASES: [(TextCase, &str); 4] = [
    (TextCase::Original, "As typed"),
    (TextCase::Upper, "UPPER"),
    (TextCase::Lower, "lower"),
    (TextCase::Title, "Title"),
];

const SIZINGS: [(TextSizing, &str); 3] = [
    (TextSizing::AutoWidth, "Auto width"),
    (TextSizing::AutoHeight, "Auto height"),
    (TextSizing::Fixed, "Fixed size"),
];

/// Buttons that turn something on and off. A function gets whether it should be on.
type Switch = (Icon, &'static str, fn(&mut TextContent, bool));

const ALIGNMENT: [Switch; 7] = [
    (Icon::TextAlignStart, "Align left", |text, _| {
        text.align = TextAlign::Left;
    }),
    (Icon::TextAlignCenter, "Align center", |text, _| {
        text.align = TextAlign::Center;
    }),
    (Icon::TextAlignEnd, "Align right", |text, _| {
        text.align = TextAlign::Right;
    }),
    (Icon::TextAlignJustify, "Justify", |text, _| {
        text.align = TextAlign::Justified;
    }),
    (Icon::AlignVerticalJustifyStart, "Align top", |text, _| {
        text.vertical = VerticalAlign::Top;
    }),
    (
        Icon::AlignVerticalJustifyCenter,
        "Align middle",
        |text, _| {
            text.vertical = VerticalAlign::Middle;
        },
    ),
    (Icon::AlignVerticalJustifyEnd, "Align bottom", |text, _| {
        text.vertical = VerticalAlign::Bottom;
    }),
];

const BOLD: Switch = (Icon::Bold, "Bold", |text, on| {
    text.weight = if on { 700 } else { 400 };
});

const STYLE: [Switch; 5] = [
    (Icon::Italic, "Italic", |text, on| text.italic = on),
    (Icon::Underline, "Underline", |text, on| text.underline = on),
    (Icon::Strikethrough, "Strikethrough", |text, on| {
        text.strikethrough = on;
    }),
    (Icon::List, "Bullets", |text, on| {
        text.list = if on {
            TextList::Bullets
        } else {
            TextList::None
        };
    }),
    (Icon::ListOrdered, "Numbers", |text, on| {
        text.list = if on {
            TextList::Numbers
        } else {
            TextList::None
        };
    }),
];

fn buttons(ui: &mut Ui, theme: &Theme, layers: &Layers, switches: &[Switch]) -> Option<Edit> {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let mut edit = None;
        for (icon, name, set) in switches {
            // It is on where turning it on changes nothing.
            let is_on = layers.all(|node| {
                content(node).is_some_and(|text| {
                    let mut changed = text.clone();
                    set(&mut changed, true);
                    changed == *text
                })
            });
            if icon_button(ui, theme, *icon, name, None, is_on).clicked() {
                let ops = layers.change(|node| change(node, |text| set(text, !is_on)));
                edit = Some(Edit { ops, done: true });
            }
        }
        edit
    });
    row.inner
}

/// A dropdown for one property of the texts.
fn choice<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    name: &str,
    options: &[(T, &str)],
    property: fn(&mut TextContent) -> &mut T,
) -> Option<Edit> {
    let value = |node: &Node| content(node).map(|text| *property(&mut text.clone()));
    let mut value = layers.common(value).flatten();
    let changed = dropdown(ui, theme, name, &mut value, options);
    let value = value.filter(|_| changed)?;
    Some(Edit {
        ops: layers.change(|node| change(node, |text| *property(text) = value)),
        done: true,
    })
}

/// A button to show only some lines, and how many.
fn truncate(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let show = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let is_on = layers.all(|node| content(node).is_some_and(|text| text.max_lines.is_some()));
        if icon_button(ui, theme, Icon::Ellipsis, "Truncate", None, is_on).clicked() {
            let lines = (!is_on).then_some(1);
            let ops = layers.change(|node| change(node, |text| text.max_lines = lines));
            return Some(Edit { ops, done: true });
        }
        if !is_on {
            return None;
        }
        let size = vec2(ui.available_width(), height::CONTROL);
        let field = ui.allocate_ui(size, |ui| {
            number("Lines", 1.0..=1000.0, "").show(
                ui,
                theme,
                layers,
                |node| {
                    content(node)
                        .and_then(|text| text.max_lines)
                        .map_or(1.0, f64::from)
                },
                |node, lines| change(node, |text| text.max_lines = Some(lines.round() as u32)),
            )
        });
        field.inner
    };
    let size = vec2(ui.available_width(), height::CONTROL);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Min), show)
        .inner
}

fn content(node: &Node) -> Option<&TextContent> {
    node.kind.texts().first()
}

fn change(node: &Node, change: impl Fn(&mut TextContent)) -> Vec<Prop> {
    let mut kind = node.kind.clone();
    kind.texts_mut().iter_mut().for_each(change);
    vec![Prop::Kind(kind)]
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
