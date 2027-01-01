//! Multi-pack icon browser for the left rail (Option C).
//!
//! Renders icons lazily through egui font glyphs with virtualized rows and inserts
//! real editable vector paths (wrapped in a `size × size` frame) on click or drop.

use std::collections::HashSet;
use std::sync::OnceLock;

use draftnook_doc::Color;
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{
    Icon, Theme, color_button, dropdown, focus_ring, fonts, search_field, segmented_control,
};
use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use eframe::egui::{
    Align2, Context, CursorIcon, FontData, FontFamily, FontId, Id, Key, LayerId, Order, Pos2, Rect,
    RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, vec2,
};
use iconflow::{Pack, Size as IconSize, Style as IconStyle};

use crate::canvas::overlay;
use crate::inspector::colors::rgba;
use crate::settings::IconSet;

/// Quick icon size presets, in canvas pixels.
const ICON_SIZES: [(f64, &str); 4] = [(16.0, "16"), (20.0, "20"), (24.0, "24"), (32.0, "32")];
const DEFAULT_ICON_SIZE: f64 = 24.0;
const CELL_SIZE: f32 = 40.0;
const CELL_GAP: f32 = 5.0;
const LUCIDE_FAMILY: &str = "lucide";

/// One icon ready to be extracted as vector outlines and placed on the canvas.
#[derive(Debug, Clone)]
pub struct PlacedIcon {
    pub name: String,
    pub codepoint: char,
    pub family: &'static str,
    pub font_bytes: &'static [u8],
    pub size: f64,
    pub color: Color,
}

/// What the icon panel asks the editor to do.
pub enum Request {
    /// Persist a newly chosen default icon set to settings.
    SelectSet(IconSet),
    /// Place an icon at the canvas center (`None`) or at a screen drop point (`Some`).
    Place(PlacedIcon, Option<Pos2>),
}

struct CatalogIcon {
    name: String,
    codepoint: char,
}

struct StyleCatalog {
    label: &'static str,
    family: &'static str,
    font_bytes: &'static [u8],
    icons: Vec<CatalogIcon>,
}

struct PackCatalog {
    styles: Vec<StyleCatalog>,
}

/// Lazily populated catalogs, one slot per `IconSet::ALL` entry.
static CATALOGS: [OnceLock<PackCatalog>; 9] = [const { OnceLock::new() }; 9];

fn catalog(set: IconSet) -> &'static PackCatalog {
    let slot = match set {
        IconSet::Lucide => 0,
        IconSet::Phosphor => 1,
        IconSet::Tabler => 2,
        IconSet::FluentUi => 3,
        IconSet::Remix => 4,
        IconSet::Bootstrap => 5,
        IconSet::Heroicons => 6,
        IconSet::Octicons => 7,
        IconSet::Devicon => 8,
    };
    CATALOGS[slot].get_or_init(|| build_catalog(set))
}

fn build_catalog(set: IconSet) -> PackCatalog {
    match set {
        IconSet::Lucide => build_lucide_catalog(),
        IconSet::Phosphor => build_iconflow_catalog(
            Pack::Phosphor,
            &[
                ("Regular", IconStyle::Regular, IconSize::Regular),
                ("Filled", IconStyle::Filled, IconSize::Regular),
                ("Bold", IconStyle::Bold, IconSize::Regular),
                ("Light", IconStyle::Light, IconSize::Regular),
            ],
        ),
        IconSet::Tabler => build_iconflow_catalog(
            Pack::Tabler,
            &[
                ("Outline", IconStyle::Regular, IconSize::Regular),
                ("Filled", IconStyle::Filled, IconSize::Regular),
            ],
        ),
        IconSet::FluentUi => build_iconflow_catalog(
            Pack::FluentUi,
            &[
                ("Regular", IconStyle::Regular, IconSize::Custom(24)),
                ("Filled", IconStyle::Filled, IconSize::Custom(24)),
            ],
        ),
        IconSet::Remix => build_iconflow_catalog(
            Pack::Remixicon,
            &[
                ("Outline", IconStyle::Outline, IconSize::Regular),
                ("Filled", IconStyle::Filled, IconSize::Regular),
            ],
        ),
        IconSet::Bootstrap => build_iconflow_catalog(
            Pack::Bootstrap,
            &[
                ("Outline", IconStyle::Regular, IconSize::Regular),
                ("Filled", IconStyle::Filled, IconSize::Regular),
            ],
        ),
        IconSet::Heroicons => build_iconflow_catalog(
            Pack::Heroicons,
            &[
                ("Outline", IconStyle::Outline, IconSize::Regular),
                ("Solid", IconStyle::Filled, IconSize::Regular),
            ],
        ),
        IconSet::Octicons => build_iconflow_catalog(
            Pack::Octicons,
            &[("Regular", IconStyle::Regular, IconSize::Regular)],
        ),
        IconSet::Devicon => build_iconflow_catalog(
            Pack::Devicon,
            &[("Regular", IconStyle::Regular, IconSize::Regular)],
        ),
    }
}

