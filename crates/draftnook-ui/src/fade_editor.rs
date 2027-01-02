//! Edge presets and precise opacity stops for a two-axis layer mask.

use egui::epaint::Mesh;
use egui::{
    Align2, Color32, Id, Key, Modifiers, Popup, PopupCloseBehavior, Rect, RectAlign, Role, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, lerp, pos2, vec2,
};

use crate::color_picker::{arrow_keys, checkerboard, quad};
use crate::fonts::{self, Icon};
use crate::tokens::{Theme, height, radius, space};
use crate::{
    ButtonKind, FieldResult, button, checkbox, icon_button, number_field, paint, pair,
    segmented_control, text_field,
};

mod simple;
pub use simple::fade_summary;

const HANDLE_MAIN: f32 = 10.0;
const HANDLE_CROSS: f32 = 24.0;

/// A single stop along the X or Y axis of a mask fade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlphaStop {
    /// Position along the axis, from 0 (left/top) to 1 (right/bottom).
    pub offset: f32,
    /// Opacity kept at this stop, from 0 (transparent) to 1 (opaque).
    pub alpha: f32,
}

impl AlphaStop {
    pub const fn new(offset: f32, alpha: f32) -> Self {
        Self { offset, alpha }
    }
}

/// Which axis of the dual-axis mask fade is currently selected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FadeAxis {
    #[default]
    X,
    Y,
}

/// Active stop selection inside [`fade_editor`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FadeSelection {
    pub axis: FadeAxis,
    pub stop: usize,
}

/// One user-saved preset displayed in the fade editor.
#[derive(Debug, Clone, Copy)]
pub struct FadePresetItem<'a> {
    pub name: &'a str,
    pub x: &'a [AlphaStop],
    pub y: &'a [AlphaStop],
}

/// Request from the custom preset controls in [`fade_editor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FadePresetAction {
    Save { name: String },
    Delete(usize),
}

/// Outcome of one frame of [`fade_editor`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FadeEdit {
    /// `Some(false)` while dragging a stop or scrubbing a field; `Some(true)` on commit.
    pub changed: Option<bool>,
    /// User saved or deleted a custom preset.
    pub preset: Option<FadePresetAction>,
}

impl FadeEdit {
    fn merge_change(&mut self, next: Option<bool>) {
        if let Some(done) = next {
            self.changed = Some(self.changed.unwrap_or(false) || done);
        }
    }
}

/// A compact 2D mask-fade swatch button that opens `content` in a popover matching `paint_button`.
pub fn fade_button<R>(
    ui: &mut Ui,
    theme: &Theme,
    name: &str,
    x: &[AlphaStop],
    y: &[AlphaStop],
    content: impl FnOnce(&mut Ui, Id) -> Option<R>,
) -> Option<R> {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(height::CONTROL), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    paint::control(ui, theme, &response, theme.surface_field);
    fade_swatch(ui, theme, rect.shrink(space::XS), x, y);

    let size = panel_size(ui);
    let screen = ui.ctx().content_rect().shrink(6.);
    let outer = size + Vec2::splat(14.);
    let origin = (rect.left_top() - vec2(space::L + outer.x, 0.))
        .min(screen.max - outer)
        .max(screen.min);
    let popup = Popup::menu(&response)
        .at_position(origin)
        .align(RectAlign::RIGHT_START)
        .align_alternatives(&[])
        .width(size.x)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(0.);
    popup
        .show(|ui| {
            if response.clicked() {
                let id = ui.make_persistent_id("fade_page");
                ui.data_mut(|d| {
                    d.insert_temp(id, Page::Simple);
                    d.remove_temp::<String>(id.with("draft"));
                });
            }
            content(ui, response.id)
        })
        .and_then(|s| s.inner)
}

/// Paints a 2D live alpha-mask preview (`alpha_x(u) * alpha_y(v)`) over a checkerboard.
pub fn fade_swatch(ui: &Ui, theme: &Theme, rect: Rect, x: &[AlphaStop], y: &[AlphaStop]) {
    checkerboard(ui, rect);
    paint_2d_mask(ui, theme, rect, x, y);
    let outline = Stroke::new(1.0, theme.border_strong);
    ui.painter()
        .rect_stroke(rect, 0.0, outline, StrokeKind::Inside);
}

/// A single, fixed-size editor. Navigation is local to this instance, never the document.
#[derive(Default)]
pub struct FadeOptions<'a> {
    pub presets: &'a [FadePresetItem<'a>],
    pub preview: Option<&'a egui::TextureHandle>,
    pub popup: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Simple,
    Advanced,
    Saved,
}

fn panel_size(ui: &Ui) -> Vec2 {
    let available = ui.ctx().content_rect().size() - Vec2::splat(28.);
    available.min(vec2(306., 506.)).max(vec2(160., 110.))
}

