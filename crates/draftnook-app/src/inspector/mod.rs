//! The properties of the selected layers.
//!
//! Data flows down and edits flow up: each section reads the layers and returns what
//! should change. Only the editor changes the document.

mod appearance;
mod auto_layout;
mod board;
pub mod colors;
mod constraints;
pub mod effects;
mod export;
mod guides;
pub mod instance;
pub mod list;
pub mod paints;
mod picker;
mod points;
mod position;
mod properties;
mod prototype;
mod scale;
mod sizing;
mod stroke;
pub mod styles;
mod typography;
pub mod variables;
mod variants;

use std::ops::RangeInclusive;

use draftnook_doc::{Color, DocumentKind, MAX_LENGTH, Node, NodeKind, Prop, StyleKind};
use draftnook_editor::{Command, Edit, Editor, Ink, Layers, Stamp, StopPlace, Tool};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    FieldResult, Icon, Theme, fonts, number_field, pair, right_end, section, segmented_control,
    text_field,
};
use eframe::egui::{Align, Label, Layout, RichText, ScrollArea, Ui, vec2};
use picker::Picker;

use crate::exporter::File;
use crate::menus::command_buttons;
use crate::panels::layers;
use crate::previews::Previews;
use crate::settings::FadePreset;

/// What the inspector asks for in one frame.
#[derive(Default)]
pub struct Requests {
    pub edit: Option<Edit>,
    pub command: Option<Command>,
    pub stop: Option<StopPlace>,
    /// Selects the layers with this color.
    pub color: Option<Color>,
    /// Of the pencil.
    pub smoothness: Option<f64>,
    /// Of the marker, the highlighter or the stamps.
    pub ink: Option<Ink>,
    pub stamp: Option<Stamp>,
    pub export: Option<Vec<File>>,
    pub instance: Option<instance::Request>,
    pub style: Option<styles::Request>,
    pub fade_preset: Option<effects::FadePresetRequest>,
}

pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    previews: &mut Previews,
    fade_presets: &[FadePreset],
) -> Requests {
    if editor.is_prototyping {
        return Requests {
            edit: prototype::show(ui, theme, editor),
            ..Requests::default()
        };
    }
    let mut look = paints::Look {
        theme,
        editor,
        stop: None,
        saved: None,
        request: None,
        edited: None,
        fade_presets,
        fade_preset: None,
    };
    if editor.document().kind() == DocumentKind::Board {
        return board::show(ui, theme, &mut look);
    }
    let smoothness = pencil(ui, theme, editor);
    let layers = editor.layers();
    let Some(first) = layers.first() else {
        let page = editor.shown().page(editor.page());
        let area = ScrollArea::vertical().id_salt("page");
        let edit = area.show(ui, |ui| {
            let background = page.and_then(|page| colors::background(ui, &look, page));
            background.or(styles::all(ui, &mut look))
        });
        return Requests {
            edit: edit.inner,
            style: look.request,
            smoothness,
            ..Requests::default()
        };
    };
    let icon = layers::icon(editor.document(), editor.selection()[0]);
    let mut command = header(ui, theme, editor, &layers, first, icon).or(align(ui, theme, editor));
    if not_combined(editor) {
        let text = "These shapes could not be combined. The parts are shown instead.";
        ui.label(RichText::new(text).color(theme.status_danger));
    }
    let (mut color, mut export, mut instance) = (None, None, None);
    let edit = ScrollArea::vertical()
        // Fields of other layers are other fields. Otherwise, a number that is still
        // being typed could end up in the layer that was clicked meanwhile.
        .id_salt(editor.selection())
        .show(ui, |ui| {
            let mut picker = Picker {
                theme,
                editor,
                previews,
            };
            instance = instance::show(ui, &mut picker);
            let set = variants::set(ui, theme, editor);
            instance = instance.take().or(set.map(instance::Request::Variant));
            let property = properties::define(ui, &mut picker);
            let property = property.or_else(|| properties::link(ui, theme, editor, &layers));
            instance = instance
                .take()
                .or(property.map(instance::Request::Property));
            let scale = scale::show(ui, theme, editor);
            let points = points::show(ui, theme, editor);
            let position = position::show(ui, theme, editor, &layers)
                .or(scale)
                .or(points);
            let ids = editor.selection().iter();
            let is_own = !ids
                .clone()
                .any(|id| editor.document().origin(*id).is_some());
            let (layout, clicked) = auto_layout::show(ui, theme, &layers, is_own);
            command = command.or(clicked);
            let appearance = appearance::show(ui, theme, &layers);
            let typography = typography::show(ui, &mut look, &layers);
            let mut edit = position.or(layout).or(appearance).or(typography);
            let mut show = |ui: &mut Ui, list| match list {
                List::Fill => paints::fills(ui, &mut look, &layers),
                List::Stroke => paints::strokes(ui, &mut look, &layers),
                List::Effect => effects::show(ui, &mut look, &layers),
                List::Guides => guides::show(ui, &mut look, &layers),
                List::Export => {
                    let (edit, files) = export::show(ui, theme, editor, &layers);
                    export = files;
                    edit
                }
            };
            let lists = List::ALL
                .into_iter()
                .filter(|list| list.fits(editor, &layers));
            // The empty ones stand together below the others.
            let (empty, full): (Vec<_>, Vec<_>) = lists.partition(|list| list.is_empty(&layers));
            for list in full {
                edit = edit.or(show(ui, list));
            }
            if !empty.is_empty() {
                ui.separator();
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for list in empty {
                        edit = edit.take().or(show(ui, list));
                    }
                });
            }
            // At the end, because there can be many. For a single layer, the lists above
            // already show all of them.
            if layers.count() > 1 || !layers.all(|node| node.children.is_empty()) {
                let (colors, chosen) = colors::selection_colors(ui, &look);
                color = chosen;
                edit = edit.or(colors);
            }
            edit
        })
        .inner;
    let (stop, style, fade_preset) = (look.stop, look.request, look.fade_preset);
    Requests {
        edit,
        command,
        stop,
        color,
        smoothness,
        export,
        instance,
        style,
        fade_preset,
        ..Requests::default()
    }
}

