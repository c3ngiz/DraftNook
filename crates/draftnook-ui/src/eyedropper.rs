//! Connects the buttons for colors with whoever can read a color from the screen.
//!
//! This crate knows nothing about the canvas. It only notes which button wants a color,
//! and hands over the answer. egui keeps the note between two frames.

use egui::{Context, Id};

use crate::color::Rgba;

#[derive(Debug, Clone, Copy)]
enum State {
    /// Waiting for a color. `None` means that the first button shown may take it.
    Picking(Option<Id>),
    Picked {
        target: Option<Id>,
        color: Rgba,
        pass: u64,
    },
}

fn id() -> Id {
    Id::unique("eyedropper")
}

/// Starts picking for the first color on the screen, in the order of the panel.
pub fn start(ctx: &Context) {
    start_for(ctx, None);
}

pub(crate) fn start_for(ctx: &Context, target: Option<Id>) {
    ctx.data_mut(|data| data.insert_temp(id(), State::Picking(target)));
}

pub fn is_picking(ctx: &Context) -> bool {
    let state = ctx.data(|data| data.get_temp(id()));
    matches!(state, Some(State::Picking(_)))
}

/// `None` gives up without a color.
pub fn finish(ctx: &Context, color: Option<Rgba>) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| {
        let state = data.get_temp(id());
        data.remove::<State>(id());
        if let (Some(State::Picking(target)), Some(color)) = (state, color) {
            let picked = State::Picked {
                target,
                color,
                pass,
            };
            data.insert_temp(id(), picked);
        }
    });
    ctx.request_repaint();
}

/// The color that was picked for this button, once.
pub(crate) fn take(ctx: &Context, button: Id) -> Option<Rgba> {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| {
        let Some(State::Picked {
            target,
            color,
            pass,
        }) = data.get_temp(id())
        else {
            return None;
        };
        if target.is_some_and(|target| target != button) {
            return None;
        }
        data.remove::<State>(id());
        // If the button is gone, a later one must not receive an old color.
        (now <= pass + 2).then_some(color)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = [1.0, 0.0, 0.0, 1.0];

    #[test]
    fn only_the_right_button_gets_the_color_and_only_once() {
        let ctx = Context::default();
        let [first, second] = ["first", "second"].map(Id::unique);
        start_for(&ctx, Some(second));
        assert!(is_picking(&ctx));
        finish(&ctx, Some(RED));
        assert!(!is_picking(&ctx));
        assert_eq!(take(&ctx, first), None);
        assert_eq!(take(&ctx, second), Some(RED));
        assert_eq!(take(&ctx, second), None);

        start(&ctx);
        finish(&ctx, Some(RED));
        assert_eq!(take(&ctx, first), Some(RED));
        start(&ctx);
        finish(&ctx, None);
        assert_eq!(take(&ctx, first), None);
    }
}