pub fn fade_editor(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
    mirror: &mut bool,
    options: FadeOptions<'_>,
) -> FadeEdit {
    let size = panel_size(ui);
    ui.set_width(size.x);
    ui.set_height(size.y);
    ui.spacing_mut().item_spacing = Vec2::splat(space::S);
    let id = ui.make_persistent_id("fade_page");
    let mut page = ui.data(|d| d.get_temp::<Page>(id)).unwrap_or_default();
    let mut edit = FadeEdit::default();
    ui.horizontal(|ui| {
        if page != Page::Simple
            && small_icon_chip(ui, theme, Icon::ChevronLeft, "Back to fade edges").clicked()
        {
            page = Page::Simple;
        }
        let title = match page {
            Page::Simple => "Mask fade",
            Page::Advanced => "Advanced",
            Page::Saved => "Saved presets",
        };
        ui.label(egui::RichText::new(title).font(fonts::medium(fonts::size::BODY)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if options.popup && small_icon_chip(ui, theme, Icon::X, "Close mask fade").clicked() {
                ui.close();
            }
            if small_chip(ui, theme, "Reset")
                .on_hover_text("Restore the default bottom fade")
                .clicked()
            {
                simple::Edge::Bottom.apply(60., x, y, selection);
                edit.changed = Some(true);
            }
        });
    });
    let view = page;
    let height = ui.available_height();
    egui::ScrollArea::vertical()
        .id_salt(("fade_body", view))
        .max_height(height)
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = space::S;
            let (preview, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
            preview_image(ui, theme, preview, x, y, options.preview);
            let hidden =
                |stops: &[AlphaStop]| !stops.is_empty() && stops.iter().all(|s| s.alpha == 0.);
            if hidden(x) || hidden(y) {
                let banner = Rect::from_center_size(preview.center(), vec2(168., 26.));
                ui.painter()
                    .rect_filled(banner, radius::CONTROL, theme.surface_panel);
                ui.painter().text(
                    banner.center(),
                    Align2::CENTER_CENTER,
                    "Layer fully transparent",
                    fonts::medium(fonts::size::LABEL),
                    theme.status_danger,
                );
            }
            match view {
                Page::Simple => edit.merge_change(simple::controls(ui, theme, x, y, selection)),
                Page::Advanced => edit.merge_change(advanced(ui, theme, x, y, selection, mirror)),
                Page::Saved => {
                    if options.presets.is_empty() {
                        ui.weak("Save a fade to reuse it here.");
                    }
                    for (index, preset) in options.presets.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (sample, _) =
                                ui.allocate_exact_size(vec2(42., 26.), Sense::hover());
                            fade_swatch(ui, theme, sample, preset.x, preset.y);
                            let label = egui::Label::new(preset.name)
                                .truncate()
                                .sense(Sense::click());
                            let width = (ui.available_width() - 36.).max(40.);
                            if ui
                                .add_sized(vec2(width, 26.), label)
                                .on_hover_text(preset.name)
                                .clicked()
                            {
                                *x = preset.x.to_vec();
                                *y = preset.y.to_vec();
                                *selection = FadeSelection {
                                    axis: if x.is_empty() {
                                        FadeAxis::Y
                                    } else {
                                        FadeAxis::X
                                    },
                                    stop: 0,
                                };
                                edit.changed = Some(true);
                                page = Page::Simple;
                            }
                            if small_icon_chip(ui, theme, Icon::X, "Delete preset").clicked() {
                                edit.preset = Some(FadePresetAction::Delete(index));
                            }
                        });
                    }
                    return;
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if view == Page::Simple
                    && button(ui, theme, "Saved presets", ButtonKind::Secondary).clicked()
                {
                    page = Page::Saved;
                }
                if view == Page::Advanced && small_chip(ui, theme, "Clear axis").clicked() {
                    let stops = axis_stops(x, y, selection.axis);
                    if !stops.is_empty() {
                        stops.clear();
                        selection.stop = 0;
                        edit.changed = Some(true);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_chip(ui, theme, "Save preset").clicked() {
                        ui.data_mut(|d| d.insert_temp(id.with("draft"), String::new()));
                    }
                });
            });
            save_preset(ui, theme, id, &mut edit);
            if view == Page::Simple
                && button(ui, theme, "Advanced…", ButtonKind::Secondary).clicked()
            {
                page = Page::Advanced;
            }
        });
    if page != view || edit.changed == Some(true) {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| data.insert_temp(id, page));
    edit
}

