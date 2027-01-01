//! The lists of fills and strokes. The first row is in front, like in the layer tree.

use std::cell::RefCell;

use draftnook_doc::kurbo::Size;
use draftnook_doc::{
    BlendMode, Color, Document, Fill, Gradient, GradientKind, GradientStop, ImageMode, MAX_LENGTH,
    Node, Paint, Prop, Stroke, StyleKind, VariableId,
};
use draftnook_editor::{Edit, Editor, Layers, NEW_FILL, NEW_STROKE, StopPlace};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ColorStop, Icon, Rgba, Theme, dropdown, gradient_bar, icon_button, number_field, paint_button,
};
use eframe::egui::{self, Align, Id, Layout, Ui, vec2};

use super::{effects, stroke, styles};
use crate::inspector::colors::{color_or_variable, color_value, rgba};
use crate::inspector::list::{change_lists, list};
use crate::settings::FadePreset;

/// What every row needs.
pub struct Look<'a> {
    pub theme: &'a Theme,
    pub editor: &'a Editor,
    /// The stop of a gradient that was chosen in this frame.
    pub stop: Option<StopPlace>,
    /// The first layer before the current drag. Numbers are dragged by a distance from
    /// there.
    pub saved: Option<Node>,
    /// Something about styles that the editor must do.
    pub request: Option<styles::Request>,
    /// The variable that gets the color. It cannot use what depends on it.
    pub edited: Option<VariableId>,
    /// User-saved mask fade presets from application settings.
    pub fade_presets: &'a [FadePreset],
    /// A custom mask fade preset change requested by the inspector this frame.
    pub fade_preset: Option<effects::FadePresetRequest>,
}

impl Look<'_> {
    fn saved(&self, is_stroke: bool, index: usize) -> Option<&Fill> {
        let node = self.saved.as_ref()?;
        match is_stroke {
            true => node.strokes.get(index).map(|stroke| &stroke.fill),
            false => node.fills.get(index),
        }
    }
}

pub fn fills(ui: &mut Ui, look: &mut Look, layers: &Layers) -> Option<Edit> {
    let size = layers.first().map_or(Size::ZERO, |node| node.size);
    let shown = layers.common(|node| node.fills.clone());
    let theme = look.theme;
    look.saved = layers.first_saved().cloned();
    let kind = StyleKind::Fills;
    if styles::common(layers, kind).is_some() {
        return styles::styled_section(ui, look, layers, kind, "Fill");
    }
    // The button in the title and the rows both need it.
    let look = RefCell::new(look);
    let mut chosen = None;
    let button = |ui: &mut Ui| {
        chosen = styles::open_button(ui, &mut look.borrow_mut(), layers, kind);
    };
    let result = list(
        ui,
        theme,
        "Fill",
        shown.as_deref(),
        button,
        |ui, fill, index| {
            row(
                ui,
                &mut look.borrow_mut(),
                layers,
                fill,
                size,
                (false, index),
            )
        },
    );
    let Some(result) = result else {
        return chosen;
    };
    let new = Fill::solid(NEW_FILL);
    Some(change_lists(
        layers,
        result,
        |node| &node.fills,
        new,
        Prop::Fills,
    ))
}

pub fn strokes(ui: &mut Ui, look: &mut Look, layers: &Layers) -> Option<Edit> {
    look.saved = layers.first_saved().cloned();
    let size = layers.first().map_or(Size::ZERO, |node| node.size);
    let shown = layers.common(|node| node.strokes.clone());
    let mut settings = None;
    let theme = look.theme;
    let result = list(
        ui,
        theme,
        "Stroke",
        shown.as_deref(),
        |_| {},
        |ui, stroke, index| {
            let edit = row(ui, look, layers, &stroke.fill, size, (true, index));
            let edit = edit.map(|(fill, done)| {
                (
                    Stroke {
                        fill,
                        ..stroke.clone()
                    },
                    done,
                )
            });
            settings = settings
                .take()
                .or(stroke::show(ui, theme, layers, stroke, index));
            edit
        },
    );
    let Some(result) = result else {
        return settings;
    };
    Some(change_lists(
        layers,
        result,
        |node| &node.strokes,
        NEW_STROKE,
        Prop::Strokes,
    ))
}

pub fn eye(ui: &mut Ui, theme: &Theme, visible: bool) -> bool {
    let (icon, name) = match visible {
        true => (Icon::Eye, "Hide"),
        false => (Icon::EyeOff, "Show"),
    };
    icon_button(ui, theme, icon, name, None, false).clicked()
}

