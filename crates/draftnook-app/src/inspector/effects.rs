//! The list of effects. The first row is in front.

use draftnook_doc::{
    Color, Effect, EffectKind, MAX_LENGTH, Node, NodeKind, Prop, Shadow, kurbo::Vec2,
};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Theme, dropdown, pair};
use eframe::egui::{Ui, vec2};

use super::Number;
use super::paints::{Look, color, eye, list, rgba, to_color};

/// Soft and close, like a card that lies on the page.
const NEW_SHADOW: Shadow = Shadow {
    offset: Vec2::new(0.0, 4.0),
    blur: 12.0,
    spread: 0.0,
    color: Color::hex(0).with_alpha(0.25),
};

pub fn show(ui: &mut Ui, look: &Look, layers: &Layers) -> Option<Edit> {
    let shown = layers.common(|node| node.effects.clone());
    let has_group = !layers.all(|node| node.kind != NodeKind::Group);
    let mut numbers = None;
    let result = list(
        ui,
        look.theme,
        "Effect",
        shown.as_deref(),
        |ui, effect, index| {
            let edit = kind_and_color(ui, look, effect, has_group);
            numbers = numbers
                .take()
                .or(shadow_numbers(ui, look.theme, layers, index));
            edit
        },
    );
    let Some((change, done)) = result else {
        return numbers;
    };
    let new = Effect::new(EffectKind::DropShadow(NEW_SHADOW));
    let ops = layers.change(|node| {
        let old = shown.as_ref().map(|_| node.effects.clone());
        vec![Prop::Effects(change.clone().apply(old, new))]
    });
    Some(Edit { ops, done })
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    DropShadow,
    InnerShadow,
}

/// Groups have no shape that an inner shadow could lie in.
fn kind_and_color(
    ui: &mut Ui,
    look: &Look,
    effect: &Effect,
    has_group: bool,
) -> Option<(Effect, bool)> {
    let theme = look.theme;
    let Effect { mut kind, visible } = *effect;
    let mut shadow = *kind.shadow_mut();
    let width = ui.available_width() - height::CONTROL - space::XS;
    let result = ui.horizontal(|ui| {
        let options = [
            (Kind::DropShadow, "Drop shadow"),
            (Kind::InnerShadow, "Inner shadow"),
        ];
        let options = if has_group { &options[..1] } else { &options };
        let mut chosen = Some(match kind {
            EffectKind::DropShadow(_) => Kind::DropShadow,
            EffectKind::InnerShadow(_) => Kind::InnerShadow,
        });
        let changed = ui.allocate_ui(vec2(width, height::CONTROL), |ui| {
            dropdown(ui, theme, "Kind", &mut chosen, options)
        });
        let visible = eye(ui, theme, visible) != visible;
        if let Some(chosen) = chosen.filter(|_| changed.inner) {
            kind = match chosen {
                Kind::DropShadow => EffectKind::DropShadow(shadow),
                Kind::InnerShadow => EffectKind::InnerShadow(shadow),
            };
        }
        let new = Effect { kind, visible };
        (new != *effect).then_some((new, true))
    });
    let edit = ui.horizontal(|ui| color(ui, theme, rgba(shadow.color), width, look.colors));
    let color = edit.inner.map(|edit| {
        shadow.color = to_color(edit.color);
        *kind.shadow_mut() = shadow;
        (Effect { kind, visible }, edit.done)
    });
    result.inner.or(color)
}

fn shadow_numbers(ui: &mut Ui, theme: &Theme, layers: &Layers, index: usize) -> Option<Edit> {
    let field = |ui: &mut Ui, label, min: f64, part: fn(&mut Shadow) -> &mut f64| {
        let number = Number {
            label,
            range: min..=MAX_LENGTH,
            unit: "",
        };
        let get = |node: &Node| {
            node.effects.get(index).map_or(0.0, |effect| {
                let mut kind = effect.kind;
                *part(kind.shadow_mut())
            })
        };
        number.show(ui, theme, layers, get, |node, value| {
            let mut effects = node.effects.clone();
            if let Some(effect) = effects.get_mut(index) {
                *part(effect.kind.shadow_mut()) = value;
            }
            vec![Prop::Effects(effects)]
        })
    };
    let (x, y) = pair(
        ui,
        |ui| field(ui, "X", -MAX_LENGTH, |shadow| &mut shadow.offset.x),
        |ui| field(ui, "Y", -MAX_LENGTH, |shadow| &mut shadow.offset.y),
    );
    let (blur, spread) = pair(
        ui,
        |ui| field(ui, "Blur", 0.0, |shadow| &mut shadow.blur),
        |ui| field(ui, "Spread", -MAX_LENGTH, |shadow| &mut shadow.spread),
    );
    x.or(y).or(blur).or(spread)
}
