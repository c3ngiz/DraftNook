//! Dual-axis (X and Y) alpha mask fade editor inspired by cssgradient.io.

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

const TRACK_THICKNESS: f32 = 22.0;
const TRACK_GAP: f32 = 6.0;
const PREVIEW_WIDTH: f32 = 236.0;
const PREVIEW_HEIGHT: f32 = 136.0;
const HANDLE_MAIN: f32 = 10.0;
const HANDLE_CROSS: f32 = 24.0;
const EDITOR_WIDTH: f32 = TRACK_THICKNESS + TRACK_GAP + PREVIEW_WIDTH;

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

    let popup = Popup::menu(&response)
        .align(RectAlign::LEFT_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(space::L);
    popup
        .show(|ui| content(ui, response.id))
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

/// Full dual-axis (X & Y) mask fade editor: top horizontal X stop bar, left vertical Y stop bar,
/// central 2D live preview, mirror symmetry toggle, generic built-in presets, user-saved custom
/// presets, selected stop position/opacity inputs, and an axis stop list.
pub fn fade_editor(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
    mirror: &mut bool,
    custom_presets: &[FadePresetItem<'_>],
) -> FadeEdit {
    ui.set_width(EDITOR_WIDTH);
    let mut edit = FadeEdit::default();

    // Header row: title + Mirror toggle
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Mask fade")
                .font(fonts::medium(fonts::size::BODY))
                .color(theme.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut mirror_opt = Some(*mirror);
            if checkbox(ui, theme, "Mirror", &mut mirror_opt)
                && let Some(value) = mirror_opt
            {
                *mirror = value;
            }
        });
    });

    ui.add_space(space::XS);

    // Top row: corner X/Y toggle + horizontal X-axis stop bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(TRACK_GAP);
        let corner_label = match selection.axis {
            FadeAxis::X => "X",
            FadeAxis::Y => "Y",
        };
        let (corner_rect, corner_resp) =
            ui.allocate_exact_size(Vec2::splat(TRACK_THICKNESS), Sense::click());
        paint::control(ui, theme, &corner_resp, theme.surface_field);
        ui.painter().text(
            corner_rect.center(),
            Align2::CENTER_CENTER,
            corner_label,
            fonts::medium(fonts::size::LABEL),
            theme.accent_line,
        );
        if paint::pointing(ui, corner_resp)
            .on_hover_text("Switch active axis (X / Y)")
            .clicked()
        {
            selection.axis = match selection.axis {
                FadeAxis::X => FadeAxis::Y,
                FadeAxis::Y => FadeAxis::X,
            };
        }

        let x_change = axis_bar(
            ui,
            theme,
            FadeAxis::X,
            x,
            selection,
            *mirror,
            vec2(PREVIEW_WIDTH, TRACK_THICKNESS),
        );
        edit.merge_change(x_change);
    });

    ui.add_space(TRACK_GAP);

    // Bottom stage row: vertical Y-axis stop bar + 2D live alpha preview
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(TRACK_GAP);
        let y_change = axis_bar(
            ui,
            theme,
            FadeAxis::Y,
            y,
            selection,
            *mirror,
            vec2(TRACK_THICKNESS, PREVIEW_HEIGHT),
        );
        edit.merge_change(y_change);

        let (preview_rect, _) =
            ui.allocate_exact_size(vec2(PREVIEW_WIDTH, PREVIEW_HEIGHT), Sense::hover());
        checkerboard(ui, preview_rect);
        paint_2d_mask(ui, theme, preview_rect, x, y);
        paint_guide_lines(ui, theme, preview_rect, x, y, *selection, *mirror);
        ui.painter().rect_stroke(
            preview_rect,
            0.0,
            Stroke::new(1.0, theme.border_strong),
            StrokeKind::Inside,
        );
    });

    ui.add_space(space::S);

    // Generic built-in presets + Clear X/Y
    let built_in_changed = preset_rows(ui, theme, x, y, selection, custom_presets, &mut edit);
    edit.merge_change(built_in_changed);

    ui.add_space(space::S);

    // Selected stop controls (Position % + Opacity % + quick flip + delete)
    clamp_selection(x, y, selection);
    let stop_edit = selected_stop_controls(ui, theme, x, y, selection, *mirror);
    edit.merge_change(stop_edit);

    ui.add_space(space::S);

    // Axis tabs + stop list
    let list_edit = stop_list_section(ui, theme, x, y, selection);
    edit.merge_change(list_edit);

    edit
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