/// Color, hex text and visibility of one fill. `place` says whether it belongs to a
/// stroke, and its index in the list.
fn row(
    ui: &mut Ui,
    look: &mut Look,
    layers: &Layers,
    fill: &Fill,
    layer: Size,
    (is_stroke, index): (bool, usize),
) -> Option<(Fill, bool)> {
    let theme = look.theme;
    let saved = look.saved(is_stroke, index).unwrap_or(fill).clone();
    let mut result = None;
    // Images and patterns take several lines. The button belongs to the first one.
    ui.horizontal_top(|ui| {
        let width = ui.available_width() - height::CONTROL - space::XS;
        let size = vec2(width, height::CONTROL);
        let edit = ui.allocate_ui(size, |ui| match &fill.paint {
            Paint::Solid(_) | Paint::Gradient(_) => {
                // A style is not on the canvas, so the editor does not remember its stop.
                let id = ui.scope_id().with("stop");
                let place = match layers.is_style() {
                    true => ui.data(|data| data.get_temp(id)),
                    false => look.editor.stop_place(),
                };
                let place = place.filter(|place: &StopPlace| {
                    (place.is_stroke, place.index) == (is_stroke, index)
                });
                let mut stop = place.map_or(0, |place| place.stop);
                let (edit, is_open) = paint(ui, look, (fill, &saved), &mut stop);
                if layers.is_style() {
                    let place = StopPlace {
                        is_stroke,
                        index,
                        stop,
                    };
                    ui.data_mut(|data| data.insert_temp(id, place));
                    return edit;
                }
                // While the colors are open, the canvas shows the gradient.
                look.stop = look.stop.or(is_open.then_some(StopPlace {
                    is_stroke,
                    index,
                    stop,
                }));
                edit
            }
            Paint::Image { .. } => image(ui, theme, look.editor.shown(), layer, (fill, &saved)),
            Paint::Pattern { .. } => pattern(ui, theme, look.editor.shown(), (fill, &saved)),
        });
        result = edit.inner;
        if eye(ui, theme, fill.visible) {
            let mut fill = fill.clone();
            fill.visible = !fill.visible;
            result = Some((fill, true));
        }
    });
    result
}

/// The button that opens everything about a color or a gradient, and beside it the most
/// important value as text. Also returns whether the popup is open.
fn paint(
    ui: &mut Ui,
    look: &Look,
    (fill, saved): (&Fill, &Fill),
    stop: &mut usize,
) -> (Option<(Fill, bool)>, bool) {
    let mut is_open = false;
    let theme = look.theme;
    let stops = stops(fill);
    let (edit, picked) = paint_button(ui, theme, "Color", &stops, |ui, button| {
        is_open = true;
        paint_choice(ui, look, button, fill, stop)
    });
    if let Some(color) = picked {
        let fill = with_stop_color(fill, *stop, Color::new(color));
        return (Some((fill, true)), is_open);
    }
    let size = vec2(ui.available_width(), height::CONTROL);
    let typed = ui.allocate_ui(size, |ui| match fill.color() {
        Some(old) => {
            let new = color_value(ui, look, old)?;
            Some((with_color(fill, new), true))
        }
        None => {
            let value = Some(fill.opacity * 100.0);
            let edit = number_field(ui, theme, "Opacity", value, "%")?;
            let opacity = edit.change.apply(saved.opacity * 100.0, &(0.0..=100.0)) / 100.0;
            let fill = Fill {
                opacity,
                ..saved.clone()
            };
            Some((fill, edit.done))
        }
    });
    (edit.or(typed.inner), is_open)
}

fn paint_choice(
    ui: &mut Ui,
    look: &Look,
    button: Id,
    fill: &Fill,
    selected: &mut usize,
) -> Option<(Fill, bool)> {
    let theme = look.theme;
    let kind = match &fill.paint {
        Paint::Gradient(gradient) => Some(gradient.kind),
        _ => None,
    };
    let mut result = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        for (choice, icon, name) in PAINT_KINDS {
            let is_current = *choice == kind;
            let response = icon_button(ui, theme, *icon, name, None, is_current);
            if response.clicked() && !is_current {
                result = Some((with_kind(fill, *choice), true));
            }
        }
    });
    let mut stops = stops(fill);
    if kind.is_some()
        && let Some(done) = gradient_bar(ui, theme, &mut stops, selected)
    {
        result = Some((with_stops(fill, &stops), done));
    }
    let color = match &fill.paint {
        Paint::Gradient(gradient) => {
            let stops = &gradient.stops;
            stops.get(*selected).or(stops.first())?.color
        }
        _ => fill.color()?,
    };
    let edit = color_or_variable(ui, look, button, color);
    let edit = edit.map(|(color, done)| (with_stop_color(fill, *selected, color), done));
    let blend = blend_choice(ui, theme, fill.blend).map(|blend| {
        let fill = Fill {
            blend,
            ..fill.clone()
        };
        (fill, true)
    });
    result.or(edit).or(blend)
}