fn save_preset(ui: &mut Ui, theme: &Theme, id: Id, edit: &mut FadeEdit) {
    let name_id = id.with("draft");
    if let Some(mut draft) = ui.data(|d| d.get_temp::<String>(name_id)) {
        let mut commit = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            let field_w = (ui.available_width() - 96.0).max(80.0);
            ui.allocate_ui_with_layout(
                vec2(field_w, height::CONTROL),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| match text_field(ui, theme, "Preset name", &mut draft, None) {
                    FieldResult::Committed => commit = true,
                    FieldResult::Cancelled => cancel = true,
                    FieldResult::Unchanged => {}
                },
            );
            if button(ui, theme, "Save", ButtonKind::Primary).clicked() {
                commit = true;
            }
            if icon_button(ui, theme, Icon::X, "Cancel", None, false).clicked() {
                cancel = true;
            }
        });

        let trimmed = draft.trim().to_owned();
        if commit && !trimmed.is_empty() {
            edit.preset = Some(FadePresetAction::Save { name: trimmed });
            ui.data_mut(|data| {
                data.remove_temp::<String>(name_id);
            });
        } else if cancel {
            ui.data_mut(|data| {
                data.remove_temp::<String>(name_id);
            });
        } else {
            ui.data_mut(|data| data.insert_temp(name_id, draft));
        }
    }
}

fn field_percent(
    ui: &Ui,
    name: &str,
    edit: crate::NumberEdit,
    value: f32,
    min: f32,
    max: f32,
) -> f32 {
    // Label drags report distance from the start, not the preceding frame.
    let id = ui.make_persistent_id(("fade_field", name));
    let start = ui.data_mut(|d| {
        if edit.done {
            d.remove_temp::<f32>(id).unwrap_or(value)
        } else {
            *d.get_temp_mut_or_insert_with(id, || value)
        }
    });
    edit.change
        .apply(start.into(), &(f64::from(min)..=f64::from(max))) as f32
}

fn advanced(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
    mirror: &mut bool,
) -> Option<bool> {
    let mut current = Some(selection.axis);
    if segmented_control(
        ui,
        theme,
        &mut current,
        &[(FadeAxis::X, "Horizontal"), (FadeAxis::Y, "Vertical")],
    ) && let Some(axis) = current
    {
        selection.axis = axis;
        selection.stop = 0;
    }
    clamp_selection(x, y, selection);
    let axis = selection.axis;
    let stops = axis_stops(x, y, axis);
    let (a, b) = match axis {
        FadeAxis::X => ("Left", "Right"),
        FadeAxis::Y => ("Top", "Bottom"),
    };
    ui.horizontal(|ui| {
        ui.weak(a);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(b);
        });
    });
    let width = ui.available_width();
    let mut changed = axis_bar(ui, theme, axis, stops, selection, *mirror, vec2(width, 30.));
    if stops.is_empty() {
        ui.weak("No fade on this axis. Click the track to add a stop.");
        return changed;
    }
    ui.weak("Click to add · Drag to move");
    let mut index = selection.stop;
    let stop = stops[index];
    let (position, opacity) = pair(
        ui,
        |ui| {
            number_field(
                ui,
                theme,
                "Position",
                Some(f64::from(stop.offset) * 100.),
                "%",
            )
        },
        |ui| {
            number_field(
                ui,
                theme,
                "Opacity",
                Some(f64::from(stop.alpha) * 100.),
                "%",
            )
        },
    );
    let partner = mirror.then(|| find_mirror_partner(stops, index)).flatten();
    if let Some(edit) = position {
        let next = field_percent(ui, "position", edit, stop.offset * 100., 0., 100.) / 100.;
        move_stop_with_mirror(stops, &mut index, next, partner);
        selection.stop = index;
        changed = Some(edit.done);
    } else if let Some(edit) = opacity {
        let next = field_percent(ui, "opacity", edit, stop.alpha * 100., 0., 100.) / 100.;
        stops[index].alpha = next;
        if let Some(p) = partner {
            stops[p].alpha = next;
        }
        changed = Some(edit.done);
    }
    ui.horizontal(|ui| {
        let mut symmetric = Some(*mirror);
        ui.scope(|ui| checkbox(ui, theme, "Symmetric", &mut symmetric))
            .response
            .on_hover_text("Move matching opposite stops together and link their opacity.");
        *mirror = symmetric.unwrap_or(false);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_chip(ui, theme, "Delete")
                .on_hover_text("Delete selected stop")
                .clicked()
            {
                stops.remove(index);
                selection.stop = index.saturating_sub(1);
                changed = Some(true);
            }
        });
    });
    let id = ui.make_persistent_id("all_stops");
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let label = format!(
        "{} All stops ({})",
        if open { "−" } else { "+" },
        stops.len()
    );
    let toggled = small_chip(ui, theme, &label).clicked();
    if toggled {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        let prior = id.with("selection");
        let focus = (axis == FadeAxis::X, selection.stop);
        let reveal = toggled || ui.data(|d| d.get_temp::<(bool, usize)>(prior)) != Some(focus);
        egui::ScrollArea::vertical()
            .id_salt("stops")
            .max_height(100.)
            .min_scrolled_height(0.)
            .show(ui, |ui| {
                for (i, s) in stops.iter().enumerate() {
                    let text = format!(
                        "{}     {:.2}% position    ·    {:.2}% opacity",
                        i + 1,
                        s.offset * 100.,
                        s.alpha * 100.
                    );
                    let row = ui.selectable_label(i == selection.stop, text);
                    if row.clicked() {
                        selection.stop = i;
                    }
                    if reveal && selection.stop == i {
                        row.scroll_to_me(None);
                    }
                }
            });
        ui.data_mut(|d| d.insert_temp(prior, focus));
    }
    changed
}