/// Interactive horizontal (X) or vertical (Y) stop track.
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

    let track = match axis {
        FadeAxis::X => rect.shrink2(vec2(HANDLE_MAIN / 2.0, 0.0)),
        FadeAxis::Y => rect.shrink2(vec2(0.0, HANDLE_MAIN / 2.0)),
    };
    let pos_on_axis = |offset: f32| match axis {
        FadeAxis::X => lerp(track.x_range(), offset),
        FadeAxis::Y => lerp(track.y_range(), offset),
    };
    let offset_from_pointer = |pointer: egui::Pos2| match axis {
        FadeAxis::X => ((pointer.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0),
        FadeAxis::Y => ((pointer.y - track.top()) / track.height().max(1.0)).clamp(0.0, 1.0),
    };
    let pointer_coord = |pointer: egui::Pos2| match axis {
        FadeAxis::X => pointer.x,
        FadeAxis::Y => pointer.y,
    };

    let label = match axis {
        FadeAxis::X => "Mask fade X stop",
        FadeAxis::Y => "Mask fade Y stop",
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
            let hit_coord = pointer_coord(pointer);
            let near = stops
                .iter()
                .rposition(|stop| (pos_on_axis(stop.offset) - hit_coord).abs() <= HANDLE_MAIN);

            let (chosen, added) = match near {
                Some(index) => (index, false),
                None => {
                    let alpha = default_inserted_alpha(stops, offset);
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
            let drag = match axis {
                FadeAxis::X => response.drag_delta().x,
                FadeAxis::Y => response.drag_delta().y,
            };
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
        let (nudge, cycle) = match axis {
            FadeAxis::X => (steps.x, steps.y),
            FadeAxis::Y => (steps.y, steps.x),
        };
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
    paint_1d_axis(ui, theme, rect, track, axis, stops);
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
        let center = match axis {
            FadeAxis::X => pos2(pos_on_axis(stop.offset), rect.center().y),
            FadeAxis::Y => pos2(rect.center().x, pos_on_axis(stop.offset)),
        };
        let handle_size = match axis {
            FadeAxis::X => vec2(HANDLE_MAIN, HANDLE_CROSS),
            FadeAxis::Y => vec2(HANDLE_CROSS, HANDLE_MAIN),
        };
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

fn preset_rows(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
    custom_presets: &[FadePresetItem<'_>],
    edit: &mut FadeEdit,
) -> Option<bool> {
    let mut changed = None;

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Presets")
                .font(fonts::regular(fonts::size::LABEL))
                .color(theme.text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_chip(ui, theme, "Clear Y").clicked() && !y.is_empty() {
                y.clear();
                changed = Some(true);
            }
            if small_chip(ui, theme, "Clear X").clicked() && !x.is_empty() {
                x.clear();
                changed = Some(true);
            }
        });
    });

    ui.add_space(space::XXS);

    // Built-in generic presets
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(space::XS);
        let builtins: [(&str, &[AlphaStop], &[AlphaStop]); 4] = [
            (
                "Bottom",
                &[],
                &[AlphaStop::new(0.4, 1.0), AlphaStop::new(1.0, 0.0)],
            ),
            (
                "Top",
                &[],
                &[AlphaStop::new(0.0, 0.0), AlphaStop::new(0.6, 1.0)],
            ),
            (
                "Sides X",
                &[
                    AlphaStop::new(0.05, 0.0),
                    AlphaStop::new(0.30, 1.0),
                    AlphaStop::new(0.70, 1.0),
                    AlphaStop::new(0.95, 0.0),
                ],
                &[],
            ),
            (
                "All edges",
                &[
                    AlphaStop::new(0.0, 0.0),
                    AlphaStop::new(0.25, 1.0),
                    AlphaStop::new(0.75, 1.0),
                    AlphaStop::new(1.0, 0.0),
                ],
                &[
                    AlphaStop::new(0.0, 0.0),
                    AlphaStop::new(0.25, 1.0),
                    AlphaStop::new(0.75, 1.0),
                    AlphaStop::new(1.0, 0.0),
                ],
            ),
        ];

        for (name, px, py) in builtins {
            if small_chip(ui, theme, name).clicked() {
                *x = px.to_vec();
                *y = py.to_vec();
                selection.axis = if !x.is_empty() {
                    FadeAxis::X
                } else {
                    FadeAxis::Y
                };
                selection.stop = 0;
                changed = Some(true);
            }
        }
    });

    // User-saved custom presets + "+ Save" inline creator
    let saving_id = ui.make_persistent_id("fade_preset_saving");
    let name_id = ui.make_persistent_id("fade_preset_draft_name");
    let mut is_saving: bool = ui.data(|data| data.get_temp(saving_id)).unwrap_or(false);

    ui.add_space(space::XXS);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(space::XS);
        for (index, preset) in custom_presets.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if small_chip(ui, theme, preset.name).clicked() {
                    *x = preset.x.to_vec();
                    *y = preset.y.to_vec();
                    selection.axis = if !x.is_empty() {
                        FadeAxis::X
                    } else {
                        FadeAxis::Y
                    };
                    selection.stop = 0;
                    changed = Some(true);
                }
                if small_icon_chip(ui, theme, Icon::X, "Delete preset").clicked() {
                    edit.preset = Some(FadePresetAction::Delete(index));
                }
            });
        }
        if !is_saving && small_chip(ui, theme, "+ Save preset").clicked() {
            is_saving = true;
            ui.data_mut(|data| {
                data.insert_temp(saving_id, true);
                data.insert_temp(name_id, String::new());
            });
        }
    });

    if is_saving {
        ui.add_space(space::XS);
        let mut draft: String = ui.data(|data| data.get_temp(name_id)).unwrap_or_default();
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
                data.insert_temp(saving_id, false);
                data.remove_temp::<String>(name_id);
            });
        } else if cancel {
            ui.data_mut(|data| {
                data.insert_temp(saving_id, false);
                data.remove_temp::<String>(name_id);
            });
        } else {
            ui.data_mut(|data| data.insert_temp(name_id, draft));
        }
    }

    changed
}

