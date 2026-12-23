use draftnook_doc::{BindTarget, BlendMode, MAX_LENGTH, MaskMode, Node, NodeKind, Prop};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    Icon, Theme, checkbox, dropdown, icon_button, number_field, pair, section, segmented_control,
};
use eframe::egui::{Align, Id, Layout, Ui, vec2};

use super::Number;
use super::variables::{bindable, modes, only_variable};

pub fn show(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let (_, edit) = section(ui, theme, "Appearance", None, |ui| {
        let has_corners = layers.all(Node::has_corners);
        // Remembered for all layers, and only until the app is closed.
        let id = Id::unique("separate corners");
        let mut separate = ui.data(|data| data.get_temp(id).unwrap_or(false));
        let (opacity, corner) = pair(
            ui,
            |ui| {
                let get = |node: &Node| node.opacity * 100.0;
                bindable(ui, theme, layers, &[BindTarget::Opacity], "Opacity", |ui| {
                    percent("Opacity").show(ui, theme, layers, get, |_, percent| {
                        vec![Prop::Opacity(percent / 100.0)]
                    })
                })
            },
            |ui| {
                if has_corners {
                    corner_radius(ui, theme, layers, &mut separate)
                } else {
                    None
                }
            },
        );
        let blend = blend(ui, theme, layers);
        ui.data_mut(|data| data.insert_temp(id, separate));
        let four = (has_corners && separate).then(|| four_radii(ui, theme, layers));
        let smoothing = has_corners
            .then(|| corner_smoothing(ui, theme, layers))
            .flatten();
        let clip = clip(ui, theme, layers);
        let setting = settings(ui, theme, layers);
        let visible = only_variable(ui, theme, layers, BindTarget::Visible, "Visibility");
        let mode = mode(ui, theme, layers);
        let mask = mask(ui, theme, layers);
        let edits = [
            opacity,
            corner,
            four.flatten(),
            smoothing,
            clip,
            setting,
            visible,
            mode,
            blend,
            mask,
        ];
        edits.into_iter().flatten().next()
    });
    edit
}

fn blend(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    // For all other layers, both look the same.
    let has_layers = |node: &Node| {
        node.kind.is_group()
            || matches!(
                node.kind,
                NodeKind::Frame { .. } | NodeKind::Section | NodeKind::Instance(_)
            )
    };
    let modes = BlendMode::ALL.map(|(mode, name)| (Some(mode), name));
    let mut options = vec![(None, "Pass through")];
    options.extend(modes);
    if !layers.all(has_layers) {
        options.remove(1);
        options[0] = (None, "Normal");
    }
    let mut blend = layers.common(|node| node.blend);
    let changed = dropdown(ui, theme, "Blend mode", &mut blend, &options);
    let blend = blend?;
    changed.then(|| Edit {
        ops: layers.change(|_| vec![Prop::Blend(blend)]),
        done: true,
    })
}

/// Only for layers that are masks already. A command turns them into one.
fn mask(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| node.mask.is_some()) {
        return None;
    }
    let options = [
        (Some(MaskMode::Alpha), "Alpha"),
        (Some(MaskMode::Outline), "Outline"),
        (Some(MaskMode::Brightness), "Brightness"),
    ];
    let mut mask = layers.common(|node| node.mask);
    let changed = segmented_control(ui, theme, &mut mask, &options);
    let mask = mask?;
    changed.then(|| Edit {
        ops: layers.change(|_| vec![Prop::Mask(mask)]),
        done: true,
    })
}

/// Only for frames.
fn mode(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| matches!(node.kind, NodeKind::Frame { .. })) {
        return None;
    }
    let current = |id| layers.common(|node| node.modes.get(&id).copied());
    let (collection, mode) = modes(ui, theme, layers.editor(), current)?;
    Some(Edit {
        ops: layers.change(|_| vec![Prop::Mode(collection, mode)]),
        done: true,
    })
}

pub const fn degrees(label: &str) -> Number<'_> {
    Number {
        label,
        range: -360.0..=360.0,
        unit: "°",
    }
}

pub const fn percent(label: &str) -> Number<'_> {
    Number {
        label,
        range: 0.0..=100.0,
        unit: "%",
    }
}

/// One number for all corners, and a button to show them separately.
fn corner_radius(ui: &mut Ui, theme: &Theme, layers: &Layers, separate: &mut bool) -> Option<Edit> {
    let content = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        if icon_button(ui, theme, Icon::Scan, "Separate corners", None, *separate).clicked() {
            *separate = !*separate;
        }
        let radii = layers.common(|node| node.corner_radii);
        let same = radii.filter(|radii| radii.iter().all(|radius| *radius == radii[0]));
        let value = same.map(|radii| radii[0]);
        let size = vec2(ui.available_width(), height::CONTROL);
        let field = |ui: &mut Ui| {
            let edit = number_field(ui, theme, "Radius", value, "")?;
            let ops = layers.change(|node| {
                let range = 0.0..=MAX_LENGTH;
                let radii = node.corner_radii.map(|old| edit.change.apply(old, &range));
                if radii == node.corner_radii {
                    return vec![];
                }
                vec![Prop::CornerRadii(radii)]
            });
            let done = edit.done;
            Some(Edit { ops, done })
        };
        let field = |ui: &mut Ui| bindable(ui, theme, layers, &BindTarget::RADII, "Radius", field);
        ui.allocate_ui(size, field).inner
    };
    let size = vec2(ui.available_width(), height::CONTROL);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Min), content)
        .inner
}