/// The sections with a list, in their order.
#[derive(Clone, Copy)]
enum List {
    Fill,
    Stroke,
    Effect,
    Guides,
    Export,
}

impl List {
    const ALL: [Self; 5] = [
        Self::Fill,
        Self::Stroke,
        Self::Effect,
        Self::Guides,
        Self::Export,
    ];

    /// Whether these layers can have it.
    fn fits(self, editor: &Editor, layers: &Layers) -> bool {
        match self {
            Self::Fill | Self::Stroke => layers.all(|node| node.kind != NodeKind::Group),
            Self::Guides => layers.all(Node::is_frame),
            Self::Export => !editor.is_structure_fixed(),
            Self::Effect => true,
        }
    }

    fn is_empty(self, layers: &Layers) -> bool {
        let has_none = |kind| layers.all(|node| !node.styles.contains_key(&kind));
        match self {
            Self::Fill => layers.all(|node| node.fills.is_empty()) && has_none(StyleKind::Fills),
            Self::Stroke => layers.all(|node| node.strokes.is_empty()),
            Self::Effect => {
                layers.all(|node| node.effects.is_empty()) && has_none(StyleKind::Effects)
            }
            Self::Guides => {
                layers.all(|node| node.guides.is_empty()) && has_none(StyleKind::Guides)
            }
            Self::Export => layers.all(|node| node.exports.is_empty()),
        }
    }
}

/// Only while the pencil is chosen.
fn pencil(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<f64> {
    if editor.tool != Tool::Pencil {
        return None;
    }
    let mut smoothness = Some(editor.smoothness);
    let options = [(0.5, "Low"), (2.0, "Mid"), (6.0, "High")];
    let (_, changed) = section(ui, theme, "Pencil", None, |ui| {
        named_row(ui, "Smoothness", |ui| {
            segmented_control(ui, theme, &mut smoothness, &options)
        })
    });
    smoothness.filter(|_| changed)
}

/// A name on the left and its control on the right.
fn named_row<T>(ui: &mut Ui, name: &str, control: impl FnOnce(&mut Ui) -> T) -> T {
    let label = |ui: &mut Ui| {
        let size = vec2(ui.available_width(), height::CONTROL);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.add(Label::new(name).truncate());
        });
    };
    pair(ui, label, |ui| ui.push_id(name, control).inner).1
}