fn selected_stop_controls(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
    mirror: bool,
) -> Option<bool> {
    let stops = axis_stops(x, y, selection.axis);
    if stops.is_empty() {
        let axis_name = match selection.axis {
            FadeAxis::X => "X",
            FadeAxis::Y => "Y",
        };
        ui.label(
            egui::RichText::new(format!(
                "{axis_name} axis empty (100% opaque). Click the {axis_name} track to add a stop."
            ))
            .font(fonts::regular(fonts::size::LABEL))
            .color(theme.text_muted),
        );
        return None;
    }

    let mut current = selection.stop.min(stops.len() - 1);
    let stop = stops[current];
    let mut changed = None;

    ui.horizontal(|ui| {
        let axis_name = match selection.axis {
            FadeAxis::X => "X",
            FadeAxis::Y => "Y",
        };
        ui.label(
            egui::RichText::new(format!("{axis_name} stop #{}", current + 1))
                .font(fonts::medium(fonts::size::LABEL))
                .color(theme.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            if small_icon_chip(ui, theme, Icon::X, "Remove stop").clicked() {
                stops.remove(current);
                selection.stop = current.saturating_sub(1);
                changed = Some(true);
            }
            if small_chip(ui, theme, "0↔100%").clicked() {
                let partner = mirror
                    .then(|| find_mirror_partner(stops, current))
                    .flatten();
                let next_alpha = if stops[current].alpha >= 0.5 {
                    0.0
                } else {
                    1.0
                };
                stops[current].alpha = next_alpha;
                if let Some(p) = partner {
                    stops[p].alpha = next_alpha;
                }
                changed = Some(true);
            }
        });
    });

    if changed.is_some() {
        return changed;
    }

    ui.add_space(space::XXS);

    let (pos_edit, alpha_edit) = pair(
        ui,
        |ui| {
            number_field(
                ui,
                theme,
                "Pos",
                Some((f64::from(stop.offset) * 100.0).round()),
                "%",
            )
        },
        |ui| {
            number_field(
                ui,
                theme,
                "Op",
                Some((f64::from(stop.alpha) * 100.0).round()),
                "%",
            )
        },
    );

    if let Some(edit) = pos_edit {
        let next = edit
            .change
            .apply(f64::from(stop.offset) * 100.0, &(0.0..=100.0)) as f32
            / 100.0;
        let partner = mirror
            .then(|| find_mirror_partner(stops, current))
            .flatten();
        move_stop_with_mirror(stops, &mut current, next, partner);
        selection.stop = current;
        changed = Some(edit.done);
    }

    if let Some(edit) = alpha_edit {
        let next = edit
            .change
            .apply(f64::from(stop.alpha) * 100.0, &(0.0..=100.0)) as f32
            / 100.0;
        let partner = mirror
            .then(|| find_mirror_partner(stops, current))
            .flatten();
        stops[current].alpha = next;
        if let Some(p) = partner {
            stops[p].alpha = next;
        }
        changed = Some(changed.unwrap_or(false) || edit.done);
    }

    changed
}

