//! About DraftNook dialog: shows the running version, creator, license and repository.

use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{ButtonKind, Icon, Theme, button, dialog_sized, drop_shadow, fonts, top_sheen};
use eframe::egui::{
    Align, Align2, Context, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2,
};

const ABOUT_WIDTH: f32 = 420.0;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CREATOR: &str = "c3ngiz & contributors";
const REPOSITORY_LABEL: &str = "github.com/c3ngiz/DraftNook";
const REPOSITORY_URL: &str = "https://github.com/c3ngiz/DraftNook";

/// Shows the About modal. Returns `true` when closed.
pub fn show(ctx: &Context, theme: &Theme) -> bool {
    let choices = [((), "Close", ButtonKind::Primary)];
    dialog_sized(
        ctx,
        theme,
        ABOUT_WIDTH,
        "About DraftNook",
        "Local, open-source interface design tool written in Rust.",
        &choices,
        |ui| {
            header(ui, theme);
            ui.add_space(space::M);
            details(ui, theme);
            ui.add_space(space::L);
        },
    )
    .is_some()
}

fn header(ui: &mut Ui, theme: &Theme) {
    ui.horizontal(|ui| {
        let (badge, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        drop_shadow(
            ui,
            badge,
            radius::CARD,
            2,
            10,
            theme.accent.gamma_multiply(0.30),
        );
        ui.painter()
            .rect_filled(badge, radius::CARD, theme.accent);
        top_sheen(ui, badge, radius::CARD, 0.35);
        ui.painter().text(
            badge.center(),
            Align2::CENTER_CENTER,
            char::from(Icon::Frame),
            fonts::icon_font(22.0),
            theme.text_on_accent,
        );
        ui.add_space(space::S);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("DraftNook")
                        .font(fonts::semibold(fonts::size::DIALOG_TITLE))
                        .color(theme.text_primary),
                );
                ui.add_space(space::XS);
                version_pill(ui, theme);
            });
            ui.label(
                RichText::new(format!("Created by {CREATOR}"))
                    .font(fonts::regular(fonts::size::BODY))
                    .color(theme.text_muted),
            );
        });
    });
}

fn version_pill(ui: &mut Ui, theme: &Theme) {
    Frame::new()
        .fill(theme.surface_field)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .corner_radius(radius::SMALL)
        .inner_margin(Margin::symmetric(space::S as i8, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("v{VERSION}"))
                    .font(fonts::medium(fonts::size::LABEL))
                    .color(theme.accent_line),
            );
        });
}

fn details(ui: &mut Ui, theme: &Theme) {
    Frame::new()
        .fill(theme.surface_app)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .corner_radius(radius::CONTROL)
        .inner_margin(Margin::same(space::M as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space::S;
            info_row(ui, theme, "Version", &format!("v{VERSION}"));
            info_row(ui, theme, "Creator", CREATOR);
            info_row(ui, theme, "License", "MIT / Apache-2.0");
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Source")
                        .font(fonts::medium(fonts::size::BODY))
                        .color(theme.text_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, theme, "Open GitHub", ButtonKind::Secondary).clicked() {
                        let _ = webbrowser::open(REPOSITORY_URL);
                    }
                    ui.add_space(space::S);
                    ui.label(
                        RichText::new(REPOSITORY_LABEL)
                            .font(fonts::regular(fonts::size::LABEL))
                            .color(theme.text_muted),
                    );
                });
            });
        });
}

fn info_row(ui: &mut Ui, theme: &Theme, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(fonts::medium(fonts::size::BODY))
                .color(theme.text_muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(fonts::medium(fonts::size::BODY))
                    .color(theme.text_primary),
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_ui::tokens::DARK;
    use eframe::egui::{Event, Key, Modifiers, Pos2, RawInput, Rect};

    #[test]
    fn closes_on_escape() {
        let ctx = Context::default();
        draftnook_ui::apply(&ctx, &DARK, draftnook_text::INTER);
        let run = |events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 600.0))),
                events,
                ..RawInput::default()
            };
            let mut closed = false;
            let output = ctx.run_ui(input, |ui| {
                closed = show(ui.ctx(), &DARK);
            });
            output.drop_without_applying_deltas();
            closed
        };
        assert!(!run(vec![]));
        assert!(run(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]));
    }
}