fn axis_stops<'a>(
    x: &'a mut Vec<AlphaStop>,
    y: &'a mut Vec<AlphaStop>,
    axis: FadeAxis,
) -> &'a mut Vec<AlphaStop> {
    match axis {
        FadeAxis::X => x,
        FadeAxis::Y => y,
    }
}

fn axis_stops_ref<'a>(x: &'a [AlphaStop], y: &'a [AlphaStop], axis: FadeAxis) -> &'a [AlphaStop] {
    match axis {
        FadeAxis::X => x,
        FadeAxis::Y => y,
    }
}

fn clamp_selection(x: &[AlphaStop], y: &[AlphaStop], selection: &mut FadeSelection) {
    let len = axis_stops_ref(x, y, selection.axis).len();
    selection.stop = len
        .checked_sub(1)
        .map_or(0, |last| selection.stop.min(last));
}

/// Horizontal editing track for either direction.
fn axis_bar(
    ui: &mut Ui,
    theme: &Theme,
    axis: FadeAxis,
    stops: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
    mirror: bool,
    size: Vec2,
) -> Option<bool> {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let is_active_axis = selection.axis == axis;
    let selected_idx = if is_active_axis && !stops.is_empty() {
        Some(selection.stop.min(stops.len() - 1))
    } else {
        None
    };

    let track = rect.shrink2(vec2(HANDLE_MAIN / 2., 0.));
    let pos_on_axis = |offset: f32| lerp(track.x_range(), offset);
    let offset_from_pointer =
        |pointer: egui::Pos2| ((pointer.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
    let label = match axis {
        FadeAxis::X => "Horizontal fade stop",
        FadeAxis::Y => "Vertical fade stop",
    };
    let slider_val = selected_idx.map_or(0.0, |i| f64::from(stops[i].offset));
    response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), slider_val, label));

    let changed_id = response.id.with("has changed");
    let partner_id = response.id.with("mirror partner");
    let mut result = None;

    if let Some(pointer) = response.interact_pointer_pos() {
        let offset = offset_from_pointer(pointer);
        let is_down = response.is_pointer_button_down_on();
        let pressed_now = is_down && ui.input(|input| input.pointer.any_pressed());

        if pressed_now {
            response.request_focus();
            selection.axis = axis;
            let hit_coord = pointer.x;
            let near = stops
                .iter()
                .rposition(|stop| (pos_on_axis(stop.offset) - hit_coord).abs() <= HANDLE_MAIN);

            let (chosen, added) = match near {
                Some(index) => (index, false),
                None => {
                    let alpha = alpha_on(stops, offset);
                    let index = stops.partition_point(|stop| stop.offset <= offset);
                    stops.insert(index, AlphaStop::new(offset, alpha));
                    (index, true)
                }
            };
            selection.stop = chosen;
            let partner = if !added && mirror {
                find_mirror_partner(stops, chosen)
            } else {
                None
            };
            ui.data_mut(|data| {
                data.insert_temp(changed_id, added);
                data.insert_temp(partner_id, partner);
            });
        } else if is_down {
            let drag = response.drag_delta().x;
            if drag != 0.0 && !stops.is_empty() {
                selection.axis = axis;
                let mut current = selection.stop.min(stops.len() - 1);
                let partner: Option<usize> = ui.data(|data| data.get_temp(partner_id)).flatten();
                let next_partner = move_stop_with_mirror(
                    stops,
                    &mut current,
                    offset,
                    mirror.then_some(partner).flatten(),
                );
                selection.stop = current;
                ui.data_mut(|data| {
                    data.insert_temp(changed_id, true);
                    data.insert_temp(partner_id, next_partner);
                });
            }
        }

        if response.double_clicked() && !stops.is_empty() {
            selection.axis = axis;
            let current = selection.stop.min(stops.len() - 1);
            let next_alpha = if stops[current].alpha >= 0.5 {
                0.0
            } else {
                1.0
            };
            let partner = mirror
                .then(|| find_mirror_partner(stops, current))
                .flatten();
            stops[current].alpha = next_alpha;
            if let Some(p) = partner {
                stops[p].alpha = next_alpha;
            }
            result = Some(true);
        } else {
            let has_changed = ui.data(|data| data.get_temp(changed_id)).unwrap_or(false);
            if !is_down {
                ui.data_mut(|data| {
                    data.remove_temp::<bool>(changed_id);
                    data.remove_temp::<Option<usize>>(partner_id);
                });
            }
            if has_changed {
                result = Some(!is_down);
            }
        }
    }

    // Keyboard controls when this track has focus
    if response.has_focus() && !stops.is_empty() {
        selection.axis = axis;
        let mut current = selection.stop.min(stops.len() - 1);
        let steps = arrow_keys(ui, &response);
        let (nudge, cycle) = (steps.x, steps.y);
        if cycle != 0.0 {
            let last = stops.len() - 1;
            current = current.saturating_add_signed(cycle as isize).min(last);
            selection.stop = current;
        }
        if nudge != 0.0 {
            let partner = mirror
                .then(|| find_mirror_partner(stops, current))
                .flatten();
            let offset = (stops[current].offset + nudge / 100.0).clamp(0.0, 1.0);
            move_stop_with_mirror(stops, &mut current, offset, partner);
            selection.stop = current;
            result = Some(true);
        }
        let is_delete = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if [Key::Delete, Key::Backspace].into_iter().any(is_delete) {
            stops.remove(current);
            selection.stop = current.saturating_sub(1);
            result = Some(true);
        }
    }

    // Paint track background + 1D alpha gradient + border
    checkerboard(ui, rect);
    paint_1d_axis(ui, theme, rect, track, stops);
    let border_color = if selection.axis == axis {
        theme.accent_line
    } else {
        theme.border_strong
    };
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, border_color),
        StrokeKind::Inside,
    );
    paint::ring(ui, theme, rect, response.has_focus());

    // Paint stop handles
    let active_idx = if selection.axis == axis {
        Some(selection.stop)
    } else {
        None
    };
    for (index, stop) in stops.iter().enumerate() {
        let center = pos2(pos_on_axis(stop.offset), rect.center().y);
        let handle_size = vec2(HANDLE_MAIN, HANDLE_CROSS);
        let handle = Rect::from_center_size(center, handle_size);
        let painter = ui.painter();
        painter.rect_filled(handle, radius::SMALL, theme.surface_panel);

        // Inner alpha chip
        let chip = handle.shrink(2.5);
        checkerboard(ui, chip);
        painter.rect_filled(chip, 1.0, mask_color(theme, stop.alpha));

        let ring = if active_idx == Some(index) {
            Stroke::new(2.0, theme.accent_line)
        } else {
            Stroke::new(1.0, theme.text_primary)
        };
        let outer = Stroke::new(1.0, theme.surface_app);
        painter.rect_stroke(handle, radius::SMALL, ring, StrokeKind::Inside);
        painter.rect_stroke(handle, radius::SMALL, outer, StrokeKind::Outside);
    }

    result
}

