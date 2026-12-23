//! What an export of the selected layers writes.

use std::sync::Arc;

use draftnook_doc::kurbo::Affine;
use draftnook_doc::{ExportFormat, ExportSetting, Node, NodeId, Prop};
use draftnook_editor::{Edit, Editor, Layers};
use draftnook_scene::Scene;
use draftnook_ui::{ButtonKind, FieldResult, Theme, button, checkbox, dropdown, pair, text_field};
use eframe::egui::{self, ColorImage, Id, RichText, TextureHandle, Ui};

use super::Number;
use super::paints::list;
use crate::exporter::{self, Content, File};

const PREVIEW_HEIGHT: f64 = 120.0;
const QUALITY: u8 = 90;

/// Also returns the files if the button was clicked.
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    editor: &Editor,
    layers: &Layers,
) -> (Option<Edit>, Option<Vec<File>>) {
    let shown = layers.common(|node| node.exports.clone());
    let mut files = exporter::files(editor.shown(), editor.selection());
    let preview = (!files.is_empty()).then(|| preview(ui, editor)).flatten();
    let mut numbers = None;
    let count = shown.as_ref().map_or(0, Vec::len);
    let result = list(
        ui,
        theme,
        "Export",
        shown.as_deref(),
        |_| {},
        |ui, setting, index| {
            numbers = numbers
                .take()
                .or(quality(ui, theme, layers, setting, index));
            let edit = setting_row(ui, theme, setting);
            if let (Some(preview), Some(file)) = (&preview, files.get(index)) {
                info(ui, theme, preview, file);
            }
            edit
        },
    );
    let new = ExportSetting::new(count as f64 + 1.0);
    let edit = result.map(|(change, done)| Edit {
        ops: layers.change(|node: &Node| {
            let old = shown.as_ref().map(|_| node.exports.clone());
            vec![Prop::Exports(change.clone().apply(old, new.clone()))]
        }),
        done,
    });
    let mut export = None;
    if !files.is_empty() {
        if let Some(preview) = preview {
            let height = PREVIEW_HEIGHT as f32;
            let image = egui::Image::from_texture(&preview.texture);
            ui.add(image.max_height(height).max_width(ui.available_width()));
        }
        let label = match files.len() {
            1 => "Export 1 file…".to_owned(),
            count => format!("Export {count} files…"),
        };
        if button(ui, theme, &label, ButtonKind::Secondary).clicked() {
            export = Some(std::mem::take(&mut files));
        }
    }
    (edit.or(numbers), export)
}

fn setting_row(ui: &mut Ui, theme: &Theme, old: &ExportSetting) -> Option<(ExportSetting, bool)> {
    let mut new = old.clone();
    let formats = [
        (ExportFormat::Png, "PNG"),
        (ExportFormat::Jpg { quality: QUALITY }, "JPG"),
        (ExportFormat::Svg { text: false }, "SVG"),
        (ExportFormat::Pdf, "PDF"),
    ];
    let mut format = Some(match old.format {
        ExportFormat::Jpg { .. } => ExportFormat::Jpg { quality: QUALITY },
        ExportFormat::Svg { .. } => ExportFormat::Svg { text: false },
        format => format,
    });
    pair(
        ui,
        |ui| {
            let mut scale = old.scale.to_string();
            if text_field(ui, theme, "Scale", &mut scale, None) == FieldResult::Committed {
                // What is no scale is forgotten, and the field shows the old one again.
                new.scale = scale.parse().unwrap_or(old.scale);
            }
        },
        |ui| {
            if dropdown(ui, theme, "Format", &mut format, &formats) {
                new.format = format.unwrap_or(old.format);
            }
        },
    );
    text_field(ui, theme, "Suffix", &mut new.suffix, None);
    if let ExportFormat::Svg { text } = &mut new.format {
        let mut keeps = Some(*text);
        if checkbox(ui, theme, "Editable text", &mut keeps) {
            *text = keeps.unwrap_or(*text);
        }
    }
    (new != *old).then_some((new, true))
}

fn quality(
    ui: &mut Ui,
    theme: &Theme,
    layers: &Layers,
    setting: &ExportSetting,
    index: usize,
) -> Option<Edit> {
    let ExportFormat::Jpg { .. } = setting.format else {
        return None;
    };
    let number = Number {
        label: "Quality",
        range: 1.0..=100.0,
        unit: "%",
    };
    let get = |node: &Node| match node.exports.get(index).map(|setting| setting.format) {
        Some(ExportFormat::Jpg { quality }) => quality.into(),
        _ => 0.0,
    };
    number.show(ui, theme, layers, get, |node, value| {
        let mut exports = node.exports.clone();
        if let Some(setting) = exports.get_mut(index) {
            let quality = value.round() as u8;
            setting.format = ExportFormat::Jpg { quality };
        }
        vec![Prop::Exports(exports)]
    })
}

/// The name of the file and its size, or why it will fail.
fn info(ui: &mut Ui, theme: &Theme, preview: &Preview, file: &File) {
    let Content::Layers(_, setting) = &file.content else {
        return;
    };
    let size = |factor: f64| match setting.format {
        // Has no pixels, so it also has no limit.
        ExportFormat::Svg { .. } | ExportFormat::Pdf => {
            let size = preview.layer.bounds().unwrap_or_default().size() * factor;
            Ok(format!("{} × {}", size.width.round(), size.height.round()))
        }
        _ => {
            let [width, height] = draftnook_export::pixels(&preview.layer, factor)?;
            Ok(format!("{width} × {height} pixels"))
        }
    };
    let size = draftnook_export::factor(&preview.layer, setting.scale).and_then(size);
    let (text, color) = match size {
        Ok(size) => (format!("{}\n{size}", file.name), theme.text_muted),
        Err(error) => (error.to_string(), theme.status_danger),
    };
    ui.label(RichText::new(text).color(color));
}

/// The first selected layer in small. Kept until something on the page changes.
#[derive(Clone)]
struct Preview {
    node: NodeId,
    /// Of the entire page. As long as this one is kept, no other scene can have its
    /// address.
    page: Arc<Scene>,
    layer: Arc<Scene>,
    texture: TextureHandle,
}

fn preview(ui: &Ui, editor: &Editor) -> Option<Preview> {
    let node = *editor.selection().first()?;
    let id = Id::unique("export preview");
    let known = ui.data(|data| data.get_temp::<Preview>(id));
    let is_same = |known: &Preview| known.node == node && Arc::ptr_eq(&known.page, editor.scene());
    if let Some(known) = known.filter(is_same) {
        return Some(known);
    }
    let layer = draftnook_scene::build_layers(editor.shown(), &[node], editor.fonts());
    let area = layer.bounds()?;
    let points = (PREVIEW_HEIGHT / area.height()).min(PREVIEW_HEIGHT * 2.0 / area.width());
    let scale = points * f64::from(ui.pixels_per_point());
    let size = (area.size() * scale).ceil();
    let (width, height) = (size.width.max(1.0) as u32, size.height.max(1.0) as u32);
    let view = Affine::scale(scale) * Affine::translate(-area.origin().to_vec2());
    let pixmap = draftnook_render::render(&layer, view, width, height)?;
    let image =
        ColorImage::from_rgba_premultiplied([width as usize, height as usize], pixmap.data());
    let preview = Preview {
        node,
        page: Arc::clone(editor.scene()),
        layer: Arc::new(layer),
        texture: ui.ctx().load_texture("export", image, Default::default()),
    };
    ui.data_mut(|data| data.insert_temp(id, preview.clone()));
    Some(preview)
}
