//! The list of effects. The first row is in front.

use std::cell::RefCell;
use std::mem::discriminant;

use draftnook_doc::{
    Blur, Color, Effect, EffectKind, FadeStop, Glass, MAX_LENGTH, MaskFade, Node, NodeKind, Noise,
    Progress, Prop, Shadow, StyleKind, Texture, kurbo::Vec2,
};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    AlphaStop, FadeAxis, FadePresetAction, FadePresetItem, FadeSelection, Theme, checkbox,
    dropdown, fade_button, fade_editor, pair,
};
use eframe::egui::{RichText, Ui, vec2};

use super::colors::color;
use super::list::{change_lists, list};
use super::paints::{Look, eye};
use super::{Number, degrees, percent, styles};
use crate::settings::FadePreset;

/// A custom mask fade preset change requested from the inspector popover.
pub enum FadePresetRequest {
    Save(FadePreset),
    Delete(usize),
}

/// Soft and close, like a card that lies on the page.
const NEW_SHADOW: Shadow = Shadow {
    offset: Vec2::new(0.0, 4.0),
    blur: 12.0,
    spread: 0.0,
    color: Color::hex(0).with_alpha(0.25),
};

const NEW_GLASS: Glass = Glass {
    blur: Blur::new(4.0),
    depth: 16.0,
    strength: 0.8,
    angle: -45.0,
};

const NEW_NOISE: Noise = Noise {
    size: 1.0,
    density: 0.3,
    color: Color::hex(0).with_alpha(0.25),
};

pub fn show(ui: &mut Ui, look: &mut Look, layers: &Layers) -> Option<Edit> {
    let kind = StyleKind::Effects;
    if styles::common(layers, kind).is_some() {
        return styles::styled_section(ui, look, layers, kind, "Effect");
    }
    let shown = layers.common(|node| node.effects.clone());
    let has_group = !layers.all(|node| node.kind != NodeKind::Group);
    let mut numbers = None;
    let look = RefCell::new(look);
    let mut chosen = None;
    let button = |ui: &mut Ui| {
        chosen = styles::open_button(ui, &mut look.borrow_mut(), layers, kind);
    };
    let theme = look.borrow().theme;
    let result = list(
        ui,
        theme,
        "Effect",
        shown.as_deref(),
        button,
        |ui, effect, index| {
            let edit = kind_and_color(ui, &mut look.borrow_mut(), effect, has_group);
            numbers = numbers
                .take()
                .or(settings(ui, theme, layers, effect.kind.clone(), index));
            edit
        },
    );
    let Some(result) = result else {
        return numbers.or(chosen);
    };
    let new = Effect::new(EffectKind::DropShadow(NEW_SHADOW));
    Some(change_lists(
        layers,
        result,
        |node| &node.effects,
        new,
        Prop::Effects,
    ))
}