fn small_chip(ui: &mut Ui, theme: &Theme, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        fonts::regular(fonts::size::LABEL),
        theme.text_primary,
    );
    let size = vec2(galley.size().x + space::M, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let bg = if response.hovered() {
        theme.surface_selected
    } else {
        theme.surface_field
    };
    paint::control(ui, theme, &response, bg);
    ui.painter().galley(
        pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        theme.text_primary,
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    paint::pointing(ui, response)
}

fn small_icon_chip(ui: &mut Ui, theme: &Theme, icon: Icon, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let bg = if response.hovered() {
        theme.surface_selected
    } else {
        theme.surface_field
    };
    paint::control(ui, theme, &response, bg);
    let color = if response.hovered() {
        theme.text_primary
    } else {
        theme.text_muted
    };
    paint::icon(ui, rect.center(), icon, fonts::size::LABEL, color);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tooltip));
    paint::pointing(ui, response).on_hover_text(tooltip)
}

/// Evaluates linear alpha along one axis. Empty stops return `1.0`.
pub(crate) fn alpha_on(stops: &[AlphaStop], offset: f32) -> f32 {
    let Some(first) = stops.first() else {
        return 1.0;
    };
    let u = offset.clamp(0.0, 1.0);
    if u <= first.offset {
        return first.alpha.clamp(0.0, 1.0);
    }
    if let Some(last) = stops.last()
        && u >= last.offset
    {
        return last.alpha.clamp(0.0, 1.0);
    }
    for pair in stops.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if u >= a.offset && u <= b.offset {
            let span = b.offset - a.offset;
            if span <= 1e-6 {
                return b.alpha.clamp(0.0, 1.0);
            }
            return lerp(a.alpha..=b.alpha, (u - a.offset) / span).clamp(0.0, 1.0);
        }
    }
    stops.last().map_or(1.0, |stop| stop.alpha.clamp(0.0, 1.0))
}