fn blend_choice(ui: &mut Ui, theme: &Theme, old: BlendMode) -> Option<BlendMode> {
    let mut blend = Some(old);
    let changed = dropdown(ui, theme, "Blend mode", &mut blend, &BlendMode::ALL);
    blend.filter(|_| changed)
}

const PAINT_KINDS: &[(Option<GradientKind>, Icon, &str)] = &[
    (None, Icon::Square, "Solid"),
    (
        Some(GradientKind::Linear),
        Icon::MoveDown,
        "Linear gradient",
    ),
    (
        Some(GradientKind::Radial),
        Icon::CircleDot,
        "Radial gradient",
    ),
    (
        Some(GradientKind::Angular),
        Icon::RotateCw,
        "Angular gradient",
    ),
    (
        Some(GradientKind::Diamond),
        Icon::Diamond,
        "Diamond gradient",
    ),
];

/// A plain color counts as one stop.
fn stops(fill: &Fill) -> Vec<ColorStop> {
    if let Paint::Gradient(gradient) = &fill.paint {
        let stop = |stop: &GradientStop| ColorStop {
            offset: stop.offset as f32,
            color: rgba(stop.color),
        };
        return gradient.stops.iter().map(stop).collect();
    }
    let color = fill.color().map(rgba);
    let stop = color.map(|color| ColorStop { offset: 0.0, color });
    stop.into_iter().collect()
}

fn with_stops(fill: &Fill, stops: &[ColorStop]) -> Fill {
    let mut fill = fill.clone();
    if let Paint::Gradient(gradient) = &mut fill.paint {
        let old = gradient.stops.clone();
        // The bar does not know variables. What looks the same is still connected.
        let color = |shown: Rgba| {
            let old = old.iter().find(|stop| rgba(stop.color) == shown);
            old.map_or(Color::new(shown), |stop| stop.color)
        };
        let stop = |stop: &ColorStop| GradientStop {
            offset: stop.offset.into(),
            color: color(stop.color),
        };
        gradient.stops = stops.iter().map(stop).collect();
    }
    fill
}

fn with_stop_color(fill: &Fill, stop: usize, color: Color) -> Fill {
    let mut fill = fill.clone();
    match &mut fill.paint {
        Paint::Gradient(gradient) => {
            if let Some(stop) = gradient.stops.get_mut(stop) {
                stop.color = color;
            }
            fill
        }
        _ => with_color(&fill, color),
    }
}

/// Keeps as much of the colors as possible. `None` stands for a plain color.
fn with_kind(fill: &Fill, kind: Option<GradientKind>) -> Fill {
    let mut stops = stops(fill);
    let Some(kind) = kind else {
        let color = stops.first().map(|stop| Color::new(stop.color));
        return with_color(fill, color.unwrap_or(Color::hex(0)));
    };
    if let [only] = stops[..] {
        // Fades out, so the change is visible at once.
        let [red, green, blue, _] = only.color;
        stops.push(ColorStop {
            offset: 1.0,
            color: [red, green, blue, 0.0],
        });
    }
    let opacity = match fill.paint {
        // Its opacity is already part of the first stop.
        Paint::Solid(_) => 1.0,
        _ => fill.opacity,
    };
    let fill = Fill {
        paint: Paint::Gradient(Gradient::new(kind, vec![])),
        opacity,
        ..fill.clone()
    };
    with_stops(&fill, &stops)
}