/// What a new effect of each kind looks like.
fn kinds() -> [(EffectKind, &'static str); 8] {
    [
        (EffectKind::DropShadow(NEW_SHADOW), "Drop shadow"),
        (EffectKind::InnerShadow(NEW_SHADOW), "Inner shadow"),
        (EffectKind::LayerBlur(Blur::new(8.0)), "Layer blur"),
        (
            EffectKind::BackgroundBlur(Blur::new(24.0)),
            "Background blur",
        ),
        (EffectKind::Glass(NEW_GLASS), "Glass"),
        (EffectKind::Noise(NEW_NOISE), "Noise"),
        (
            EffectKind::Texture(Texture {
                size: 8.0,
                depth: 4.0,
            }),
            "Texture",
        ),
        (EffectKind::MaskFade(MaskFade::bottom_fade()), "Mask fade"),
    ]
}

/// Groups only offer what works without a shape.
fn kind_and_color(
    ui: &mut Ui,
    look: &mut Look,
    effect: &Effect,
    has_group: bool,
) -> Option<(Effect, bool)> {
    let theme = look.theme;
    let mut kind = effect.kind.clone();
    let visible = effect.visible;
    let width = ui.available_width() - height::CONTROL - space::XS;
    let all_kinds = kinds();
    let is_kind = |new: &EffectKind| discriminant(new) == discriminant(&kind);
    let options = all_kinds.iter().enumerate();
    let options = options.filter(|(_, (kind, _))| !has_group || !kind.needs_shape());
    let options: Vec<_> = options.map(|(index, (_, name))| (index, *name)).collect();
    let mut chosen = all_kinds.iter().position(|(kind, _)| is_kind(kind));
    let mut next_visible = visible;
    let result = ui.horizontal(|ui| {
        let changed = ui.allocate_ui(vec2(width, height::CONTROL), |ui| {
            dropdown(ui, theme, "Kind", &mut chosen, &options)
        });
        next_visible = eye(ui, theme, visible) != visible;
        if let Some((new, _)) = chosen.and_then(|index| all_kinds.get(index))
            && changed.inner
        {
            kind = changed_kind(kind.clone(), new.clone());
        }
        let new = Effect {
            kind: kind.clone(),
            visible: next_visible,
        };
        (new != *effect).then_some((new, true))
    });
    let visible = next_visible;
    let color = kind.color_mut().and_then(|value| {
        let (color, done) = ui.horizontal(|ui| color(ui, look, *value, width)).inner?;
        *value = color;
        Some(done)
    });
    let color = color.map(|done| {
        (
            Effect {
                kind: kind.clone(),
                visible,
            },
            done,
        )
    });
    let progress = kind.blur_mut().and_then(|blur| {
        let mut is_progressive = Some(blur.progress.is_some());
        let changed = checkbox(ui, theme, "Progressive", &mut is_progressive);
        blur.progress = is_progressive?.then_some(blur.progress.unwrap_or(Progress::DOWN));
        changed.then_some(true)
    });
    let progress = progress.map(|done| {
        (
            Effect {
                kind: kind.clone(),
                visible,
            },
            done,
        )
    });
    let fade = kind
        .mask_fade_mut()
        .and_then(|fade| mask_fade_row(ui, look, fade));
    let fade = fade.map(|done| (Effect { kind, visible }, done));
    result.inner.or(color).or(progress).or(fade)
}

fn mask_fade_row(ui: &mut Ui, look: &mut Look, fade: &mut MaskFade) -> Option<bool> {
    let theme = look.theme;
    let to_ui = |stops: &[FadeStop]| -> Vec<AlphaStop> {
        stops
            .iter()
            .map(|stop| AlphaStop::new(stop.offset as f32, stop.alpha as f32))
            .collect()
    };
    let to_doc = |stops: &[AlphaStop]| -> Vec<FadeStop> {
        stops
            .iter()
            .map(|stop| FadeStop::new(f64::from(stop.offset), f64::from(stop.alpha)))
            .collect()
    };
    let x_ui = to_ui(&fade.x);
    let y_ui = to_ui(&fade.y);
    let summary = match (!fade.x.is_empty(), !fade.y.is_empty()) {
        (true, true) => format!("X ({}) · Y ({})", fade.x.len(), fade.y.len()),
        (true, false) => format!("X ({})", fade.x.len()),
        (false, true) => format!("Y ({})", fade.y.len()),
        (false, false) => "None".to_owned(),
    };

    let preset_stops: Vec<(Vec<AlphaStop>, Vec<AlphaStop>)> = look
        .fade_presets
        .iter()
        .map(|preset| (to_ui(&preset.fade.x), to_ui(&preset.fade.y)))
        .collect();
    let preset_items: Vec<FadePresetItem<'_>> = look
        .fade_presets
        .iter()
        .zip(&preset_stops)
        .map(|(preset, (px, py))| FadePresetItem {
            name: &preset.name,
            x: px,
            y: py,
        })
        .collect();

    let mut preset_request = None;
    let changed = ui
        .horizontal(|ui| {
            let edited = fade_button(ui, theme, "Mask fade", &x_ui, &y_ui, |ui, button_id| {
                let sel_id = button_id.with("fade_selection");
                let mirror_id = button_id.with("fade_mirror");
                let mut selection: FadeSelection = ui.data(|data| {
                    data.get_temp(sel_id).unwrap_or(FadeSelection {
                        axis: if !x_ui.is_empty() {
                            FadeAxis::X
                        } else {
                            FadeAxis::Y
                        },
                        stop: 0,
                    })
                });
                let mut mirror: bool = ui.data(|data| data.get_temp(mirror_id)).unwrap_or(true);
                let mut next_x = x_ui.clone();
                let mut next_y = y_ui.clone();
                let edit = fade_editor(
                    ui,
                    theme,
                    &mut next_x,
                    &mut next_y,
                    &mut selection,
                    &mut mirror,
                    &preset_items,
                );
                ui.data_mut(|data| {
                    data.insert_temp(sel_id, selection);
                    data.insert_temp(mirror_id, mirror);
                });
                if let Some(action) = edit.preset {
                    preset_request = Some(match action {
                        FadePresetAction::Save { name } => FadePresetRequest::Save(FadePreset {
                            name,
                            fade: MaskFade {
                                x: to_doc(&next_x),
                                y: to_doc(&next_y),
                            },
                        }),
                        FadePresetAction::Delete(index) => FadePresetRequest::Delete(index),
                    });
                }
                edit.changed.inspect(|_| {
                    fade.x = to_doc(&next_x);
                    fade.y = to_doc(&next_y);
                })
            });
            ui.label(RichText::new(summary).color(theme.text_muted));
            edited
        })
        .inner;

    if preset_request.is_some() {
        look.fade_preset = preset_request;
    }
    changed
}

/// Keeps what both kinds have.
fn changed_kind(mut old: EffectKind, mut new: EffectKind) -> EffectKind {
    if let (Some(old), Some(new)) = (old.shadow_mut(), new.shadow_mut()) {
        *new = *old;
    }
    if let (Some(old), Some(new)) = (old.blur_mut(), new.blur_mut()) {
        *new = *old;
    }
    new
}

/// A number of an effect. Kinds that do not have it return `None`.
struct Setting {
    /// How much of the shown number is 1 in the file.
    scale: f64,
    number: Number<'static>,
    part: fn(&mut EffectKind) -> Option<&mut f64>,
}

const fn length(
    label: &'static str,
    min: f64,
    part: fn(&mut EffectKind) -> Option<&mut f64>,
) -> Setting {
    let number = Number::new(label, min..=MAX_LENGTH, "");
    Setting {
        scale: 1.0,
        number,
        part,
    }
}

const SETTINGS: [Setting; 12] = [
    length("X", -MAX_LENGTH, |kind| {
        Some(&mut kind.shadow_mut()?.offset.x)
    }),
    length("Y", -MAX_LENGTH, |kind| {
        Some(&mut kind.shadow_mut()?.offset.y)
    }),
    length("Blur", 0.0, |kind| Some(&mut kind.shadow_mut()?.blur)),
    length("Spread", -MAX_LENGTH, |kind| {
        Some(&mut kind.shadow_mut()?.spread)
    }),
    length("Blur", 0.0, |kind| Some(&mut kind.blur_mut()?.blur)),
    length("Depth", 0.0, |kind| Some(&mut kind.glass_mut()?.depth)),
    Setting {
        scale: 100.0,
        number: percent("Bend"),
        part: |kind| Some(&mut kind.glass_mut()?.strength),
    },
    Setting {
        scale: 1.0,
        number: degrees("Light"),
        part: |kind| Some(&mut kind.glass_mut()?.angle),
    },
    length("Size", 0.1, |kind| Some(&mut kind.noise_mut()?.size)),
    Setting {
        scale: 100.0,
        number: percent("Density"),
        part: |kind| Some(&mut kind.noise_mut()?.density),
    },
    length("Size", 0.1, |kind| Some(&mut kind.texture_mut()?.size)),
    length("Depth", 0.0, |kind| Some(&mut kind.texture_mut()?.depth)),
];

/// The settings that this kind has, two in a row.
fn settings(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    mut kind: EffectKind,
    index: usize,
) -> Option<Edit> {
    let field = |ui: &mut Ui, setting: &Setting| {
        let Setting {
            scale,
            number,
            part,
        } = setting;
        let get = |node: &Node| {
            let mut kind = node.effects.get(index).map(|effect| effect.kind.clone());
            kind.as_mut()
                .and_then(part)
                .map_or(0.0, |part| *part * scale)
        };
        number.show(ui, theme, layers, get, |node, value| {
            let mut effects = node.effects.clone();
            let kind = effects.get_mut(index).map(|effect| &mut effect.kind);
            if let Some(part) = kind.and_then(part) {
                *part = value / scale;
            }
            vec![Prop::Effects(effects)]
        })
    };
    let settings = SETTINGS.iter();
    let settings = settings.filter(|setting| (setting.part)(&mut kind).is_some());
    let mut edit = None;
    for row in settings.collect::<Vec<_>>().chunks(2) {
        let (left, right) = pair(
            ui,
            |ui| field(ui, row[0]),
            |ui| row.get(1).and_then(|setting| field(ui, setting)),
        );
        edit = edit.or(left).or(right);
    }
    edit
}