fn find_mirror_partner(stops: &[AlphaStop], index: usize) -> Option<usize> {
    if stops.len() < 2 || index >= stops.len() {
        return None;
    }
    let target = 1.0 - stops[index].offset;
    let alpha = stops[index].alpha;
    let mut best = None;
    let mut best_dist = 0.045_f32;
    for (i, stop) in stops.iter().enumerate() {
        if i == index {
            continue;
        }
        let dist = (stop.offset - target).abs();
        if dist < best_dist && (stop.alpha - alpha).abs() < 0.05 {
            best_dist = dist;
            best = Some(i);
        }
    }
    best
}

fn move_stop_with_mirror(
    stops: &mut [AlphaStop],
    selected: &mut usize,
    offset: f32,
    partner: Option<usize>,
) -> Option<usize> {
    let clamped = offset.clamp(0.0, 1.0);
    if *selected >= stops.len() {
        return None;
    }
    stops[*selected].offset = clamped;
    let mut partner_idx = partner.filter(|&p| p < stops.len() && p != *selected);
    if let Some(p) = partner_idx {
        stops[p].offset = (1.0 - clamped).clamp(0.0, 1.0);
    }

    // Insertion-sort while tracking both `selected` and `partner_idx`.
    for i in 1..stops.len() {
        let mut j = i;
        while j > 0 && stops[j].offset < stops[j - 1].offset {
            stops.swap(j, j - 1);
            if *selected == j {
                *selected = j - 1;
            } else if *selected == j - 1 {
                *selected = j;
            }
            if let Some(p) = partner_idx {
                if p == j {
                    partner_idx = Some(j - 1);
                } else if p == j - 1 {
                    partner_idx = Some(j);
                }
            }
            j -= 1;
        }
    }
    partner_idx
}

fn mask_color(theme: &Theme, alpha: f32) -> Color32 {
    let base = theme.text_primary;
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a)
}

fn paint_1d_axis(ui: &Ui, theme: &Theme, rect: Rect, track: Rect, stops: &[AlphaStop]) {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        ui.painter().rect_filled(rect, 0.0, mask_color(theme, 1.0));
        return;
    };
    let mut mesh = Mesh::default();
    let coord = |offset: f32| lerp(track.x_range(), offset);
    let mut segment = |start: f32, end: f32, a0: f32, a1: f32| {
        if (end - start).abs() < 1e-4 {
            return;
        }
        let c0 = mask_color(theme, a0);
        let c1 = mask_color(theme, a1);
        let part = Rect::from_x_y_ranges(start..=end, rect.y_range());
        quad(&mut mesh, part, [c0, c1, c1, c0]);
    };
    let (rect_start, rect_end) = (rect.left(), rect.right());
    segment(rect_start, coord(first.offset), first.alpha, first.alpha);
    for pair in stops.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        segment(coord(a.offset), coord(b.offset), a.alpha, b.alpha);
    }
    segment(coord(last.offset), rect_end, last.alpha, last.alpha);
    ui.painter().add(Shape::mesh(mesh));
}