fn build_lucide_catalog() -> PackCatalog {
    let mut icons: Vec<CatalogIcon> = ('\u{E000}'..='\u{F8FF}')
        .filter_map(|ch| {
            Icon::try_from(ch).ok().map(|icon| CatalogIcon {
                name: icon.to_string(),
                codepoint: char::from(icon),
            })
        })
        .collect();
    icons.sort_by(|a, b| a.name.cmp(&b.name));
    PackCatalog {
        styles: vec![StyleCatalog {
            label: "Outline",
            family: LUCIDE_FAMILY,
            font_bytes: fonts::ICON_FONT,
            icons,
        }],
    }
}

fn build_iconflow_catalog(
    pack: Pack,
    specs: &[(&'static str, IconStyle, IconSize)],
) -> PackCatalog {
    let names = iconflow::list(pack);
    let fonts = iconflow::fonts();
    let mut styles = Vec::new();
    for &(label, style, size) in specs {
        let resolved = iconflow::resolve_all(pack, style, size);
        let mut family = None;
        let mut icons = Vec::new();
        for (name, result) in names.iter().zip(resolved) {
            if let Ok(icon_ref) = result
                && let Some(codepoint) = char::from_u32(icon_ref.codepoint)
            {
                family.get_or_insert(icon_ref.family);
                icons.push(CatalogIcon {
                    name: (*name).to_owned(),
                    codepoint,
                });
            }
        }
        let Some(family) = family else {
            continue;
        };
        let Some(asset) = fonts.iter().find(|asset| asset.family == family) else {
            continue;
        };
        if !icons.is_empty() {
            styles.push(StyleCatalog {
                label,
                family,
                font_bytes: asset.bytes,
                icons,
            });
        }
    }
    PackCatalog { styles }
}

/// Persistent UI state for the left-rail Icons panel.
pub struct IconsPanel {
    filter: String,
    style_index: usize,
    last_set: Option<IconSet>,
    size: f64,
    color: Color,
    dragged: Option<PlacedIcon>,
    loaded_fonts: HashSet<&'static str>,
}

impl Default for IconsPanel {
    fn default() -> Self {
        Self {
            filter: String::new(),
            style_index: 0,
            last_set: None,
            size: DEFAULT_ICON_SIZE,
            color: Color::hex(0x1C1C1C),
            dragged: None,
            loaded_fonts: HashSet::from([LUCIDE_FAMILY]),
        }
    }
}

impl IconsPanel {
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, active_set: IconSet) -> Option<Request> {
        if self.last_set != Some(active_set) {
            self.last_set = Some(active_set);
            self.style_index = 0;
        }

        let pack = catalog(active_set);
        let style_count = pack.styles.len();
        if style_count == 0 {
            ui.weak("No icons available in this set.");
            return None;
        }
        self.style_index = self.style_index.min(style_count - 1);
        let style = &pack.styles[self.style_index];
        self.ensure_font_loaded(ui.ctx(), style.family, style.font_bytes);

        let mut request = None;

        // Pack selector — changing immediately persists as the computer's default.
        let mut chosen_set = Some(active_set);
        let set_options: Vec<_> = IconSet::ALL
            .into_iter()
            .map(|set| (set, set.name()))
            .collect();
        if dropdown(ui, theme, "Icon set", &mut chosen_set, &set_options)
            && let Some(next_set) = chosen_set
            && next_set != active_set
        {
            self.style_index = 0;
            request = Some(Request::SelectSet(next_set));
        }

        if style_count > 1 {
            ui.add_space(space::XS);
            let mut chosen_style = Some(self.style_index);
            let style_options: Vec<_> = pack
                .styles
                .iter()
                .enumerate()
                .map(|(index, entry)| (index, entry.label))
                .collect();
            if segmented_control(ui, theme, &mut chosen_style, &style_options) {
                self.style_index = chosen_style.unwrap_or(0);
            }
        }

        ui.add_space(space::XS);
        let style = &pack.styles[self.style_index];
        self.ensure_font_loaded(ui.ctx(), style.family, style.font_bytes);

        let placeholder = format!("Search {} icons…", style.icons.len());
        search_field(ui, theme, &placeholder, &mut self.filter);

        ui.add_space(space::XS);
        ui.horizontal(|ui| {
            let mut chosen_size = Some(self.size);
            if segmented_control(ui, theme, &mut chosen_size, &ICON_SIZES) {
                self.size = chosen_size.unwrap_or(DEFAULT_ICON_SIZE);
            }
            ui.add_space(space::XS);
            let current = rgba(self.color);
            if let Some(edit) = color_button(ui, theme, "Icon color", Some(current), &[]) {
                self.color = Color::new(edit.color);
            }
        });

        let filtered = filter_icons(&style.icons, &self.filter);

        ui.add_space(space::XS);
        ui.horizontal(|ui| {
            let count = if self.filter.trim().is_empty() {
                format!("{} icons", style.icons.len())
            } else {
                format!("{} of {}", filtered.len(), style.icons.len())
            };
            ui.label(
                RichText::new(count)
                    .font(fonts::regular(fonts::size::LABEL))
                    .color(theme.text_muted),
            );
        });
        ui.add_space(space::XXS);

        let mut hovered_name: Option<&str> = None;
        let footer_height = 24.0;
        let grid_height = (ui.available_height() - footer_height).max(60.0);

        if filtered.is_empty() {
            ui.allocate_ui(vec2(ui.available_width(), grid_height), |ui| {
                ui.weak("No matching icons");
            });
        } else {
            let available_w = (ui.available_width() - 10.0).max(CELL_SIZE);
            let columns = ((available_w + CELL_GAP) / (CELL_SIZE + CELL_GAP))
                .floor()
                .max(1.0) as usize;
            let total_rows = filtered.len().div_ceil(columns);
            let row_height = CELL_SIZE + CELL_GAP;
            let glyph_font = FontId::new(20.0, FontFamily::Name(style.family.into()));

            ScrollArea::vertical()
                .id_salt(("icons_grid", active_set, self.style_index))
                .max_height(grid_height)
                .auto_shrink([false, false])
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    ui.spacing_mut().item_spacing = vec2(CELL_GAP, CELL_GAP);
                    for row in row_range {
                        let start = row * columns;
                        let end = (start + columns).min(filtered.len());
                        ui.horizontal(|ui| {
                            for &index in &filtered[start..end] {
                                let entry = &style.icons[index];
                                let (rect, response) = ui.allocate_exact_size(
                                    vec2(CELL_SIZE, CELL_SIZE),
                                    Sense::click_and_drag(),
                                );
                                response.widget_info(|| {
                                    WidgetInfo::labeled(Role::Button, true, &entry.name)
                                });
                                focus_ring(ui, theme, rect, &response);
                                let is_hot = response.hovered() || response.has_focus();
                                let fill = if is_hot {
                                    theme.surface_field
                                } else {
                                    theme.surface_panel
                                };
                                let border = if is_hot {
                                    theme.accent_line
                                } else {
                                    theme.border_subtle
                                };
                                ui.painter().rect(
                                    rect,
                                    radius::CONTROL,
                                    fill,
                                    Stroke::new(1.0, border),
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    entry.codepoint,
                                    glyph_font.clone(),
                                    if is_hot {
                                        theme.text_primary
                                    } else {
                                        theme.text_primary.gamma_multiply(0.85)
                                    },
                                );
                                if is_hot {
                                    hovered_name = Some(&entry.name);
                                }
                                let make_placed = || PlacedIcon {
                                    name: entry.name.clone(),
                                    codepoint: entry.codepoint,
                                    family: style.family,
                                    font_bytes: style.font_bytes,
                                    size: self.size,
                                    color: self.color,
                                };
                                if response.drag_started() {
                                    self.dragged = Some(make_placed());
                                } else if response.clicked()
                                    || (response.has_focus()
                                        && ui.input(|input| input.key_pressed(Key::Enter)))
                                {
                                    request = Some(Request::Place(make_placed(), None));
                                }
                                response.on_hover_text(&entry.name);
                            }
                        });
                    }
                });
        }

        // Footer caption: shows hovered icon name or default hint.
        ui.add_space(space::XXS);
        let footer = match hovered_name {
            Some(name) => format!("{name} · Click or drag"),
            None => format!("{} · Saved as default", active_set.name()),
        };
        ui.label(
            RichText::new(footer)
                .font(fonts::regular(fonts::size::LABEL))
                .color(theme.text_muted),
        );

        self.drag(ui, theme).or(request)
    }

    fn ensure_font_loaded(&mut self, ctx: &Context, family: &'static str, bytes: &'static [u8]) {
        if !self.loaded_fonts.insert(family) {
            return;
        }
        ctx.add_font(FontInsert::new(
            family,
            FontData::from_static(bytes),
            vec![InsertFontFamily {
                family: FontFamily::Name(family.into()),
                priority: FontPriority::Highest,
            }],
        ));
    }

    /// Shows the dragged icon glyph under the pointer until release.
    fn drag(&mut self, ui: &Ui, theme: &Theme) -> Option<Request> {
        let icon = self.dragged.as_ref()?;
        let (pointer, is_down, is_cancelled) = ui.input(|input| {
            let pointer = &input.pointer;
            let is_cancelled = input.key_pressed(Key::Escape);
            (pointer.latest_pos(), pointer.primary_down(), is_cancelled)
        });
        if is_cancelled || !is_down {
            let placed = self.dragged.take()?;
            return (!is_cancelled).then_some(Request::Place(placed, Some(pointer?)));
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let at = pointer?;
        let layer = LayerId::new(Order::Tooltip, Id::unique("dragged icon"));
        let box_size = (icon.size as f32).clamp(24.0, 48.0) + 12.0;
        let area = Rect::from_center_size(at, vec2(box_size, box_size));
        let painter = ui.ctx().layer_painter(layer);
        painter.rect(
            area,
            radius::CONTROL,
            theme.surface_panel.gamma_multiply(0.92),
            Stroke::new(1.0, theme.accent_line),
            StrokeKind::Inside,
        );
        painter.text(
            area.center(),
            Align2::CENTER_CENTER,
            icon.codepoint,
            FontId::new(
                (icon.size as f32).clamp(16.0, 40.0),
                FontFamily::Name(icon.family.into()),
            ),
            overlay::color32(icon.color),
        );
        None
    }
}

