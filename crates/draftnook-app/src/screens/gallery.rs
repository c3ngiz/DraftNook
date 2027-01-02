//! The widget gallery: every control of `draftnook-ui` in one window.
//!
//! Start it with `cargo run -- --gallery`.

use draftnook_ui::tokens::{self, space};
use draftnook_ui::{
    AlphaStop, ButtonKind, Card, ChipKind, ColorStop, FadeAxis, FadePresetAction, FadePresetItem,
    FadeSelection, Icon, MenuItem, MessageKind, MessageResult, PaletteResult, Rgba, Theme,
    ValueRow, button, card, checkbox, chip, color_button, color_swatches, dialog, dropdown,
    fade_button, fade_editor, fonts, gradient_bar, icon_button, large_button, live_field,
    menu_button, message, nine_places, number_field, palette, pins, search_dropdown,
    segmented_control, table_row, tabs, text_area, text_field, toggle, value_row,
};
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};

const FIELD_WIDTH: f32 = 200.0;
const COUNTRIES: [&str; 4] = ["Austria", "Germany", "Switzerland", "Türkiye"];

#[derive(Clone, Copy, PartialEq)]
enum Blend {
    Normal,
    Multiply,
    Screen,
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

pub struct GalleryApp {
    theme: Theme,
    clicks: u32,
    tool: &'static str,
    text: String,
    width: f64,
    /// Differs from the width while the label is dragged.
    shown_width: f64,
    commits: u32,
    blend: Option<Blend>,
    /// An index in `COUNTRIES`.
    country: usize,
    place: Option<[usize; 2]>,
    sides: [bool; 4],
    align: Option<Align>,
    tab: Align,
    checked: Option<bool>,
    enabled: Option<bool>,
    color: Rgba,
    stops: Vec<ColorStop>,
    selected_stop: usize,
    fade_x: Vec<AlphaStop>,
    fade_y: Vec<AlphaStop>,
    fade_selection: FadeSelection,
    fade_mirror: bool,
    fade_presets: Vec<(String, Vec<AlphaStop>, Vec<AlphaStop>)>,
    show_dialog: bool,
    show_message: bool,
    show_palette: bool,
}

impl GalleryApp {
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            clicks: 0,
            tool: "Move",
            text: "Card".to_owned(),
            width: 320.0,
            shown_width: 320.0,
            commits: 0,
            blend: Some(Blend::Normal),
            country: 0,
            place: Some([1, 1]),
            sides: [true, false, false, true],
            align: Some(Align::Left),
            tab: Align::Left,
            checked: Some(true),
            enabled: Some(true),
            color: [0.95, 0.64, 0.23, 1.0],
            stops: vec![
                ColorStop {
                    offset: 0.0,
                    color: [0.49, 0.23, 0.93, 1.0],
                },
                ColorStop {
                    offset: 1.0,
                    color: [0.95, 0.64, 0.23, 1.0],
                },
            ],
            selected_stop: 0,
            fade_x: vec![
                AlphaStop::new(0.05, 0.0),
                AlphaStop::new(0.45, 1.0),
                AlphaStop::new(0.55, 1.0),
                AlphaStop::new(0.95, 0.0),
            ],
            fade_y: vec![AlphaStop::new(0.45, 1.0), AlphaStop::new(0.95, 0.0)],
            fade_selection: FadeSelection {
                axis: FadeAxis::X,
                stop: 1,
            },
            fade_mirror: true,
            fade_presets: Vec::new(),
            show_dialog: false,
            show_message: false,
            show_palette: false,
        }
    }

    fn buttons(&mut self, ui: &mut Ui) {
        let kinds = [
            ("Primary", ButtonKind::Primary),
            ("Secondary", ButtonKind::Secondary),
            ("Quiet", ButtonKind::Quiet),
            ("Danger", ButtonKind::Danger),
        ];
        ui.horizontal(|ui| {
            for (label, kind) in kinds {
                if button(ui, &self.theme, label, kind).clicked() {
                    self.clicks += 1;
                }
            }
            ui.label(format!("{} clicks", self.clicks));
        });
        ui.horizontal(|ui| {
            for (label, kind) in kinds {
                if large_button(ui, &self.theme, Icon::Plus, label, kind).clicked() {
                    self.clicks += 1;
                }
            }
        });
        ui.add_enabled_ui(false, |ui| {
            ui.horizontal(|ui| {
                for (label, kind) in kinds {
                    button(ui, &self.theme, label, kind);
                }
                ui.label("Disabled");
            });
        });
    }

    fn icon_buttons(&mut self, ui: &mut Ui) {
        let tools = [
            (Icon::MousePointer2, "Move", "V"),
            (Icon::Frame, "Frame", "F"),
            (Icon::Square, "Rectangle", "R"),
            (Icon::Type, "Text", "T"),
        ];
        ui.horizontal(|ui| {
            for (icon, name, shortcut) in tools {
                let selected = self.tool == name;
                let response = icon_button(ui, &self.theme, icon, name, Some(shortcut), selected);
                if response.clicked() {
                    self.tool = name;
                }
            }
            ui.add_enabled_ui(false, |ui| {
                icon_button(ui, &self.theme, Icon::Trash2, "Delete", None, false);
            });
        });
    }

    fn text_fields(&mut self, ui: &mut Ui) {
        ui.set_max_width(FIELD_WIDTH);
        let error = self.text.is_empty().then_some("Enter a name");
        text_field(ui, &self.theme, "Name", &mut self.text, error);
        ui.label(format!("Value: {}", self.text));
        live_field(ui, &self.theme, "Live", &mut self.text);
        ui.allocate_ui(vec2(ui.available_width(), 72.0), |ui| {
            text_area(ui, &self.theme, "Long text", &mut self.text);
        });

        text_field(
            ui,
            &self.theme,
            "Error",
            &mut String::new(),
            Some("Enter a name"),
        );
        ui.add_enabled_ui(false, |ui| {
            text_field(
                ui,
                &self.theme,
                "Disabled",
                &mut "Disabled".to_owned(),
                None,
            );
        });
    }

    fn number_fields(&mut self, ui: &mut Ui) {
        ui.set_max_width(FIELD_WIDTH);
        let edit = number_field(ui, &self.theme, "W", Some(self.shown_width), "px");
        self.shown_width = self.width;
        if let Some(edit) = edit {
            self.shown_width = edit.change.apply(self.width, &(0.0..=1000.0));
            if edit.done {
                self.width = self.shown_width;
                self.commits += 1;
            }
        }
        ui.label(format!("Value: {}, {} commits", self.width, self.commits));
        number_field(ui, &self.theme, "Mixed values", None, "");
        ui.add_enabled_ui(false, |ui| {
            number_field(ui, &self.theme, "H", Some(200.0), "");
        });
    }

    fn choices(&mut self, ui: &mut Ui) {
        ui.set_max_width(FIELD_WIDTH);
        let blends = [
            (Blend::Normal, "Normal"),
            (Blend::Multiply, "Multiply"),
            (Blend::Screen, "Screen"),
        ];
        let aligns = [
            (Align::Left, "Left"),
            (Align::Center, "Center"),
            (Align::Right, "Right"),
        ];
        dropdown(ui, &self.theme, "Blend", &mut self.blend, &blends);
        segmented_control(ui, &self.theme, &mut self.align, &aligns);
        dropdown(ui, &self.theme, "Mixed", &mut None, &blends);
        segmented_control(ui, &self.theme, &mut None, &aligns);
        ui.add_enabled_ui(false, |ui| {
            dropdown(ui, &self.theme, "Disabled", &mut self.blend, &blends);
            segmented_control(ui, &self.theme, &mut self.align, &aligns);
        });
        let current = Some(self.country);
        let label = COUNTRIES[self.country];
        let draw = |ui: &mut Ui, area: egui::Rect, index: usize| {
            ui.put(
                area,
                egui::Label::new(COUNTRIES[index]).halign(egui::Align::Min),
            );
        };
        let theme = &self.theme;
        let chosen = search_dropdown(ui, theme, "Country", label, &COUNTRIES, current, draw);
        self.country = chosen.unwrap_or(self.country);
    }

    fn nine_places(&mut self, ui: &mut Ui) {
        ui.set_max_width(FIELD_WIDTH / 2.0);
        nine_places(ui, &self.theme, 64.0, &mut self.place);
        // Widgets with equal names need something that tells them apart.
        ui.push_id("mixed", |ui| nine_places(ui, &self.theme, 64.0, &mut None));
    }

    fn named_values(&mut self, ui: &mut Ui) {
        ui.set_max_width(FIELD_WIDTH);
        let rows = [
            ("surface/card", Some(self.color), ""),
            ("space/medium", None, "16"),
        ];
        for (name, color, value) in rows {
            let row = ValueRow {
                name,
                color,
                value,
                selected: color.is_some(),
            };
            value_row(ui, &self.theme, &row);
        }
        chip(ui, &self.theme, "Gap", "space/medium", ChipKind::Variable);
    }

    fn menu(&mut self, ui: &mut Ui) {
        let item = |action, label, shortcut| MenuItem {
            action,
            label,
            shortcut,
            enabled: true,
        };
        let items = [
            MenuItem {
                enabled: self.clicks > 0,
                ..item(0, "Reset the clicks", "Ctrl+0")
            },
            item(self.clicks + 1, "Add a click", ""),
        ];
        let label = format!("{} clicks", self.clicks);
        if let Some(clicks) = menu_button(ui, &self.theme, "Clicks", &label, &items) {
            self.clicks = clicks;
        }
    }

    fn checks(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            checkbox(ui, &self.theme, "Clip content", &mut self.checked);
            checkbox(ui, &self.theme, "Off", &mut Some(false));
            checkbox(ui, &self.theme, "Mixed", &mut None);
            ui.add_enabled_ui(false, |ui| {
                checkbox(ui, &self.theme, "Disabled", &mut Some(true));
            });
        });
        ui.horizontal(|ui| {
            toggle(ui, &self.theme, "Snapping", &mut self.enabled);
            toggle(ui, &self.theme, "Off", &mut Some(false));
            toggle(ui, &self.theme, "Mixed", &mut None);
            ui.add_enabled_ui(false, |ui| {
                toggle(ui, &self.theme, "Disabled", &mut Some(true));
            });
        });
    }

    fn dialogs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.show_dialog |=
                button(ui, &self.theme, "Show dialog", ButtonKind::Secondary).clicked();
            self.show_message |=
                button(ui, &self.theme, "Show message", ButtonKind::Secondary).clicked();
            self.show_palette |=
                button(ui, &self.theme, "Show palette", ButtonKind::Secondary).clicked();
        });
        let choices = [
            ((), "Save", ButtonKind::Primary),
            ((), "Discard", ButtonKind::Danger),
            ((), "Cancel", ButtonKind::Secondary),
        ];
        let text = "If you do not save, your changes since the last save are lost.";
        if self.show_dialog
            && dialog(ui.ctx(), &self.theme, "Save your changes?", text, &choices).is_some()
        {
            self.show_dialog = false;
        }
        if self.show_message {
            let text = "The file could not be saved. The disk is full.";
            let result = message(
                ui.ctx(),
                &self.theme,
                MessageKind::Problem,
                text,
                Some("Save as"),
            );
            self.show_message = result == MessageResult::Open;
        }
        if self.show_palette {
            let items = COUNTRIES.map(|label| MenuItem {
                action: (),
                label,
                shortcut: "",
                enabled: true,
            });
            // A real palette would sort by how well each item matches.
            let find = |query: &str| {
                let is_match = |index: &usize| COUNTRIES[*index].contains(query);
                (0..COUNTRIES.len()).filter(is_match).collect()
            };
            let (hint, empty) = ("Search countries", "No matching country");
            let result = palette(ui.ctx(), &self.theme, hint, empty, &items, find);
            self.show_palette = result == PaletteResult::Open;
        }
    }

    fn colors(&mut self, ui: &mut Ui) {
        let used = [[0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 0.5]];
        ui.horizontal(|ui| {
            if let Some(edit) = color_button(ui, &self.theme, "Color", Some(self.color), &used) {
                self.color = edit.color;
            }
            color_button(ui, &self.theme, "Mixed colors", None, &used);
            let named = [("Orange", used[0]), ("Other", used[1])];
            if let Some(color) = color_swatches(ui, &self.theme, &named, Some(self.color)) {
                self.color = color;
            }
        });
        gradient_bar(ui, &self.theme, &mut self.stops, &mut self.selected_stop);
    }

    fn mask_fade(&mut self, ui: &mut Ui) {
        let preset_items: Vec<FadePresetItem<'_>> = self
            .fade_presets
            .iter()
            .map(|(name, x, y)| FadePresetItem { name, x, y })
            .collect();
        let (x_preview, y_preview) = (self.fade_x.clone(), self.fade_y.clone());
        let mut action = None;
        ui.horizontal(|ui| {
            fade_button(
                ui,
                &self.theme,
                "Mask fade",
                &x_preview,
                &y_preview,
                |ui, _| {
                    let edit = fade_editor(
                        ui,
                        &self.theme,
                        &mut self.fade_x,
                        &mut self.fade_y,
                        &mut self.fade_selection,
                        &mut self.fade_mirror,
                        draftnook_ui::FadeOptions {
                            presets: &preset_items,
                            popup: true,
                            ..Default::default()
                        },
                    );
                    action = edit.preset;
                    edit.changed
                },
            );
            ui.weak("Click swatch for popover, or edit directly below:");
        });
        ui.add_space(space::S);
        let edit = ui
            .push_id("inline_fade_editor", |ui| {
                fade_editor(
                    ui,
                    &self.theme,
                    &mut self.fade_x,
                    &mut self.fade_y,
                    &mut self.fade_selection,
                    &mut self.fade_mirror,
                    draftnook_ui::FadeOptions {
                        presets: &preset_items,
                        ..Default::default()
                    },
                )
            })
            .inner;
        if let Some(preset_action) = action.or(edit.preset) {
            match preset_action {
                FadePresetAction::Save { name } => {
                    self.fade_presets
                        .push((name, self.fade_x.clone(), self.fade_y.clone()));
                }
                FadePresetAction::Delete(index) if index < self.fade_presets.len() => {
                    self.fade_presets.remove(index);
                }
                FadePresetAction::Delete(_) => {}
            }
        }
    }

    fn cards(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (name, selected) in [("Card", false), ("Selected card", true)] {
                let content = Card {
                    name,
                    detail: "2 hours ago",
                    picture: None,
                    icon: Icon::File,
                    selected,
                    star: Some(selected),
                };
                card(ui, &self.theme, FIELD_WIDTH / 2.0, &content);
            }
        });
        for (name, selected) in [("Row", false), ("Selected row", true)] {
            table_row(ui, &self.theme, name, &[("13 KB", 60.0)], selected);
        }
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let aligns = [
            (Align::Left, "Left"),
            (Align::Center, "Center"),
            (Align::Right, "Right"),
        ];
        tabs(ui, &self.theme, &mut self.tab, &aligns);
    }
}