/// Paints exact intersected 2D alpha `alpha_x(u) * alpha_y(v)` over `rect` using a
/// piecewise-bilinear quad grid split at all X and Y stop offsets.
fn paint_2d_mask(ui: &Ui, theme: &Theme, rect: Rect, x: &[AlphaStop], y: &[AlphaStop]) {
    let xs = grid_breaks(x);
    let ys = grid_breaks(y);
    let mut mesh = Mesh::default();
    for x_pair in xs.windows(2) {
        let [u0, u1] = [x_pair[0], x_pair[1]];
        let ax0 = alpha_on(x, u0);
        let ax1 = alpha_on(x, u1);
        let x0 = lerp(rect.x_range(), u0);
        let x1 = lerp(rect.x_range(), u1);
        for y_pair in ys.windows(2) {
            let [v0, v1] = [y_pair[0], y_pair[1]];
            let ay0 = alpha_on(y, v0);
            let ay1 = alpha_on(y, v1);
            let y0 = lerp(rect.y_range(), v0);
            let y1 = lerp(rect.y_range(), v1);
            let cell = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
            let corners = [
                mask_color(theme, ax0 * ay0),
                mask_color(theme, ax1 * ay0),
                mask_color(theme, ax1 * ay1),
                mask_color(theme, ax0 * ay1),
            ];
            quad(&mut mesh, cell, corners);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn grid_breaks(stops: &[AlphaStop]) -> Vec<f32> {
    let mut breaks = Vec::with_capacity(stops.len() + 2);
    breaks.push(0.0);
    for stop in stops {
        let u = stop.offset.clamp(0.0, 1.0);
        if breaks.last().is_none_or(|&last| (u - last).abs() > 1e-4) {
            breaks.push(u);
        }
    }
    if breaks.last().is_none_or(|&last| (1.0 - last).abs() > 1e-4) {
        breaks.push(1.0);
    }
    breaks
}

fn preview_image(
    ui: &Ui,
    theme: &Theme,
    area: Rect,
    x: &[AlphaStop],
    y: &[AlphaStop],
    texture: Option<&egui::TextureHandle>,
) {
    let Some(texture) = texture else {
        fade_swatch(ui, theme, area, x, y);
        return;
    };
    ui.painter()
        .rect_filled(area, radius::CONTROL, theme.surface_app);
    let size = texture.resolution_vec2();
    let rect = Rect::from_center_size(
        area.center(),
        size * (area.width() / size.x).min(area.height() / size.y),
    );
    checkerboard(ui, rect);
    // Vary the opacity of the cached layer without uploading any new pixels.
    let mut mesh = Mesh::with_texture(texture.id());
    let breaks = |stops: &[AlphaStop]| {
        let mut points = grid_breaks(stops);
        if !x.is_empty() && !y.is_empty() {
            points.extend((1..16).map(|i| i as f32 / 16.));
            points.sort_by(f32::total_cmp);
            points.dedup();
        }
        points
    };
    let us = breaks(x);
    let vs = breaks(y);
    let stride = us.len() as u32;
    for (j, &v) in vs.iter().enumerate() {
        for (i, &u) in us.iter().enumerate() {
            let at = mesh.vertices.len() as u32;
            let alpha = alpha_on(x, u) * alpha_on(y, v);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: rect.lerp_inside(vec2(u, v)),
                uv: pos2(u, v),
                color: Color32::from_white_alpha((alpha * 255.).round() as u8),
            });
            if i > 0 && j > 0 {
                mesh.add_triangle(at - stride - 1, at - stride, at);
                mesh.add_triangle(at - stride - 1, at, at - 1);
            }
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Screen, pointer};
    use crate::tokens::DARK;
    use egui::Event;

    #[test]
    fn switching_axes_and_pages_keeps_the_popup_in_place() {
        use std::cell::Cell;
        let mut screen = Screen::new();
        let mut x = vec![
            AlphaStop::new(0.04, 0.),
            AlphaStop::new(0.1, 0.),
            AlphaStop::new(0.5, 0.),
            AlphaStop::new(0.98, 0.),
        ];
        let original = x.clone();
        let mut y = vec![];
        let mut selection = FadeSelection {
            axis: FadeAxis::Y,
            stop: 0,
        };
        let mut mirror = false;
        let bounds = Cell::new(Rect::NOTHING);
        let mode = Cell::new(Page::Advanced);
        let button = Cell::new(egui::Pos2::ZERO);
        let selected = Cell::new(FadeAxis::Y);
        let mut show = |ui: &mut Ui| {
            ui.add_space(212.);
            ui.horizontal(|ui| {
                ui.add_space(340.);
                button.set(ui.next_widget_position() + Vec2::splat(12.));
                fade_button(ui, &DARK, "Mask fade", &x.clone(), &[], |ui, _| {
                    let id = ui.make_persistent_id("fade_page");
                    ui.data_mut(|d| d.insert_temp(id, mode.get()));
                    let result = fade_editor(
                        ui,
                        &DARK,
                        &mut x,
                        &mut y,
                        &mut selection,
                        &mut mirror,
                        FadeOptions {
                            popup: true,
                            ..Default::default()
                        },
                    );
                    assert_eq!(result.changed, None);
                    selected.set(selection.axis);
                    bounds.set(ui.min_rect());
                    Some(())
                });
            });
        };
        screen.frame(vec![], &mut show);
        screen.click(button.get(), &mut show);
        screen.frame(vec![], &mut show);
        let rect = bounds.get();
        assert!(rect.is_finite() && rect.bottom() <= 300.);
        // Header, spacing and preview stay above both tabs.
        screen.click(rect.min + vec2(36., 166.), &mut show);
        screen.frame(vec![], &mut show);
        assert_eq!(selected.get(), FadeAxis::X);
        assert_eq!(bounds.get(), rect);
        screen.click(rect.min + vec2(119., 166.), &mut show);
        assert_eq!(selected.get(), FadeAxis::Y);
        for page in [Page::Simple, Page::Saved, Page::Advanced] {
            mode.set(page);
            screen.frame(vec![], &mut show);
            assert_eq!(bounds.get(), rect);
        }
        assert_eq!(x, original);
        assert!(y.is_empty());
    }

    #[test]
    fn mirror_move_moves_both_stops_symmetrically() {
        let mut stops = vec![
            AlphaStop::new(0.1, 0.0),
            AlphaStop::new(0.4, 1.0),
            AlphaStop::new(0.6, 1.0),
            AlphaStop::new(0.9, 0.0),
        ];
        let mut selected = 1;
        let partner = find_mirror_partner(&stops, selected);
        assert_eq!(partner, Some(2));
        move_stop_with_mirror(&mut stops, &mut selected, 0.3, partner);
        assert_eq!(selected, 1);
        assert!((stops[1].offset - 0.3).abs() < 1e-6);
        assert!((stops[2].offset - 0.7).abs() < 1e-6);
    }

    #[test]
    fn can_add_and_drag_stops_on_both_x_and_y_axes() {
        let mut x = vec![AlphaStop::new(0.0, 0.0), AlphaStop::new(1.0, 1.0)];
        let mut y = vec![AlphaStop::new(0.4, 1.0), AlphaStop::new(1.0, 0.0)];
        let mut selection = FadeSelection::default();
        let mut mirror = false;

        let mut screen = Screen::new();
        screen.frame(vec![], &mut |ui: &mut Ui| {
            fade_editor(
                ui,
                &DARK,
                &mut x,
                &mut y,
                &mut selection,
                &mut mirror,
                FadeOptions::default(),
            );
        });

        let mut origin = pos2(0.0, 0.0);
        screen.frame(vec![], &mut |ui: &mut Ui| {
            origin = ui.next_widget_position();
            axis_bar(
                ui,
                &DARK,
                FadeAxis::X,
                &mut x,
                &mut selection,
                false,
                vec2(200.0, 22.0),
            );
        });
        let mid_x = pos2(origin.x + 100.0, origin.y + 11.0);
        let drag_x = pos2(origin.x + 140.0, origin.y + 11.0);
        let mut x_edits = Vec::new();
        {
            let mut show_x = |ui: &mut Ui| {
                x_edits.extend(axis_bar(
                    ui,
                    &DARK,
                    FadeAxis::X,
                    &mut x,
                    &mut selection,
                    false,
                    vec2(200.0, 22.0),
                ));
            };
            screen.frame(vec![Event::PointerMoved(mid_x)], &mut show_x);
            screen.frame(vec![pointer(mid_x, true)], &mut show_x);
            screen.frame(vec![Event::PointerMoved(drag_x)], &mut show_x);
            screen.frame(vec![pointer(drag_x, false)], &mut show_x);
        }
        assert_eq!(x.len(), 3);
        assert_eq!(selection.axis, FadeAxis::X);
        assert!(x[selection.stop].offset > 0.65);
        assert_eq!(x_edits.last(), Some(&true));

        let click_y = pos2(origin.x + 20.0, origin.y + 11.0);
        let drag_y = pos2(origin.x + 45.0, origin.y + 11.0);
        let mut y_edits = Vec::new();
        {
            let mut show_y = |ui: &mut Ui| {
                y_edits.extend(axis_bar(
                    ui,
                    &DARK,
                    FadeAxis::Y,
                    &mut y,
                    &mut selection,
                    false,
                    vec2(140.0, 22.0),
                ));
            };
            screen.frame(vec![], &mut show_y);
            screen.frame(vec![Event::PointerMoved(click_y)], &mut show_y);
            screen.frame(vec![pointer(click_y, true)], &mut show_y);
            screen.frame(vec![Event::PointerMoved(drag_y)], &mut show_y);
            screen.frame(vec![pointer(drag_y, false)], &mut show_y);
        }
        assert_eq!(y.len(), 3);
        assert_eq!(selection.axis, FadeAxis::Y);
        assert!(y[selection.stop].offset > 0.2);
        assert_eq!(y_edits.last(), Some(&true));

        // Keyboard ArrowRight nudges Y stop, Delete removes it
        let before = y[selection.stop].offset;
        screen.press(Key::ArrowRight, &mut |ui: &mut Ui| {
            axis_bar(
                ui,
                &DARK,
                FadeAxis::Y,
                &mut y,
                &mut selection,
                false,
                vec2(140.0, 22.0),
            );
        });
        assert!(y[selection.stop].offset > before);
        screen.press(Key::Delete, &mut |ui: &mut Ui| {
            axis_bar(
                ui,
                &DARK,
                FadeAxis::Y,
                &mut y,
                &mut selection,
                false,
                vec2(140.0, 22.0),
            );
        });
        assert_eq!(y.len(), 2);
    }
}