fn stop_list_section(
    ui: &mut Ui,
    theme: &Theme,
    x: &mut Vec<AlphaStop>,
    y: &mut Vec<AlphaStop>,
    selection: &mut FadeSelection,
) -> Option<bool> {
    let mut changed = None;
    let x_label = format!("X ({})", x.len());
    let y_label = format!("Y ({})", y.len());

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let tabs_w = (ui.available_width() - 62.0).max(110.0);
        ui.allocate_ui_with_layout(
            vec2(tabs_w, height::CONTROL),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                let mut current = Some(selection.axis);
                let options = [
                    (FadeAxis::X, x_label.as_str()),
                    (FadeAxis::Y, y_label.as_str()),
                ];
                if segmented_control(ui, theme, &mut current, &options)
                    && let Some(axis) = current
                {
                    selection.axis = axis;
                    selection.stop = 0;
                }
            },
        );
        if small_chip(ui, theme, "+ Stop").clicked() {
            let stops = axis_stops(x, y, selection.axis);
            let offset = 0.5;
            let alpha = default_inserted_alpha(stops, offset);
            let index = stops.partition_point(|stop| stop.offset <= offset);
            stops.insert(index, AlphaStop::new(offset, alpha));
            selection.stop = index;
            changed = Some(true);
        }
    });

    let stops = axis_stops(x, y, selection.axis);
    if stops.is_empty() {
        return changed;
    }

    ui.add_space(space::XXS);
    let mut remove_idx = None;
    for (index, stop) in stops.iter().enumerate() {
        let is_selected = index == selection.stop;
        let row_size = vec2(ui.available_width(), 24.0);
        let (rect, response) = ui.allocate_exact_size(row_size, Sense::click());
        let bg = if is_selected {
            theme.surface_selected
        } else if response.hovered() {
            theme.surface_field
        } else {
            theme.surface_app
        };
        let border = if is_selected {
            theme.accent_line
        } else {
            theme.border_subtle
        };
        paint::frame(ui, rect, bg, border);

        let chip =
            Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), vec2(12.0, 12.0));
        checkerboard(ui, chip);
        ui.painter()
            .rect_filled(chip, 1.0, mask_color(theme, stop.alpha));
        ui.painter().rect_stroke(
            chip,
            1.0,
            Stroke::new(1.0, theme.border_strong),
            StrokeKind::Inside,
        );

        let text = format!(
            "#{}   {}%   ·   α {}%",
            index + 1,
            (stop.offset * 100.0).round() as i32,
            (stop.alpha * 100.0).round() as i32,
        );
        ui.painter().text(
            pos2(chip.right() + space::S, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            fonts::regular(fonts::size::LABEL),
            theme.text_primary,
        );

        let del_rect =
            Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(18.0, 18.0));
        let del_resp = ui.interact(del_rect, response.id.with(("del", index)), Sense::click());
        let del_color = if del_resp.hovered() {
            theme.status_danger
        } else {
            theme.text_muted
        };
        paint::icon(
            ui,
            del_rect.center(),
            Icon::X,
            fonts::size::LABEL,
            del_color,
        );

        if del_resp.clicked() {
            remove_idx = Some(index);
        } else if response.clicked() {
            selection.stop = index;
        }
    }

    if let Some(index) = remove_idx {
        stops.remove(index);
        selection.stop = selection.stop.min(stops.len().saturating_sub(1));
        changed = Some(true);
    }

    changed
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