/// Whether the calculation of the selected boolean group failed.
fn not_combined(editor: &Editor) -> bool {
    let [id] = editor.selection() else {
        return false;
    };
    let node = editor.document().node(*id);
    let is_boolean = node.is_some_and(|node| matches!(node.kind, NodeKind::Boolean { .. }));
    let item = editor.scene().item(*id);
    is_boolean && item.is_some_and(|item| !item.is_combined)
}

fn header(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    layers: &Layers,
    first: &Node,
    icon: Icon,
) -> Option<Command> {
    let name = match layers.count() {
        1 => first.name.clone(),
        count => format!("{count} layers"),
    };
    let hidden = layers.all(|node| !node.visible);
    let locked = layers.all(|node| node.locked);
    let buttons = [
        (
            Command::ToggleLocked,
            if locked { Icon::Lock } else { Icon::LockOpen },
        ),
        (
            Command::ToggleVisible,
            if hidden { Icon::EyeOff } else { Icon::Eye },
        ),
    ];
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.label(fonts::icon(icon, fonts::size::ICON).color(theme.text_muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right_end(ui, |ui| {
                ui.spacing_mut().item_spacing.x = space::XS;
                clicked = command_buttons(ui, theme, editor, &buttons);
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = RichText::new(name).font(fonts::semibold(fonts::size::TITLE));
                ui.add(Label::new(name).truncate());
            });
        });
    });
    clicked
}

/// Only visible while there is something to align to.
fn align(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<Command> {
    let buttons = [
        (Command::AlignLeft, Icon::AlignStartVertical),
        (Command::AlignCenters, Icon::AlignCenterVertical),
        (Command::AlignRight, Icon::AlignEndVertical),
        (Command::AlignTop, Icon::AlignStartHorizontal),
        (Command::AlignMiddles, Icon::AlignCenterHorizontal),
        (Command::AlignBottom, Icon::AlignEndHorizontal),
    ];
    if !editor.is_enabled(Command::AlignLeft) {
        return None;
    }
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        command_buttons(ui, theme, editor, &buttons)
    });
    row.inner
}

const fn degrees(label: &str) -> Number<'_> {
    Number::new(label, -360.0..=360.0, "°")
}

const fn percent(label: &str) -> Number<'_> {
    Number::new(label, 0.0..=100.0, "%")
}

/// A length, or nothing if the field is empty. `shown` is `None` for different values.
fn optional_number(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    shown: Option<Option<f64>>,
) -> Option<Option<f64>> {
    let mut text = match shown {
        Some(number) => number.map_or(String::new(), |number| number.to_string()),
        None => "Mixed".to_owned(),
    };
    if text_field(ui, theme, name, &mut text, None) != FieldResult::Committed {
        return None;
    }
    let number = text.trim().replace(',', ".").parse().ok();
    let number = number.filter(|number| (0.0..=MAX_LENGTH).contains(number));
    // What is no number is forgotten, and the field shows the old one again.
    (number.is_some() || text.trim().is_empty()).then_some(number)
}

/// A number that belongs to one property of the layers.
struct Number<'a> {
    label: &'a str,
    range: RangeInclusive<f64>,
    unit: &'a str,
}

impl<'a> Number<'a> {
    const fn new(label: &'a str, range: RangeInclusive<f64>, unit: &'a str) -> Self {
        Self { label, range, unit }
    }

    /// `with` returns the properties that give a layer the new value.
    fn show(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        layers: &Layers,
        get: impl Fn(&Node) -> f64,
        with: impl Fn(&Node, f64) -> Vec<Prop>,
    ) -> Option<Edit> {
        // What looks the same should not be called mixed.
        let value = layers.common(|node| (get(node) * 100.0).round() / 100.0);
        let edit = number_field(ui, theme, self.label, value, self.unit)?;
        let ops = layers.change(|node| {
            let old = get(node);
            let new = edit.change.apply(old, &self.range);
            if new == old { vec![] } else { with(node, new) }
        });
        Some(Edit {
            ops,
            done: edit.done,
        })
    }
}
