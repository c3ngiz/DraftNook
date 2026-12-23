//! The list of effects. The first row is in front.

use draftnook_doc::{Color, Effect, EffectKind, MAX_LENGTH, Node, Prop, Shadow, kurbo::Vec2};
use draftnook_editor::{Edit, Layers};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{Theme, pair};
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
    let mut numbers = None;
    let result = list(
        ui,
        look.theme,
        "Effect",
        shown.as_deref(),
        |ui, effect, index| {
            let edit = first_line(ui, look, effect);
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

fn first_line(ui: &mut Ui, look: &Look, effect: &Effect) -> Option<(Effect, bool)> {
    let EffectKind::DropShadow(shadow) = effect.kind;
    ui.horizontal(|ui| {
        let width = ui.available_width() - height::CONTROL - space::XS;
        let edit = ui.allocate_ui(vec2(width, height::CONTROL), |ui| {
            color(ui, look.theme, rgba(shadow.color), width, look.colors)
        });
        if eye(ui, look.theme, effect.visible) {
            let visible = !effect.visible;
            return Some((Effect { visible, ..*effect }, true));
        }
        let edit = edit.inner?;
        let color = to_color(edit.color);
        let kind = EffectKind::DropShadow(Shadow { color, ..shadow });
        Some((Effect { kind, ..*effect }, edit.done))
    })
    .inner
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
                let EffectKind::DropShadow(mut shadow) = effect.kind;
                *part(&mut shadow)
            })
        };
        number.show(ui, theme, layers, get, |node, value| {
            let mut effects = node.effects.clone();
            if let Some(effect) = effects.get_mut(index) {
                let EffectKind::DropShadow(shadow) = &mut effect.kind;
                *part(shadow) = value;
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