/// Only when there are round corners, because it changes nothing else.
fn corner_smoothing(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| node.corner_radii != [0.0; 4]) {
        return None;
    }
    let get = |node: &Node| node.corner_smoothing * 100.0;
    percent("Smoothing").show(ui, theme, layers, get, |_, percent| {
        vec![Prop::CornerSmoothing(percent / 100.0)]
    })
}

fn four_radii(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let field = |ui: &mut Ui, index: usize, label| {
        let number = Number {
            label,
            range: 0.0..=MAX_LENGTH,
            unit: "",
        };
        let get = |node: &Node| node.corner_radii[index];
        let field = |ui: &mut Ui| {
            number.show(ui, theme, layers, get, |node, radius| {
                let mut radii = node.corner_radii;
                radii[index] = radius;
                vec![Prop::CornerRadii(radii)]
            })
        };
        bindable(ui, theme, layers, &[BindTarget::RADII[index]], label, field)
    };
    let top = pair(
        ui,
        |ui| field(ui, 0, "Top left"),
        |ui| field(ui, 1, "Top right"),
    );
    let bottom = pair(
        ui,
        |ui| field(ui, 3, "Bottom left"),
        |ui| field(ui, 2, "Bottom right"),
    );
    top.0.or(top.1).or(bottom.0).or(bottom.1)
}

fn clip(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    if !layers.all(|node| matches!(node.kind, NodeKind::Frame { .. })) {
        return None;
    }
    let mut clip = layers.common(|node| node.kind == NodeKind::Frame { clip: true });
    let changed = checkbox(ui, theme, "Clip content", &mut clip);
    let kind = NodeKind::Frame { clip: clip? };
    changed.then(|| Edit {
        ops: layers.change(|_| vec![Prop::Kind(kind.clone())]),
        done: true,
    })
}

/// A setting that only some kinds of layers have.
struct Setting {
    number: Number<'static>,
    get: fn(&NodeKind) -> Option<f64>,
    set: fn(&mut NodeKind, f64),
}

const SETTINGS: [Setting; 5] = [
    Setting {
        number: Number {
            label: "Points",
            range: 3.0..=60.0,
            unit: "",
        },
        get: |kind| match kind {
            NodeKind::Polygon { points } | NodeKind::Star { points, .. } => {
                Some(f64::from(*points))
            }
            _ => None,
        },
        set: |kind, value| {
            if let NodeKind::Polygon { points } | NodeKind::Star { points, .. } = kind {
                *points = value.round() as u32;
            }
        },
    },
    Setting {
        number: percent("Ratio"),
        get: |kind| match kind {
            NodeKind::Star { inner_ratio, .. } => Some(inner_ratio * 100.0),
            _ => None,
        },
        set: |kind, value| {
            if let NodeKind::Star { inner_ratio, .. } = kind {
                *inner_ratio = value / 100.0;
            }
        },
    },
    Setting {
        number: degrees("Start"),
        get: |kind| match kind {
            NodeKind::Ellipse { start, .. } => Some(*start),
            _ => None,
        },
        set: |kind, value| {
            if let NodeKind::Ellipse { start, .. } = kind {
                *start = value;
            }
        },
    },
    Setting {
        number: degrees("Sweep"),
        get: |kind| match kind {
            NodeKind::Ellipse { sweep, .. } => Some(*sweep),
            _ => None,
        },
        set: |kind, value| {
            if let NodeKind::Ellipse { sweep, .. } = kind {
                *sweep = value;
            }
        },
    },
    Setting {
        number: percent("Hole"),
        get: |kind| match kind {
            NodeKind::Ellipse { inner_radius, .. } => Some(inner_radius * 100.0),
            _ => None,
        },
        set: |kind, value| {
            if let NodeKind::Ellipse { inner_radius, .. } = kind {
                *inner_radius = value / 100.0;
            }
        },
    },
];

/// Shows the settings that all of the layers have.
fn settings(ui: &mut Ui, theme: &Theme, layers: &Layers) -> Option<Edit> {
    let mut edit = None;
    for Setting { number, get, set } in &SETTINGS {
        if !layers.all(|node| get(&node.kind).is_some()) {
            continue;
        }
        let value = |node: &Node| get(&node.kind).unwrap_or_default();
        let new = number.show(ui, theme, layers, value, |node, value| {
            let mut kind = node.kind.clone();
            set(&mut kind, value);
            vec![Prop::Kind(kind)]
        });
        edit = edit.or(new);
    }
    edit
}