fn default_inserted_alpha(stops: &[AlphaStop], offset: f32) -> f32 {
    if stops.is_empty() {
        if offset > 0.5 { 0.0 } else { 1.0 }
    } else {
        alpha_on(stops, offset)
    }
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

/// Paints a 1D alpha ramp along X or Y inside `rect`.
fn paint_1d_axis(
    ui: &Ui,
    theme: &Theme,
    rect: Rect,
    track: Rect,
    axis: FadeAxis,
    stops: &[AlphaStop],
) {
    if stops.is_empty() {
        ui.painter().rect_filled(rect, 0.0, mask_color(theme, 1.0));
        return;
    }
    let mut mesh = Mesh::default();
    let coord = |offset: f32| match axis {
        FadeAxis::X => lerp(track.x_range(), offset),
        FadeAxis::Y => lerp(track.y_range(), offset),
    };
    let mut segment = |start: f32, end: f32, a0: f32, a1: f32| {
        if (end - start).abs() < 1e-4 {
            return;
        }
        let c0 = mask_color(theme, a0);
        let c1 = mask_color(theme, a1);
        match axis {
            FadeAxis::X => {
                let part = Rect::from_x_y_ranges(start..=end, rect.y_range());
                quad(&mut mesh, part, [c0, c1, c1, c0]);
            }
            FadeAxis::Y => {
                let part = Rect::from_x_y_ranges(rect.x_range(), start..=end);
                quad(&mut mesh, part, [c0, c0, c1, c1]);
            }
        }
    };

    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return;
    };
    let (rect_start, rect_end) = match axis {
        FadeAxis::X => (rect.left(), rect.right()),
        FadeAxis::Y => (rect.top(), rect.bottom()),
    };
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

fn paint_guide_lines(
    ui: &Ui,
    theme: &Theme,
    rect: Rect,
    x: &[AlphaStop],
    y: &[AlphaStop],
    selection: FadeSelection,
    mirror: bool,
) {
    let stops = axis_stops_ref(x, y, selection.axis);
    let Some(stop) = stops.get(selection.stop) else {
        return;
    };
    let draw_line = |offset: f32, stroke: Stroke| match selection.axis {
        FadeAxis::X => {
            let px = lerp(rect.x_range(), offset.clamp(0.0, 1.0));
            ui.painter()
                .line_segment([pos2(px, rect.top()), pos2(px, rect.bottom())], stroke);
        }
        FadeAxis::Y => {
            let py = lerp(rect.y_range(), offset.clamp(0.0, 1.0));
            ui.painter()
                .line_segment([pos2(rect.left(), py), pos2(rect.right(), py)], stroke);
        }
    };
    draw_line(stop.offset, Stroke::new(1.5, theme.accent_line));
    if mirror && let Some(partner_idx) = find_mirror_partner(stops, selection.stop) {
        draw_line(
            stops[partner_idx].offset,
            Stroke::new(1.0, theme.accent_line.gamma_multiply(0.5)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Screen, pointer};
    use crate::tokens::DARK;
    use egui::Event;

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
            fade_editor(ui, &DARK, &mut x, &mut y, &mut selection, &mut mirror, &[]);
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

        let click_y = pos2(origin.x + 11.0, origin.y + 20.0);
        let drag_y = pos2(origin.x + 11.0, origin.y + 45.0);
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
                    vec2(22.0, 140.0),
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

        // Keyboard ArrowDown nudges Y stop, Delete removes it
        let before = y[selection.stop].offset;
        screen.press(Key::ArrowDown, &mut |ui: &mut Ui| {
            axis_bar(
                ui,
                &DARK,
                FadeAxis::Y,
                &mut y,
                &mut selection,
                false,
                vec2(22.0, 140.0),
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
                vec2(22.0, 140.0),
            );
        });
        assert_eq!(y.len(), 2);
    }
}
