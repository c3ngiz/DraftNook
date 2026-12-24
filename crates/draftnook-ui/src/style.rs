//! Copies our tokens into egui's own style, for everything we do not draw ourselves.

use egui::style::WidgetVisuals;
use egui::{Color32, CornerRadius, FontId, Stroke, TextStyle, Vec2};

use crate::fonts;
use crate::tokens::{Theme, height, radius, space};

/// Makes egui use our fonts, colors and sizes. Call it once when the app starts.
/// `inter` is the font file, which text layers use as well.
pub fn apply(ctx: &egui::Context, theme: &Theme, inter: &'static [u8]) {
    ctx.set_fonts(fonts::definitions(inter));
    apply_theme(ctx, theme);
}

/// Changes to another theme. Loading the fonts again would take too long.
pub fn apply_theme(ctx: &egui::Context, theme: &Theme) {
    // Without this, egui follows the light or dark setting of Windows.
    ctx.set_theme(egui::Theme::from_dark_mode(theme.is_dark));
    ctx.global_style_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, fonts::regular(fonts::size::LABEL)),
            (TextStyle::Body, fonts::regular(fonts::size::BODY)),
            (TextStyle::Button, fonts::regular(fonts::size::BODY)),
            (
                TextStyle::Heading,
                fonts::semibold(fonts::size::DIALOG_TITLE),
            ),
            (TextStyle::Monospace, FontId::monospace(fonts::size::BODY)),
        ]
        .into();

        style.spacing.item_spacing = Vec2::splat(space::S);
        style.spacing.interact_size = Vec2::splat(height::CONTROL);
        style.interaction.selectable_labels = false;

        let visuals = &mut style.visuals;
        visuals.panel_fill = theme.surface_panel;
        visuals.window_fill = theme.surface_panel;
        visuals.window_stroke = Stroke::new(1.0, theme.border_subtle);
        visuals.window_corner_radius = CornerRadius::same(radius::MENU);
        visuals.menu_corner_radius = CornerRadius::same(radius::MENU);
        visuals.window_shadow = theme.shadow();
        visuals.popup_shadow = theme.shadow();
        visuals.extreme_bg_color = theme.surface_field;
        visuals.weak_text_color = Some(theme.text_muted);
        visuals.error_fg_color = theme.status_danger;
        visuals.selection.bg_fill = theme.accent.gamma_multiply(0.35);
        // egui draws selected text in this color.
        visuals.selection.stroke = Stroke::new(1.0, theme.text_primary);
        visuals.text_cursor.stroke = Stroke::new(1.5, theme.accent_line);

        let widgets = &mut visuals.widgets;
        widgets.noninteractive =
            widget(theme.surface_panel, theme.border_subtle, theme.text_primary);
        widgets.inactive = widget(theme.surface_field, Color32::TRANSPARENT, theme.text_muted);
        widgets.hovered = widget(theme.surface_field, theme.border_strong, theme.text_primary);
        widgets.active = widget(theme.border_subtle, theme.border_strong, theme.text_primary);
        widgets.open = widgets.active;
    });
}

fn widget(fill: Color32, outline: Color32, text: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, outline),
        corner_radius: CornerRadius::same(radius::CONTROL),
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    }
}
