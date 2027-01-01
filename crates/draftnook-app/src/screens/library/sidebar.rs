//! The folders on the left of the library.

use std::path::{Path, PathBuf};

use draftnook_library::name;
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    Icon, Theme, draw_with_font, drop_shadow, focus_ring, fonts, hover_t, icon_button, lerp_color,
    pointing, press_t, search_field, top_sheen,
};
use eframe::egui::{
    Align, Align2, Color32, Layout, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::{Action, LibraryScreen, Place, Request};
use crate::google_drive::GoogleDrive;

const NAV_ROW_HEIGHT: f32 = 34.0;
const BRAND_BADGE: f32 = 28.0;

struct NavRowResponse {
    response: Response,
    text: Rect,
}

impl LibraryScreen {
    pub(super) fn sidebar(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        root: Option<&Path>,
        folders: &[PathBuf],
        trash_count: usize,
        drive: &GoogleDrive,
    ) -> Option<Action> {
        let mut action = None;
        brand_header(ui, theme);
        ui.add_space(space::M);
        search_field(ui, theme, "Search designs", &mut self.search);
        ui.add_space(space::S);
        ui.spacing_mut().item_spacing.y = space::XXS;

        if let Some(root) = root {
            let all = self.place_row(ui, theme, "All designs", Icon::Files, Place::All, None);
            if all.response.clicked() {
                action = Some(Action::Show(Place::All));
            }
            let area = all.response.rect;
            action = action.or(self.drop_target(ui, theme, area, root));
            for (name, icon, place) in [
                ("Recent", Icon::Clock, Place::Recent),
                ("Starred", Icon::Star, Place::Starred),
            ] {
                let row = self.place_row(ui, theme, name, icon, place.clone(), None);
                if row.response.clicked() {
                    action = Some(Action::Show(place));
                }
            }
        }

        let drive_dot = if drive.is_connected() {
            Some(theme.status_success)
        } else if drive.is_connecting() {
            Some(theme.accent_line)
        } else {
            None
        };
        let cloud = self.place_row(
            ui,
            theme,
            "Google Drive",
            Icon::Cloud,
            Place::GoogleDrive,
            drive_dot,
        );
        if cloud.response.clicked() {
            action = Some(Action::Show(Place::GoogleDrive));
        }

        if root.is_some() {
            let badge = (trash_count > 0).then(|| trash_count.to_string());
            let trash = self.place_row_with_badge(
                ui,
                theme,
                "Trash",
                Icon::Trash2,
                Place::Trash,
                None,
                badge.as_deref(),
            );
            if trash.response.clicked() {
                action = Some(Action::Show(Place::Trash));
            }
            let area = trash.response.rect;
            if let Some(Action::Move(path, _)) = self.drop_target(ui, theme, area, Path::new("")) {
                action = Some(Action::Discard(path));
            }
        }

        ui.add_space(space::L);
        ui.horizontal(|ui| {
            ui.add_space(space::S);
            ui.label(
                RichText::new("PROJECTS")
                    .font(fonts::semibold(fonts::size::LABEL))
                    .color(theme.text_muted)
                    .extra_letter_spacing(0.7),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(root) = root {
                    if icon_button(ui, theme, Icon::Plus, "Add project", None, false).clicked() {
                        action = Some(Action::NewFolder(root.to_owned()));
                    }
                } else if icon_button(
                    ui,
                    theme,
                    Icon::FolderPlus,
                    "Choose local folder…",
                    None,
                    false,
                )
                .clicked()
                {
                    action = Some(Action::Ask(Request::ChooseFolder));
                }
            });
        });
        ui.add_space(space::XXS);

        // Reserve space for the divider, spacing, and three footer rows at the bottom.
        let bottom = 2.0 * space::S + 1.0 + 3.0 * NAV_ROW_HEIGHT + 6.0 * space::XXS + 8.0;
        let area = ScrollArea::vertical().auto_shrink(false);
        let area = area.max_height((ui.available_height() - bottom).max(0.0));
        area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = space::XXS;
            if let Some(root) = root {
                let projects = folders.iter().filter(|path| path.parent() == Some(root));
                for path in projects {
                    let place = Place::Folder(path.clone());
                    let row =
                        self.place_row(ui, theme, &name(path), Icon::Folder, place.clone(), None);
                    if self.is_renaming(path) {
                        action = action.take().or(self.rename_field(ui, theme, row.text));
                    } else if row.response.clicked() {
                        action = Some(Action::Show(place));
                    } else {
                        let area = row.response.rect;
                        let other = self.menu(ui, theme, &row.response, path, false);
                        let other = other.or_else(|| self.drop_target(ui, theme, area, path));
                        action = action.take().or(other);
                    }
                }
            } else if nav_row(
                ui,
                theme,
                "Add local folder…",
                Icon::FolderPlus,
                false,
                None,
                None,
            )
            .response
            .clicked()
            {
                action = Some(Action::Ask(Request::ChooseFolder));
            }
        });

        ui.add_space(space::S);
        let (sep, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment(
            [sep.left_center(), sep.right_center()],
            Stroke::new(1.0, theme.border_subtle),
        );
        ui.add_space(space::S);

        let (icon, name) = crate::menus::theme_button(theme);
        if nav_row(ui, theme, name, icon, false, None, None)
            .response
            .clicked()
        {
            action = Some(Action::Ask(Request::ToggleTheme));
        }
        let about = nav_row(ui, theme, "About", Icon::Info, false, None, None);
        if about
            .response
            .on_hover_text(concat!("DraftNook v", env!("CARGO_PKG_VERSION")))
            .clicked()
        {
            action = Some(Action::Ask(Request::About));
        }
        let settings = nav_row(
            ui,
            theme,
            "Settings",
            Icon::SlidersHorizontal,
            false,
            None,
            None,
        );
        if settings.response.on_hover_text("Ctrl+,").clicked() {
            action = Some(Action::Ask(Request::Settings));
        }
        action
    }

    fn place_row(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        name: &str,
        icon: Icon,
        place: Place,
        dot: Option<Color32>,
    ) -> NavRowResponse {
        self.place_row_with_badge(ui, theme, name, icon, place, dot, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn place_row_with_badge(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        name: &str,
        icon: Icon,
        place: Place,
        dot: Option<Color32>,
        badge: Option<&str>,
    ) -> NavRowResponse {
        let selected = match (&self.place, &place) {
            (Place::Folder(shown), Place::Folder(folder)) => shown.starts_with(folder),
            (shown, place) => shown == place,
        };
        nav_row(ui, theme, name, icon, selected, dot, badge)
    }
}

fn brand_header(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), height::LARGE_BUTTON),
        Sense::hover(),
    );
    let badge = Rect::from_min_size(
        pos2(rect.left() + space::XS, rect.center().y - BRAND_BADGE / 2.0),
        vec2(BRAND_BADGE, BRAND_BADGE),
    );
    drop_shadow(
        ui,
        badge,
        radius::CONTROL,
        2,
        8,
        theme.accent.gamma_multiply(0.28),
    );
    ui.painter()
        .rect_filled(badge, radius::CONTROL, theme.accent);
    top_sheen(ui, badge, radius::CONTROL, 0.35);
    ui.painter().text(
        badge.center(),
        Align2::CENTER_CENTER,
        char::from(Icon::Frame),
        fonts::icon_font(16.0),
        theme.text_on_accent,
    );
    ui.painter().text(
        pos2(badge.right() + space::S + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        "DraftNook",
        fonts::semibold(fonts::size::TITLE),
        theme.text_primary,
    );
}