/// How a picture is placed in a layer of this size.
fn image(
    ui: &mut Ui,
    theme: &Theme,
    document: &Document,
    layer: Size,
    (fill, saved): (&Fill, &Fill),
) -> Option<(Fill, bool)> {
    let Paint::Image { asset, mode } = fill.paint else {
        return None;
    };
    let info = document.asset(asset)?;
    let picture = Size::new(info.width.into(), info.height.into());
    let modes = [
        (ImageMode::Fill, "Fill image"),
        (ImageMode::Fit, "Fit image"),
        (mode.to_crop(picture, layer), "Crop image"),
        (
            ImageMode::Tile {
                // Two of them beside or below each other.
                scale: ImageMode::Fit.area(picture, layer).width() / picture.width / 2.0,
            },
            "Tile image",
        ),
    ];
    let name = match mode {
        ImageMode::Fill => "Fill image",
        ImageMode::Fit => "Fit image",
        ImageMode::Crop(_) => "Crop image",
        ImageMode::Tile { .. } => "Tile image",
    };
    let options = modes.map(|(_, name)| (name, name));
    let mut chosen = Some(name);
    let mut mode = mode;
    let mut done = true;
    let mut is_changed = false;
    let mut blend = None;
    ui.vertical(|ui| {
        if dropdown(ui, theme, "Image", &mut chosen, &options)
            && let Some((new, _)) = modes.iter().find(|(_, name)| Some(*name) == chosen)
        {
            mode = *new;
            is_changed = true;
        }
        if let ImageMode::Tile { scale } = &mut mode
            && let Some(edit) = number_field(ui, theme, "Scale", Some(*scale * 100.0), "%")
        {
            if let Paint::Image {
                mode: ImageMode::Tile { scale: saved },
                ..
            } = saved.paint
            {
                *scale = saved;
            }
            *scale = edit.change.apply(*scale * 100.0, &(1.0..=10_000.0)) / 100.0;
            (is_changed, done) = (true, edit.done);
        }
        blend = blend_choice(ui, theme, fill.blend);
    });
    let paint = Paint::Image { asset, mode };
    let fill = Fill {
        paint,
        blend: blend.unwrap_or(fill.blend),
        ..fill.clone()
    };
    (is_changed || blend.is_some()).then_some((fill, done))
}

/// Text that is level with the buttons beside it.
fn line(ui: &mut Ui, text: &str) {
    let size = vec2(ui.available_width(), height::CONTROL);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(size.x);
        ui.add(egui::Label::new(text).truncate());
    });
}

fn pattern(
    ui: &mut Ui,
    theme: &Theme,
    document: &Document,
    (shown, saved): (&Fill, &Fill),
) -> Option<(Fill, bool)> {
    let mut fill = saved.clone();
    let Paint::Pattern {
        source,
        spacing: shown_spacing,
        scale: shown_scale,
    } = shown.paint
    else {
        return None;
    };
    let Paint::Pattern {
        mut spacing,
        mut scale,
        ..
    } = fill.paint
    else {
        return None;
    };
    let name = document.node(source).map(|node| node.name.as_str());
    ui.vertical(|ui| {
        let text = format!("Pattern: {}", name.unwrap_or("deleted layer"));
        line(ui, &text);
        let gap = number_field(ui, theme, "Spacing", Some(shown_spacing), "");
        if let Some(edit) = &gap {
            spacing = edit.change.apply(spacing, &(0.0..=MAX_LENGTH));
        }
        let size = number_field(ui, theme, "Scale", Some(shown_scale * 100.0), "%");
        if let Some(edit) = &size {
            let range = Fill::PATTERN_SCALE;
            let percent = range.start() * 100.0..=range.end() * 100.0;
            scale = edit.change.apply(scale * 100.0, &percent) / 100.0;
        }
        let blend = blend_choice(ui, theme, shown.blend);
        fill.blend = blend.unwrap_or(fill.blend);
        fill.paint = Paint::Pattern {
            source,
            spacing,
            scale,
        };
        gap.or(size).map(|edit| edit.done).or(blend.map(|_| true))
    })
    .inner
    .map(|done| (fill, done))
}

/// The picker has one opacity, which becomes that of the fill.
fn with_color(fill: &Fill, color: Color) -> Fill {
    let (color, opacity) = match color.variable {
        // The variable decides about both.
        Some(_) => (color, 1.0),
        None => (color.with_alpha(1.0), f64::from(color.alpha)),
    };
    Fill {
        paint: Paint::Solid(color),
        opacity,
        ..fill.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspector::colors::rgba;

    #[test]
    fn changing_the_kind_keeps_the_colors() {
        let mut fill = Fill::solid(Color::hex(0xF2A33A));
        fill.opacity = 0.5;
        let linear = with_kind(&fill, Some(GradientKind::Linear));
        let colors = stops(&linear);
        assert_eq!(colors.len(), 2);
        assert_eq!([colors[0].color[3], colors[1].color[3]], [0.5, 0.0]);
        let radial = with_kind(&linear, Some(GradientKind::Radial));
        assert_eq!(stops(&radial), colors);
        assert_eq!(with_kind(&radial, None), fill);
    }

    #[test]
    fn the_picker_keeps_the_visible_color() {
        let mut fill = Fill::solid(Color::hex(0xF2A33A).with_alpha(0.5));
        fill.opacity = 0.5;
        let color = rgba(fill.color().unwrap());
        let same = with_color(&fill, Color::new(color));
        assert_eq!(rgba(same.color().unwrap()), color);
    }
}