impl eframe::App for GalleryApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading("Widget gallery");
                let hint = "Use the mouse, or Tab, Space, Enter and the arrow keys.";
                ui.weak(hint);
                let mut is_light = Some(!self.theme.is_dark);
                if toggle(ui, &self.theme, "Light theme", &mut is_light) {
                    self.theme = match self.theme.is_dark {
                        true => tokens::LIGHT,
                        false => tokens::DARK,
                    };
                    draftnook_ui::apply_theme(ui.ctx(), &self.theme);
                }

                section(ui, "Button", |ui| self.buttons(ui));
                section(ui, "Icon button", |ui| self.icon_buttons(ui));
                section(ui, "Text field", |ui| self.text_fields(ui));
                section(ui, "Number field", |ui| self.number_fields(ui));
                section(ui, "Dropdown and segmented control", |ui| self.choices(ui));
                section(ui, "Nine places", |ui| self.nine_places(ui));
                section(ui, "Pins", |ui| {
                    ui.set_max_width(FIELD_WIDTH / 2.0);
                    pins(ui, &self.theme, 64.0, &mut self.sides);
                });
                section(ui, "Menu", |ui| self.menu(ui));
                section(ui, "Checkbox and toggle", |ui| self.checks(ui));
                section(ui, "Color picker", |ui| self.colors(ui));
                section(ui, "Mask fade editor", |ui| self.mask_fade(ui));
                section(ui, "Named values", |ui| self.named_values(ui));
                section(ui, "Tabs", |ui| self.tabs(ui));
                section(ui, "Card and table row", |ui| self.cards(ui));
                section(ui, "Dialog and message", |ui| self.dialogs(ui));
                ui.add_space(space::L);
            });
        });
    }
}

fn section(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.add_space(space::L);
    ui.separator();
    ui.label(RichText::new(title).font(fonts::semibold(fonts::size::TITLE)));
    ui.push_id(title, |ui| content(ui));
}
