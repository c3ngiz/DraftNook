use std::ops::RangeInclusive;

use draftnook_doc::{BindTarget, StyleKind};
use draftnook_editor::{Edit, Editor, Tool};
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, button, number_field, section};
use eframe::egui::{RichText, Ui};

const PERCENT: RangeInclusive<f64> = 1.0..=10_000.0;

/// Only while the scale tool is chosen.
pub fn show(ui: &mut Ui, theme: &Theme, editor: &Editor) -> Option<Edit> {
    if editor.tool != Tool::Scale {
        return None;
    }
    let (_, edit) = section(ui, theme, "Scale", None, |ui| {
        let mut edit = None;
        // Always 100, because it counts from the size that the layers have now.
        if let Some(number) = number_field(ui, theme, "Factor", Some(100.0), "%") {
            let factor = number.change.apply(100.0, &PERCENT) / 100.0;
            edit = Some((factor, number.done));
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            for factor in [0.5, 0.75, 1.5, 2.0] {
                let name = format!("{factor}x");
                if button(ui, theme, &name, ButtonKind::Secondary).clicked() {
                    edit = Some((factor, true));
                }
            }
        });
        let unscaled = unscaled(editor);
        if !unscaled.is_empty() {
            let text = format!("Keeps its size: {}", unscaled.join(", "));
            ui.label(RichText::new(text).color(theme.text_muted));
        }
        let (factor, done) = edit?;
        let ops = match factor == 1.0 {
            true => vec![],
            false => editor.scale(factor),
        };
        Some(Edit { ops, done })
    });
    edit
}

fn unscaled(editor: &Editor) -> Vec<&'static str> {
    let (unscaled, has_instances) = editor.unscaled();
    let targets = unscaled.targets.iter().map(|target| match target {
        BindTarget::Width => "width",
        BindTarget::Height => "height",
        BindTarget::Gap => "gap",
        BindTarget::StrokeWidth => "stroke width",
        BindTarget::FontSize => "font size",
        target if BindTarget::PADDING.contains(target) => "padding",
        // The others have no length.
        _ => "radius",
    });
    let styles = unscaled.styles.iter().map(|style| match style {
        StyleKind::Fills => "color style",
        StyleKind::Text => "text style",
        StyleKind::Effects => "effect style",
        StyleKind::Guides => "guide style",
    });
    let instances = has_instances.then_some("content of instances");
    let mut names: Vec<_> = targets.chain(styles).chain(instances).collect();
    names.dedup();
    names
}