fn filter_icons(icons: &[CatalogIcon], query: &str) -> Vec<usize> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return (0..icons.len()).collect();
    }
    icons
        .iter()
        .enumerate()
        .filter_map(|(index, icon)| {
            let name = icon.name.to_lowercase();
            tokens
                .iter()
                .all(|token| name.contains(token.as_str()))
                .then_some(index)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_set_loads_and_extracts_valid_vector_paths() {
        for set in IconSet::ALL {
            let pack = catalog(set);
            assert!(!pack.styles.is_empty(), "{set:?} has no styles");
            for style in &pack.styles {
                assert!(
                    style.icons.len() >= 100,
                    "{set:?}/{} expected >= 100 icons, got {}",
                    style.label,
                    style.icons.len()
                );
                // Verify sample glyphs extract cleanly as non-empty BezPath outlines.
                let checked = style.icons.iter().take(5).all(|entry| {
                    draftnook_text::icon(style.font_bytes, entry.codepoint)
                        .is_some_and(|path| !path.elements().is_empty())
                });
                assert!(
                    checked,
                    "{set:?}/{} failed BezPath extraction on sample icons",
                    style.label
                );
            }
        }
    }

    #[test]
    fn multi_token_search_matches_icon_names() {
        let lucide = catalog(IconSet::Lucide);
        let icons = &lucide.styles[0].icons;
        let matches = filter_icons(icons, "arrow up");
        assert!(!matches.is_empty());
        assert!(
            matches
                .iter()
                .all(|&index| icons[index].name.contains("arrow")
                    && icons[index].name.contains("up"))
        );
    }
}