fn nav_row(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    icon: Icon,
    selected: bool,
    status_dot: Option<Color32>,
    badge: Option<&str>,
) -> NavRowResponse {
    ui.push_id(label, |ui| {
        let size = vec2(ui.available_width(), NAV_ROW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, selected, label));

        let hover = hover_t(ui, &response);
        let press = press_t(ui, &response);
        let active = ui
            .ctx()
            .animate_bool_responsive(response.id.with("selected"), selected);

        let base_fill = if selected {
            lerp_color(theme.surface_selected, theme.border_subtle, 0.25 * press)
        } else {
            let hovered = lerp_color(Color32::TRANSPARENT, theme.surface_field, hover);
            lerp_color(hovered, theme.border_subtle, press)
        };
        let outline = if selected {
            theme.border_subtle
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect(
            rect,
            radius::CONTROL,
            base_fill,
            Stroke::new(1.0, outline),
            StrokeKind::Inside,
        );
        if active > 0.01 {
            let half = ((rect.height() - 12.0) * active) / 2.0;
            let bar = Rect::from_min_max(
                pos2(rect.left() + 2.0, rect.center().y - half),
                pos2(rect.left() + 5.0, rect.center().y + half),
            );
            ui.painter()
                .rect_filled(bar, 1.5, theme.accent_line.gamma_multiply(active));
        }
        focus_ring(ui, theme, rect.shrink(2.0), &response);

        let icon_center = pos2(
            rect.left() + space::M + fonts::size::ICON / 2.0,
            rect.center().y,
        );
        let icon_color = if selected {
            theme.accent_line
        } else {
            lerp_color(theme.text_muted, theme.text_primary, hover.max(press))
        };
        ui.painter().text(
            icon_center,
            Align2::CENTER_CENTER,
            char::from(icon),
            fonts::icon_font(fonts::size::ICON),
            icon_color,
        );

        let badge_width = badge.map_or(0.0, |text| {
            let galley = ui.painter().layout_no_wrap(
                text.to_owned(),
                fonts::medium(fonts::size::LABEL),
                theme.text_muted,
            );
            (galley.size().x + 12.0).max(20.0) + space::S
        });
        let right_pad = if badge.is_some() {
            badge_width + space::S
        } else if status_dot.is_some() {
            20.0
        } else {
            space::S
        };
        let text_left = rect.left() + space::M + fonts::size::ICON + space::S;
        let text_rect = Rect::from_min_max(
            pos2(text_left, rect.top()),
            pos2((rect.right() - right_pad).max(text_left), rect.bottom()),
        );
        let clean = label.replace('\n', " ");
        let font = if selected {
            fonts::semibold(fonts::size::BODY)
        } else {
            fonts::medium(fonts::size::BODY)
        };
        let text_color = if selected {
            theme.text_primary
        } else {
            lerp_color(theme.text_muted, theme.text_primary, 0.65 + 0.35 * hover)
        };
        draw_with_font(ui, text_rect, &clean, font, text_color);

        if let Some(text) = badge {
            let pill_w = badge_width - space::S;
            let pill = Rect::from_center_size(
                pos2(rect.right() - space::S - pill_w / 2.0, rect.center().y),
                vec2(pill_w, 18.0),
            );
            let pill_fill = if selected {
                theme.surface_app
            } else {
                theme.surface_field
            };
            ui.painter().rect_filled(pill, 9.0, pill_fill);
            ui.painter().text(
                pill.center(),
                Align2::CENTER_CENTER,
                text,
                fonts::medium(fonts::size::LABEL),
                if selected {
                    theme.text_primary
                } else {
                    theme.text_muted
                },
            );
        } else if let Some(dot) = status_dot {
            ui.painter()
                .circle_filled(pos2(rect.right() - space::M, rect.center().y), 3.5, dot);
        }

        NavRowResponse {
            response: pointing(ui, response),
            text: text_rect,
        }
    })
    .inner
}
