//! Multi-document tab state and Figma-style top tab bar with a pinned Home button.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use draftnook_doc::{Document, DocumentKind};
use draftnook_editor::{Command, Editor};
use draftnook_scene::Scene;
use draftnook_ui::tokens::{height, radius, space};
use draftnook_ui::{
    Icon, MenuItem, Theme, context_menu, focus_ring, fonts, hover_t, large_icon_button, lerp_color,
    main_menu, pointing, press_t,
};
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{
    Align, Color32, CornerRadius, Event, Frame, Key, Layout, Margin, Panel, Rect, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use super::EditorApp;
use super::files::{CurrentFile, Next, Question};
use crate::dialogs::missing_fonts::MissingFonts;
use crate::menus;
use crate::panels::layers::LayerTree;
use crate::panels::pages::PageList;
use crate::panels::slides::SlideList;
use crate::previews::Previews;
use crate::saver::{Target, Timer};
use crate::screens::library::{REVEAL_LABEL, reveal};
use crate::screens::variables::VariablesScreen;
use crate::shortcuts;

pub(super) type TabId = u64;

pub(super) const TAB_BAR_HEIGHT: f32 = 44.0;
const MENU_BUTTON_WIDTH: f32 = height::TOOLBAR_CONTROL;
const MENU_DIVIDER_WIDTH: f32 = 2.0;
const HOME_TAB_WIDTH: f32 = 98.0;
const MIN_TAB_WIDTH: f32 = 164.0;
const MAX_TAB_WIDTH: f32 = 260.0;
const TAB_GAP: f32 = 6.0;
const TAB_PAD_X: f32 = 14.0;
const ICON_TEXT_GAP: f32 = 9.0;
const PLUS_BUTTON_SIZE: f32 = 30.0;
const CLOSE_BUTTON_SIZE: f32 = 22.0;
const TAB_TOP_INSET: f32 = 6.0;
const ACTIVE_ACCENT_HEIGHT: f32 = 2.0;

/// Per-document state kept while a tab is in the background.
pub(super) struct ParkedTab {
    pub editor: Editor,
    pub file: CurrentFile,
    pub save_timer: Timer,
    pub page_list: PageList,
    pub layer_tree: LayerTree,
    pub slide_list: SlideList,
    pub shows_layers: bool,
    pub variables: Option<VariablesScreen>,
    pub outlines: Option<(Arc<Scene>, f64, Arc<Scene>)>,
    pub missing_fonts: Option<MissingFonts>,
    pub fonts_checked: bool,
    pub previews: Previews,
}

/// What a tab is currently displaying.
pub(super) enum TabContent {
    /// A browser-style "New Tab" displaying the Home / Library screen inside this tab.
    Home,
    /// Currently mounted directly in `EditorApp`'s `editor` / `file` fields.
    Mounted,
    /// Parked while another tab (or the pinned Home view) is active.
    Parked(Box<ParkedTab>),
}

/// One open tab in the top tab strip.
pub(super) struct TabSlot {
    pub id: TabId,
    pub content: TabContent,
}

struct TabMeta {
    id: TabId,
    name: String,
    path: Option<PathBuf>,
    /// `None` for a Home tab.
    kind: Option<DocumentKind>,
    is_dirty: bool,
    is_active: bool,
}

#[derive(Clone, Copy)]
enum TabMenuChoice {
    Close,
    CloseOthers,
    CloseAll,
    Reveal,
}

#[derive(Clone, Copy)]
enum PlusMenuChoice {
    NewHomeTab,
    NewDesign,
    NewBoard,
    NewDeck,
    OpenFile,
}

enum TabAction {
    PinnedHome,
    NewHomeTab,
    Activate(TabId),
    Close(TabId),
    CloseOthers(TabId),
    CloseAll,
    Reveal(PathBuf),
    Command(Command),
}

impl EditorApp {
    /// Registers the currently mounted document as Tab 1 if no tabs exist yet (e.g. CLI modes).
    pub(super) fn ensure_active_tab(&mut self) {
        if self.active_tab.is_none() && self.tabs.is_empty() {
            let id = self.allocate_tab_id();
            self.tabs.push(TabSlot {
                id,
                content: TabContent::Mounted,
            });
            self.active_tab = Some(id);
        }
    }

    /// Whether a real design document is currently mounted in `EditorApp`'s active fields.
    pub(super) fn has_mounted_tab(&self) -> bool {
        self.active_tab.is_some_and(|id| {
            self.tabs
                .iter()
                .any(|slot| slot.id == id && matches!(slot.content, TabContent::Mounted))
        })
    }

    fn active_is_home_tab(&self) -> bool {
        self.active_tab.is_some_and(|id| {
            self.tabs
                .iter()
                .any(|slot| slot.id == id && matches!(slot.content, TabContent::Home))
        })
    }

    fn allocate_tab_id(&mut self) -> TabId {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        id
    }

    /// Finds an already-open design tab for `path` (matching canonicalized paths when possible).
    pub(super) fn find_tab_by_path(&self, path: &Path) -> Option<TabId> {
        let wanted = std::fs::canonicalize(path).ok();
        for slot in &self.tabs {
            let Some(slot_path) = self.slot_path(slot) else {
                continue;
            };
            if slot_path == path {
                return Some(slot.id);
            }
            if let Some(wanted) = &wanted
                && std::fs::canonicalize(slot_path).ok().as_ref() == Some(wanted)
            {
                return Some(slot.id);
            }
        }
        None
    }

    /// Opens a fresh browser-style tab displaying the Home screen.
    pub(super) fn open_home_tab(&mut self) -> TabId {
        self.park_active();
        let id = self.allocate_tab_id();
        self.tabs.push(TabSlot {
            id,
            content: TabContent::Home,
        });
        self.active_tab = Some(id);
        if let Some(library) = &mut self.library {
            library.refresh();
        }
        self.in_library = true;
        id
    }

    /// Switches to the pinned Home screen on the far left while keeping all open tabs alive.
    pub(super) fn show_pinned_home(&mut self) {
        self.park_active();
        self.active_tab = None;
        if let Some(library) = &mut self.library {
            library.refresh();
            self.in_library = true;
        }
    }

    /// Opens `document` + `file` inside the active tab (browser-tab navigation), or creates
    /// a new tab when invoked from the pinned Home screen with no active tab.
    pub(super) fn open_in_current_or_new_tab(
        &mut self,
        document: Document,
        file: CurrentFile,
    ) -> TabId {
        if let Some(id) = self.active_tab
            && let Some(slot) = self.tabs.iter_mut().find(|slot| slot.id == id)
        {
            slot.content = TabContent::Mounted;
            self.mount_fresh(document, file, id);
            return id;
        }
        self.open_new_tab(document, file)
    }

    /// Opens `document` + `file` as a brand-new tab and activates it immediately.
    pub(super) fn open_new_tab(&mut self, document: Document, file: CurrentFile) -> TabId {
        self.park_active();
        let id = self.allocate_tab_id();
        self.tabs.push(TabSlot {
            id,
            content: TabContent::Mounted,
        });
        self.mount_fresh(document, file, id);
        id
    }

    /// Replaces the currently mounted tab's document (e.g. Reload after ChangedOnDisk).
    pub(super) fn replace_active_tab(&mut self, document: Document, file: CurrentFile) {
        let id = match self.active_tab {
            Some(id) => {
                if let Some(slot) = self.tabs.iter_mut().find(|slot| slot.id == id) {
                    slot.content = TabContent::Mounted;
                }
                id
            }
            None => {
                let id = self.allocate_tab_id();
                self.tabs.push(TabSlot {
                    id,
                    content: TabContent::Mounted,
                });
                id
            }
        };
        self.mount_fresh(document, file, id);
    }

    /// Focuses an existing tab for a file that is already open, removing the current tab if
    /// it was just an empty Home tab created via `+`.
    pub(super) fn focus_existing_tab(&mut self, existing: TabId) {
        if let Some(current) = self.active_tab
            && current != existing
            && self.active_is_home_tab()
            && let Some(pos) = self.tabs.iter().position(|slot| slot.id == current)
        {
            self.tabs.remove(pos);
            self.active_tab = None;
        }
        self.activate_tab(existing);
    }

    fn mount_fresh(&mut self, document: Document, file: CurrentFile, id: TabId) {
        if let Some(recovery) = &self.recovery {
            recovery.clear();
        }
        self.save_timer = Timer::default();
        self.editor = Editor::with_fonts(document, Arc::clone(&self.fonts));
        self.file = file;
        self.fonts_checked = false;
        self.missing_fonts = None;
        self.variables = None;
        self.outlines = None;
        self.previews = Previews::default();
        self.page_list = PageList::default();
        self.layer_tree = LayerTree::default();
        self.slide_list = SlideList::default();
        self.shows_layers = false;
        self.clear_transient_editor_state();
        self.active_tab = Some(id);
        self.in_library = false;
    }

    fn clear_transient_editor_state(&mut self) {
        self.deleting = None;
        self.renaming_dialog = None;
        self.simplify_dialog = None;
        self.message = None;
        self.agents.forget_changes();
        self.renaming = None;
        self.hovered_on_canvas = None;
        self.hovered_in_tree = None;
        self.select_layer_menu = None;
        self.menu_hovered = None;
        self.canvas_edit = None;
        self.dropped = None;
    }

    /// Moves the currently mounted design tab's state into its `TabSlot`.
    pub(super) fn park_active(&mut self) {
        let Some(active_id) = self.active_tab else {
            return;
        };
        let is_mounted = self
            .tabs
            .iter()
            .any(|slot| slot.id == active_id && matches!(slot.content, TabContent::Mounted));
        if !is_mounted {
            return;
        }
        // Persist edits asynchronously when leaving a saved file tab so switching is instant.
        if self.file.is_changed(&self.editor)
            && !self.file.is_changed_on_disk()
            && let Some(path) = self.file.path.clone()
        {
            self.hand_over_for(active_id, Target::File(path));
        }
        let placeholder = Editor::with_fonts(Document::new(), Arc::clone(&self.fonts));
        let parked = ParkedTab {
            editor: std::mem::replace(&mut self.editor, placeholder),
            file: std::mem::take(&mut self.file),
            save_timer: std::mem::take(&mut self.save_timer),
            page_list: std::mem::take(&mut self.page_list),
            layer_tree: std::mem::take(&mut self.layer_tree),
            slide_list: std::mem::take(&mut self.slide_list),
            shows_layers: std::mem::take(&mut self.shows_layers),
            variables: self.variables.take(),
            outlines: self.outlines.take(),
            missing_fonts: self.missing_fonts.take(),
            fonts_checked: std::mem::take(&mut self.fonts_checked),
            previews: std::mem::take(&mut self.previews),
        };
        if let Some(slot) = self.tabs.iter_mut().find(|slot| slot.id == active_id) {
            slot.content = TabContent::Parked(Box::new(parked));
        }
        self.active_tab = None;
    }

    /// Mounts a parked design tab or shows Home if `id` is a Home tab.
    fn mount_slot(&mut self, id: TabId) {
        let Some(slot) = self.tabs.iter_mut().find(|slot| slot.id == id) else {
            return;
        };
        match std::mem::replace(&mut slot.content, TabContent::Mounted) {
            TabContent::Home => {
                slot.content = TabContent::Home;
                self.active_tab = Some(id);
                if let Some(library) = &mut self.library {
                    library.refresh();
                }
                self.in_library = true;
            }
            TabContent::Mounted => {
                self.active_tab = Some(id);
                self.in_library = false;
            }
            TabContent::Parked(parked) => {
                self.editor = parked.editor;
                self.file = parked.file;
                self.save_timer = parked.save_timer;
                self.page_list = parked.page_list;
                self.layer_tree = parked.layer_tree;
                self.slide_list = parked.slide_list;
                self.shows_layers = parked.shows_layers;
                self.variables = parked.variables;
                self.outlines = parked.outlines;
                self.missing_fonts = parked.missing_fonts;
                self.fonts_checked = parked.fonts_checked;
                self.previews = parked.previews;
                self.clear_transient_editor_state();
                self.active_tab = Some(id);
                self.in_library = false;
            }
        }
    }

    /// Activates tab `id` (showing either its editor or its Home screen).
    pub(super) fn activate_tab(&mut self, id: TabId) {
        if !self.tabs.iter().any(|slot| slot.id == id) {
            return;
        }
        if self.active_tab == Some(id) {
            self.in_library = self.active_is_home_tab();
            return;
        }
        self.park_active();
        self.mount_slot(id);
    }

    /// Attempts to close tab `id`, saving automatically when possible or prompting when dirty.
    /// Returns `true` if the tab was closed immediately.
    pub(super) fn request_close_tab(&mut self, id: TabId) -> bool {
        let Some(pos) = self.tabs.iter().position(|slot| slot.id == id) else {
            return true;
        };
        let was_active = self.active_tab == Some(id);

        if !self.tab_is_dirty_at(pos) {
            self.remove_tab_at(pos, was_active);
            return true;
        }

        // Dirty tab: try automatic save if it already has a path on disk.
        let prev_active = self.active_tab;
        let prev_in_library = self.in_library;
        if !was_active {
            self.park_active();
            self.mount_slot(id);
        }
        if self.is_safe_to_leave() {
            let pos = self
                .tabs
                .iter()
                .position(|slot| slot.id == id)
                .unwrap_or(pos);
            self.remove_tab_at(pos, true);
            if !was_active {
                if let Some(prev) = prev_active
                    && prev != id
                    && self.tabs.iter().any(|slot| slot.id == prev)
                {
                    self.activate_tab(prev);
                } else if prev_in_library {
                    self.show_pinned_home();
                }
            }
            true
        } else {
            // Focus the dirty tab so the Save/Discard dialog clearly refers to what is on screen.
            self.in_library = false;
            self.question
                .get_or_insert(Question::Unsaved(Next::CloseTab(id)));
            false
        }
    }

    /// Closes tab `id` without prompting (called after the user confirms Save or Discard).
    pub(super) fn close_tab_discard(&mut self, id: TabId) {
        let Some(pos) = self.tabs.iter().position(|slot| slot.id == id) else {
            return;
        };
        let was_active = self.active_tab == Some(id);
        self.remove_tab_at(pos, was_active);
    }

    fn remove_tab_at(&mut self, pos: usize, was_active: bool) {
        let removed = self.tabs.remove(pos);
        if !was_active {
            drop(removed);
            return;
        }
        // Drop the active tab's file lock and state cleanly.
        self.active_tab = None;
        if matches!(removed.content, TabContent::Mounted) {
            self.reset_mounted_placeholder();
        }
        if self.tabs.is_empty() {
            if self.library.is_some() {
                self.show_pinned_home();
            }
            return;
        }
        let next_pos = pos.min(self.tabs.len() - 1);
        let next_id = self.tabs[next_pos].id;
        self.mount_slot(next_id);
    }

    fn reset_mounted_placeholder(&mut self) {
        let placeholder = Editor::with_fonts(Document::new(), Arc::clone(&self.fonts));
        self.editor = placeholder;
        self.file = CurrentFile::default();
        self.save_timer = Timer::default();
        self.variables = None;
        self.outlines = None;
        self.missing_fonts = None;
        self.fonts_checked = false;
        self.page_list = PageList::default();
        self.layer_tree = LayerTree::default();
        self.slide_list = SlideList::default();
        self.previews = Previews::default();
        self.clear_transient_editor_state();
    }

    /// Continues closing any queued tabs (Close Others / Close All).
    pub(super) fn drain_pending_close(&mut self) {
        while let Some(id) = self.pending_close.first().copied() {
            if self.request_close_tab(id) {
                self.pending_close.remove(0);
            } else {
                // Waiting for user answer on `id`.
                self.pending_close.remove(0);
                break;
            }
        }
    }

    /// Ensures every open tab is saved or prompts on the first dirty untitled tab before quit.
    pub(super) fn prepare_quit(&mut self) -> bool {
        let ids: Vec<TabId> = self.tabs.iter().map(|slot| slot.id).collect();
        for id in ids {
            let Some(pos) = self.tabs.iter().position(|slot| slot.id == id) else {
                continue;
            };
            if !self.tab_is_dirty_at(pos) {
                continue;
            }
            self.activate_tab(id);
            if !self.is_safe_to_leave() {
                self.question.get_or_insert(Question::Unsaved(Next::Quit));
                return false;
            }
        }
        // Also guard an unmanaged single document (e.g. direct EditorApp::new without tabs).
        if self.tabs.is_empty() && !self.in_library && !self.is_safe_to_leave() {
            self.question.get_or_insert(Question::Unsaved(Next::Quit));
            return false;
        }
        self.finish_saving();
        true
    }

    /// Cycles across `[Home, Tab 0, Tab 1, ...]`, matching Figma Desktop's `Ctrl+Tab`.
    pub(super) fn cycle_tab(&mut self, forward: bool) {
        if self.tabs.is_empty() {
            return;
        }
        let has_home = self.library.is_some();
        let total = self.tabs.len() + usize::from(has_home);
        let current = if has_home {
            if self.in_library && self.active_tab.is_none() {
                0
            } else {
                self.active_tab
                    .and_then(|id| self.tabs.iter().position(|slot| slot.id == id))
                    .map_or(0, |index| index + 1)
            }
        } else {
            self.active_tab
                .and_then(|id| self.tabs.iter().position(|slot| slot.id == id))
                .unwrap_or(0)
        };
        let next = if forward {
            (current + 1) % total
        } else {
            (current + total - 1) % total
        };
        if has_home && next == 0 {
            self.show_pinned_home();
        } else {
            let tab_index = next - usize::from(has_home);
            let id = self.tabs[tab_index].id;
            self.activate_tab(id);
        }
    }

    /// Handles `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+T`/`Cmd+T`, `Ctrl+W`/`Cmd+W`, and `Ctrl+1`–`9`.
    pub(super) fn handle_tab_shortcuts(&mut self, ui: &Ui) {
        if self.tabs.is_empty() || shortcuts::are_blocked(ui) {
            return;
        }
        let mut cycle: Option<bool> = None;
        let mut close_active = false;
        let mut new_home_tab = false;
        let mut jump_to: Option<usize> = None;
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if *key == Key::Tab && modifiers.ctrl && !modifiers.alt {
                    cycle = Some(!modifiers.shift);
                    return false;
                }
                if *key == Key::T
                    && modifiers.command
                    && !modifiers.shift
                    && !modifiers.alt
                    && self.library.is_some()
                {
                    new_home_tab = true;
                    return false;
                }
                if *key == Key::W
                    && modifiers.command
                    && !modifiers.shift
                    && !modifiers.alt
                    && self.active_tab.is_some()
                {
                    close_active = true;
                    return false;
                }
                if modifiers.command && !modifiers.shift && !modifiers.alt {
                    let place = physical_key.unwrap_or(*key);
                    let number = match place {
                        Key::Num1 => Some(0),
                        Key::Num2 => Some(1),
                        Key::Num3 => Some(2),
                        Key::Num4 => Some(3),
                        Key::Num5 => Some(4),
                        Key::Num6 => Some(5),
                        Key::Num7 => Some(6),
                        Key::Num8 => Some(7),
                        Key::Num9 => Some(usize::MAX),
                        _ => None,
                    };
                    if let Some(index) = number {
                        jump_to = Some(index);
                        return false;
                    }
                }
                true
            });
        });

        if let Some(forward) = cycle {
            self.cycle_tab(forward);
        } else if new_home_tab {
            self.open_home_tab();
        } else if close_active && let Some(id) = self.active_tab {
            self.request_close_tab(id);
        } else if let Some(index) = jump_to {
            let target = if index == usize::MAX {
                self.tabs.last()
            } else {
                self.tabs.get(index)
            };
            if let Some(slot) = target {
                self.activate_tab(slot.id);
            }
        }
    }

    /// Shows the Figma-style top tab bar whenever at least one design tab is open.
    pub(super) fn tab_bar(&mut self, ui: &mut Ui) {
        if self.hides_interface {
            return;
        }
        if self.tabs.is_empty() {
            if self.in_library {
                return;
            }
            self.ensure_active_tab();
        }
        let metas: Vec<TabMeta> = self.tabs.iter().map(|slot| self.tab_meta(slot)).collect();
        let has_home = self.library.is_some();
        let home_active = self.in_library && self.active_tab.is_none();
        let in_library = self.in_library;
        let theme = self.theme.clone();
        let mut action: Option<TabAction> = None;
        let mut menu_command: Option<Command> = None;
        let mut dragged = self.tab_drag;
        let mut reorder: Option<(TabId, usize)> = None;

        Panel::top("tab_bar")
            .exact_size(TAB_BAR_HEIGHT)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme.surface_app)
                    .inner_margin(Margin::symmetric(space::S as i8, 0)),
            )
            .show(ui, |ui| {
                let bar_rect = ui.max_rect();
                // Base hairline along the bottom of the tab strip; active tab blends over it.
                ui.painter().line_segment(
                    [bar_rect.left_bottom(), bar_rect.right_bottom()],
                    Stroke::new(1.0, theme.border_subtle),
                );

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = TAB_GAP;

                    // Far-left Main menu slot aligned directly above the 52 px Left Rail.
                    let (menu_slot, _) = ui.allocate_exact_size(
                        vec2(MENU_BUTTON_WIDTH, TAB_BAR_HEIGHT),
                        Sense::hover(),
                    );
                    let btn_rect = Rect::from_center_size(
                        menu_slot.center(),
                        Vec2::splat(height::TOOLBAR_CONTROL),
                    );
                    let logo = ui
                        .scope_builder(UiBuilder::new().max_rect(btn_rect), |ui| {
                            large_icon_button(ui, &theme, Icon::Menu, "Main menu", None, false)
                        })
                        .inner;
                    let editor = &self.editor;
                    let sections = |menu: &menus::Sections| {
                        let mut groups = menus::sections(editor, menu);
                        if in_library {
                            for group in &mut groups {
                                for item in group {
                                    item.enabled &= is_library_command(item.action);
                                }
                            }
                        }
                        groups
                    };
                    if let Some(command) = main_menu(ui, &theme, &logo, menus::MAIN, sections) {
                        menu_command = Some(command);
                    }
                    let (menu_sep, _) = ui.allocate_exact_size(
                        vec2(MENU_DIVIDER_WIDTH, TAB_BAR_HEIGHT),
                        Sense::hover(),
                    );
                    ui.painter().line_segment(
                        [
                            pos2(menu_sep.center().x, menu_sep.top() + 10.0),
                            pos2(menu_sep.center().x, menu_sep.bottom() - 10.0),
                        ],
                        Stroke::new(1.0, theme.border_subtle),
                    );

                    if has_home {
                        let home_resp = home_tab_button(ui, &theme, home_active, bar_rect);
                        if home_resp.clicked() && !home_active {
                            action = Some(TabAction::PinnedHome);
                        }
                        // Crisp vertical divider separating Home from design tabs.
                        let (sep, _) =
                            ui.allocate_exact_size(vec2(space::S, TAB_BAR_HEIGHT), Sense::hover());
                        ui.painter().line_segment(
                            [
                                pos2(sep.center().x, sep.top() + 12.0),
                                pos2(sep.center().x, sep.bottom() - 12.0),
                            ],
                            Stroke::new(1.0, theme.border_subtle),
                        );
                    }

                    let available =
                        (ui.available_width() - PLUS_BUTTON_SIZE - space::M).max(MIN_TAB_WIDTH);
                    let gaps = TAB_GAP * metas.len().saturating_sub(1) as f32;
                    let tab_width = ((available - gaps) / metas.len() as f32)
                        .clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH);
                    let strip_width = (tab_width * metas.len() as f32 + gaps).min(available);

                    let mut tab_rects: Vec<(TabId, Rect)> = Vec::with_capacity(metas.len());
                    ScrollArea::horizontal()
                        .id_salt("open_tabs_scroll")
                        .max_width(strip_width)
                        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = TAB_GAP;
                                for (index, meta) in metas.iter().enumerate() {
                                    let next_is_active =
                                        metas.get(index + 1).is_some_and(|next| next.is_active);
                                    let (rect, tab_action, drag_started) = design_tab(
                                        ui,
                                        &theme,
                                        meta,
                                        tab_width,
                                        bar_rect,
                                        next_is_active,
                                        dragged == Some(meta.id),
                                        metas.len() > 1,
                                    );
                                    tab_rects.push((meta.id, rect));
                                    if drag_started {
                                        dragged = Some(meta.id);
                                    }
                                    if tab_action.is_some() {
                                        action = tab_action;
                                    }
                                }
                            });
                        });

                    // Handle horizontal drag-to-reorder feedback and drop.
                    if let Some(drag_id) = dragged {
                        let (pointer, down, cancelled) = ui.input(|input| {
                            (
                                input.pointer.latest_pos(),
                                input.pointer.primary_down(),
                                input.key_pressed(Key::Escape),
                            )
                        });
                        if let Some(pointer) = pointer
                            && !tab_rects.is_empty()
                        {
                            let mut target_index = tab_rects.len();
                            for (index, (_, rect)) in tab_rects.iter().enumerate() {
                                if pointer.x < rect.center().x {
                                    target_index = index;
                                    break;
                                }
                            }
                            let indicator_x = if target_index < tab_rects.len() {
                                tab_rects[target_index].1.left() - 1.0
                            } else {
                                tab_rects
                                    .last()
                                    .map_or(bar_rect.left(), |(_, r)| r.right() + 1.0)
                            };
                            ui.painter().line_segment(
                                [
                                    pos2(indicator_x, bar_rect.top() + 6.0),
                                    pos2(indicator_x, bar_rect.bottom() - 4.0),
                                ],
                                Stroke::new(2.0, theme.accent_line),
                            );
                            if !down && !cancelled {
                                reorder = Some((drag_id, target_index));
                            }
                        }
                        if cancelled || !down {
                            dragged = None;
                        }
                    }

                    ui.add_space(space::XS);
                    if let Some(plus_action) = plus_tab_button(ui, &theme, bar_rect, has_home) {
                        action = Some(plus_action);
                    }
                });
            });

        self.tab_drag = dragged;
        if let Some((drag_id, target_index)) = reorder {
            self.reorder_tab(drag_id, target_index);
        }
        if let Some(command) = menu_command {
            self.run(ui.ctx(), command);
        }
        match action {
            Some(TabAction::PinnedHome) => self.show_pinned_home(),
            Some(TabAction::NewHomeTab) => {
                self.open_home_tab();
            }
            Some(TabAction::Activate(id)) => self.activate_tab(id),
            Some(TabAction::Close(id)) => {
                self.request_close_tab(id);
            }
            Some(TabAction::CloseOthers(keep)) => {
                self.pending_close = self
                    .tabs
                    .iter()
                    .map(|slot| slot.id)
                    .filter(|id| *id != keep)
                    .collect();
                self.drain_pending_close();
            }
            Some(TabAction::CloseAll) => {
                self.pending_close = self.tabs.iter().map(|slot| slot.id).collect();
                self.drain_pending_close();
            }
            Some(TabAction::Reveal(path)) => {
                if let Err(error) = reveal(&path) {
                    self.tell(error.to_string());
                }
            }
            Some(TabAction::Command(command)) => {
                if self.library.is_some() {
                    self.open_home_tab();
                } else {
                    self.park_active();
                    self.active_tab = None;
                }
                self.file_command = Some(command);
            }
            None => {}
        }
    }

    fn reorder_tab(&mut self, id: TabId, target_index: usize) {
        let Some(from) = self.tabs.iter().position(|slot| slot.id == id) else {
            return;
        };
        let slot = self.tabs.remove(from);
        let to = if target_index > from {
            (target_index - 1).min(self.tabs.len())
        } else {
            target_index.min(self.tabs.len())
        };
        self.tabs.insert(to, slot);
    }

    fn tab_meta(&self, slot: &TabSlot) -> TabMeta {
        match &slot.content {
            TabContent::Home => TabMeta {
                id: slot.id,
                name: "Home".to_owned(),
                path: None,
                kind: None,
                is_dirty: false,
                is_active: self.active_tab == Some(slot.id),
            },
            TabContent::Mounted => TabMeta {
                id: slot.id,
                name: self.file.name(),
                path: self.file.path.clone(),
                kind: Some(self.editor.document().kind()),
                is_dirty: self.file.is_changed(&self.editor),
                is_active: !self.in_library && self.active_tab == Some(slot.id),
            },
            TabContent::Parked(parked) => TabMeta {
                id: slot.id,
                name: parked.file.name(),
                path: parked.file.path.clone(),
                kind: Some(parked.editor.document().kind()),
                is_dirty: parked.file.is_changed(&parked.editor),
                is_active: false,
            },
        }
    }

    fn slot_path<'a>(&'a self, slot: &'a TabSlot) -> Option<&'a Path> {
        match &slot.content {
            TabContent::Home => None,
            TabContent::Mounted => self.file.path.as_deref(),
            TabContent::Parked(parked) => parked.file.path.as_deref(),
        }
    }

    fn tab_is_dirty_at(&self, pos: usize) -> bool {
        let Some(slot) = self.tabs.get(pos) else {
            return false;
        };
        match &slot.content {
            TabContent::Home => false,
            TabContent::Mounted => self.file.is_changed(&self.editor),
            TabContent::Parked(parked) => parked.file.is_changed(&parked.editor),
        }
    }

    /// Updates the saved marker/stamp on whichever tab initiated an async save.
    pub(super) fn apply_saved_to_tab(
        &mut self,
        tab_id: TabId,
        path: PathBuf,
        position: u64,
        stamp: Option<draftnook_file::Stamp>,
    ) {
        if (self.active_tab == Some(tab_id) && self.has_mounted_tab())
            || (self.active_tab.is_none() && tab_id == 0)
        {
            self.file.path = Some(path);
            self.file.saved = position;
            self.file.stamp = stamp;
            if let Some(recovery) = &self.recovery {
                recovery.clear();
            }
            return;
        }
        if let Some(slot) = self.tabs.iter_mut().find(|slot| slot.id == tab_id)
            && let TabContent::Parked(parked) = &mut slot.content
        {
            parked.file.path = Some(path);
            parked.file.saved = position;
            parked.file.stamp = stamp;
        }
    }
}

/// Paints a Lucide icon whose rendered ink bounding box is optically centered at `center`.
fn paint_optical_icon(ui: &Ui, center: eframe::egui::Pos2, icon: Icon, size: f32, color: Color32) {
    let galley =
        ui.painter()
            .layout_no_wrap(char::from(icon).to_string(), fonts::icon_font(size), color);
    let bounds = galley.mesh_bounds;
    let offset = if bounds.is_finite() {
        bounds.center().to_vec2()
    } else {
        galley.size() * 0.5
    };
    ui.painter().galley(center - offset, galley, color);
}

/// Paints single-line truncated text whose cap-height optical midline aligns exactly with `mid_y`.
#[allow(clippy::too_many_arguments)]
fn paint_optical_text(
    ui: &Ui,
    left: f32,
    right: f32,
    mid_y: f32,
    clip_y: (f32, f32),
    text: &str,
    font: eframe::egui::FontId,
    color: Color32,
) {
    let max_width = right - left;
    if max_width <= 1.0 {
        return;
    }
    // Use capital "H" as a stable optical midline so tabs with/without descenders never bounce.
    let cap_ref = ui
        .painter()
        .layout_no_wrap("H".to_owned(), font.clone(), color);
    let cap_mid = if cap_ref.mesh_bounds.is_finite() {
        cap_ref.mesh_bounds.center().y
    } else {
        cap_ref.size().y * 0.5
    };
    let mut job = eframe::egui::text::LayoutJob::single_section(
        text.to_owned(),
        eframe::egui::TextFormat::simple(font, color),
    );
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let clip = Rect::from_min_max(pos2(left, clip_y.0), pos2(right, clip_y.1));
    ui.painter()
        .with_clip_rect(clip.intersect(ui.clip_rect()))
        .galley(pos2(left, mid_y - cap_mid), galley, color);
}

/// Commands that remain meaningful in the Main menu while viewing the Home tab.
fn is_library_command(command: Command) -> bool {
    matches!(
        command,
        Command::NewFile
            | Command::NewBoard
            | Command::NewDeck
            | Command::OpenFile
            | Command::NewWindow
            | Command::ShowLibrary
            | Command::Settings
            | Command::ToggleTheme
            | Command::Shortcuts
    )
}

fn home_tab_button(
    ui: &mut Ui,
    theme: &Theme,
    active: bool,
    bar_rect: Rect,
) -> eframe::egui::Response {
    let (slot, _) = ui.allocate_exact_size(vec2(HOME_TAB_WIDTH, TAB_BAR_HEIGHT), Sense::hover());
    let rect = Rect::from_min_max(
        pos2(slot.left(), bar_rect.top() + TAB_TOP_INSET),
        pos2(slot.right(), bar_rect.bottom()),
    );
    let response = ui.interact(rect, ui.scope_id().with("home_tab"), Sense::click());
    response.widget_info(|| WidgetInfo::selected(eframe::egui::Role::Tab, true, active, "Home"));

    let hover = hover_t(ui, &response);
    let press = press_t(ui, &response);
    let corners = CornerRadius {
        nw: 8,
        ne: 8,
        sw: 0,
        se: 0,
    };

    if active {
        ui.painter().rect_filled(rect, corners, theme.surface_panel);
        paint_active_tab_chrome(ui, theme, rect, corners);
    } else {
        let fill = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(theme.surface_field, theme.border_subtle, 0.35 * press),
            hover.max(press),
        );
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect.shrink2(vec2(0.0, 3.0)), radius::CONTROL, fill);
        }
    }
    focus_ring(ui, theme, rect.shrink(2.0), &response);

    let icon_color = if active {
        theme.accent_line
    } else {
        lerp_color(theme.text_muted, theme.text_primary, hover.max(press))
    };
    let text_color = if active {
        theme.text_primary
    } else {
        lerp_color(theme.text_muted, theme.text_primary, hover.max(press))
    };
    let font = if active {
        fonts::semibold(fonts::size::BODY)
    } else {
        fonts::medium(fonts::size::BODY)
    };

    // Center the [House icon + gap + "Home"] unit horizontally and optically on the tab midline.
    let icon_size = 15.0;
    let label_width = ui
        .painter()
        .layout_no_wrap("Home".to_owned(), font.clone(), text_color)
        .size()
        .x;
    let group_width = icon_size + ICON_TEXT_GAP + label_width;
    let start_x = rect.center().x - group_width / 2.0;
    let mid_y = (rect.top() + ACTIVE_ACCENT_HEIGHT + rect.bottom()) * 0.5;
    paint_optical_icon(
        ui,
        pos2(start_x + icon_size / 2.0, mid_y),
        Icon::House,
        icon_size,
        icon_color,
    );
    paint_optical_text(
        ui,
        start_x + icon_size + ICON_TEXT_GAP,
        rect.right() - space::XS,
        mid_y,
        (rect.top(), rect.bottom()),
        "Home",
        font,
        text_color,
    );
    pointing(ui, response).on_hover_text("Back to Home (Ctrl+Tab)")
}

#[allow(clippy::too_many_arguments)]
fn design_tab(
    ui: &mut Ui,
    theme: &Theme,
    meta: &TabMeta,
    width: f32,
    bar_rect: Rect,
    next_is_active: bool,
    is_dragging: bool,
    has_other_tabs: bool,
) -> (Rect, Option<TabAction>, bool) {
    let mut action = None;
    let mut drag_started = false;
    let slot = ui
        .push_id(meta.id, |ui| {
            let (outer, _) = ui.allocate_exact_size(vec2(width, TAB_BAR_HEIGHT), Sense::hover());
            let rect = Rect::from_min_max(
                pos2(outer.left(), bar_rect.top() + TAB_TOP_INSET),
                pos2(outer.right(), bar_rect.bottom()),
            );
            let mid_y = (rect.top() + ACTIVE_ACCENT_HEIGHT + rect.bottom()) * 0.5;

            // Register the tab body FIRST and the close button SECOND so egui places
            // `close_resp` on top of `body_resp` in hit-test order (otherwise the body steals clicks).
            let close_rect = Rect::from_center_size(
                pos2(
                    rect.right() - TAB_PAD_X + 4.0 - CLOSE_BUTTON_SIZE / 2.0,
                    mid_y,
                ),
                Vec2::splat(CLOSE_BUTTON_SIZE),
            );
            let body_resp = ui.interact(rect, ui.scope_id().with("tab"), Sense::click_and_drag());
            let close_resp = ui.interact(close_rect, ui.scope_id().with("close"), Sense::click());
            body_resp.widget_info(|| {
                WidgetInfo::selected(eframe::egui::Role::Tab, true, meta.is_active, &meta.name)
            });

            let tab_hovered = body_resp.hovered() || close_resp.hovered();
            let hover = ui
                .ctx()
                .animate_bool_responsive(body_resp.id.with("tab_hover"), tab_hovered);
            let close_hover = hover_t(ui, &close_resp);
            let corners = CornerRadius {
                nw: 8,
                ne: 8,
                sw: 0,
                se: 0,
            };

            if meta.is_active {
                let fill = if is_dragging {
                    theme.surface_field
                } else {
                    theme.surface_panel
                };
                ui.painter().rect_filled(rect, corners, fill);
                paint_active_tab_chrome(ui, theme, rect, corners);
            } else {
                let fill = lerp_color(
                    Color32::TRANSPARENT,
                    theme.surface_field,
                    if is_dragging { 0.85 } else { 0.75 * hover },
                );
                if fill != Color32::TRANSPARENT {
                    ui.painter()
                        .rect_filled(rect.shrink2(vec2(0.0, 3.0)), radius::CONTROL, fill);
                }
                if !next_is_active && hover < 0.1 {
                    let sep_x = rect.right() + TAB_GAP / 2.0;
                    ui.painter().line_segment(
                        [
                            pos2(sep_x, rect.top() + 9.0),
                            pos2(sep_x, rect.bottom() - 9.0),
                        ],
                        Stroke::new(1.0, theme.border_subtle.gamma_multiply(0.65)),
                    );
                }
            }
            focus_ring(ui, theme, rect.shrink(2.0), &body_resp);

            // Document kind icon (or House icon for a Home tab), optically centered on the midline.
            let icon_size = 15.0;
            let (kind_icon, kind_color) = match meta.kind {
                None => (Icon::House, theme.accent_line),
                Some(DocumentKind::Design) => (Icon::Frame, theme.accent_line),
                Some(DocumentKind::Board) => (Icon::Workflow, theme.canvas_selection),
                Some(DocumentKind::Deck) => (Icon::Presentation, theme.canvas_component),
            };
            let icon_color = if meta.is_active {
                kind_color
            } else {
                lerp_color(theme.text_muted, kind_color, 0.55 + 0.45 * hover)
            };
            let icon_center = pos2(rect.left() + TAB_PAD_X + icon_size / 2.0, mid_y);
            paint_optical_icon(ui, icon_center, kind_icon, icon_size, icon_color);

            // Truncated document title optically centered to the icon.
            let text_left = rect.left() + TAB_PAD_X + icon_size + ICON_TEXT_GAP;
            let text_right = (close_rect.left() - space::S).max(text_left);
            let font = if meta.is_active {
                fonts::semibold(fonts::size::BODY)
            } else {
                fonts::medium(fonts::size::BODY)
            };
            let text_color = if meta.is_active {
                theme.text_primary
            } else {
                lerp_color(theme.text_muted, theme.text_primary, 0.45 + 0.55 * hover)
            };
            paint_optical_text(
                ui,
                text_left,
                text_right,
                mid_y,
                (rect.top(), rect.bottom()),
                &meta.name,
                font,
                text_color,
            );

            // Right unsaved dot / close × slot.
            let show_close =
                close_resp.hovered() || tab_hovered || (meta.is_active && !meta.is_dirty);
            if meta.is_dirty && !tab_hovered && !close_resp.hovered() {
                ui.painter()
                    .circle_filled(close_rect.center(), 3.4, theme.accent_line);
            } else if show_close {
                if close_hover > 0.01 {
                    ui.painter().rect_filled(
                        close_rect,
                        radius::SMALL,
                        theme.surface_selected.gamma_multiply(close_hover),
                    );
                }
                let x_color = lerp_color(
                    theme.text_muted,
                    theme.text_primary,
                    if close_resp.hovered() {
                        1.0
                    } else {
                        0.35 * hover
                    },
                );
                paint_optical_icon(ui, close_rect.center(), Icon::X, 13.0, x_color);
            }

            let close_resp = pointing(ui, close_resp).on_hover_text("Close tab");
            let tooltip = match (&meta.kind, &meta.path) {
                (None, _) => "Home — open or create a design in this tab".to_owned(),
                (Some(_), Some(path)) => path.display().to_string(),
                (Some(_), None) => "Unsaved design".to_owned(),
            };
            let body_resp = pointing(ui, body_resp).on_hover_text(tooltip);

            if close_resp.clicked() || body_resp.middle_clicked() {
                action = Some(TabAction::Close(meta.id));
            } else if body_resp.clicked() {
                action = Some(TabAction::Activate(meta.id));
            }
            if body_resp.drag_started_by(eframe::egui::PointerButton::Primary) {
                drag_started = true;
            }

            let mut menu_items = vec![
                MenuItem {
                    action: TabMenuChoice::Close,
                    label: "Close tab",
                    shortcut: "",
                    enabled: true,
                },
                MenuItem {
                    action: TabMenuChoice::CloseOthers,
                    label: "Close other tabs",
                    shortcut: "",
                    enabled: has_other_tabs,
                },
                MenuItem {
                    action: TabMenuChoice::CloseAll,
                    label: "Close all tabs",
                    shortcut: "",
                    enabled: true,
                },
            ];
            if meta.path.is_some() {
                menu_items.push(MenuItem {
                    action: TabMenuChoice::Reveal,
                    label: REVEAL_LABEL,
                    shortcut: "",
                    enabled: true,
                });
            }
            if let Some(choice) =
                context_menu(ui, theme, &body_resp, body_resp.secondary_clicked(), || {
                    vec![menu_items]
                })
            {
                action = match choice {
                    TabMenuChoice::Close => Some(TabAction::Close(meta.id)),
                    TabMenuChoice::CloseOthers => Some(TabAction::CloseOthers(meta.id)),
                    TabMenuChoice::CloseAll => Some(TabAction::CloseAll),
                    TabMenuChoice::Reveal => meta.path.clone().map(TabAction::Reveal),
                };
            }

            rect
        })
        .inner;
    (slot, action, drag_started)
}

fn paint_active_tab_chrome(ui: &Ui, theme: &Theme, rect: Rect, corners: CornerRadius) {
    ui.painter().rect_stroke(
        rect,
        corners,
        Stroke::new(1.0, theme.border_subtle),
        StrokeKind::Inside,
    );
    // Cover the bottom hairline so the active tab joins seamlessly into the workspace below.
    ui.painter().line_segment(
        [
            pos2(rect.left() + 1.0, rect.bottom() - 0.5),
            pos2(rect.right() - 1.0, rect.bottom() - 0.5),
        ],
        Stroke::new(2.0, theme.surface_panel),
    );
    // Crisp 2px amber indicator along the top edge of the active tab.
    let bar = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.top() + 0.5),
        pos2(rect.right() - 8.0, rect.top() + 2.5),
    );
    ui.painter().rect_filled(bar, 1.0, theme.accent_line);
}

fn plus_tab_button(
    ui: &mut Ui,
    theme: &Theme,
    bar_rect: Rect,
    has_home: bool,
) -> Option<TabAction> {
    let mut chosen = None;
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let (slot, _) =
            ui.allocate_exact_size(vec2(PLUS_BUTTON_SIZE, TAB_BAR_HEIGHT), Sense::hover());
        let mid_y =
            (bar_rect.top() + TAB_TOP_INSET + ACTIVE_ACCENT_HEIGHT + bar_rect.bottom()) * 0.5;
        let rect =
            Rect::from_center_size(pos2(slot.center().x, mid_y), Vec2::splat(PLUS_BUTTON_SIZE));
        let response = ui.interact(rect, ui.scope_id().with("new_tab_plus"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(eframe::egui::Role::Button, true, "New tab"));

        let hover = hover_t(ui, &response);
        let press = press_t(ui, &response);
        let fill = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(theme.surface_field, theme.border_subtle, press),
            hover.max(press),
        );
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, radius::CONTROL, fill);
        }
        focus_ring(ui, theme, rect, &response);
        let color = lerp_color(theme.text_muted, theme.text_primary, hover.max(press));
        paint_optical_icon(ui, rect.center(), Icon::Plus, 15.0, color);
        let tip = if has_home {
            "New tab (Ctrl+T) · Right-click for more"
        } else {
            "New design (Ctrl+N) · Right-click for more"
        };
        let response = pointing(ui, response).on_hover_text(tip);
        if response.clicked() {
            chosen = Some(if has_home {
                TabAction::NewHomeTab
            } else {
                TabAction::Command(Command::NewFile)
            });
        }
        let mut items = vec![];
        if has_home {
            items.push(MenuItem {
                action: PlusMenuChoice::NewHomeTab,
                label: "New Home tab",
                shortcut: "",
                enabled: true,
            });
        }
        items.extend([
            MenuItem {
                action: PlusMenuChoice::NewDesign,
                label: "New design",
                shortcut: "",
                enabled: true,
            },
            MenuItem {
                action: PlusMenuChoice::NewBoard,
                label: "New board",
                shortcut: "",
                enabled: true,
            },
            MenuItem {
                action: PlusMenuChoice::NewDeck,
                label: "New deck",
                shortcut: "",
                enabled: true,
            },
            MenuItem {
                action: PlusMenuChoice::OpenFile,
                label: "Open file…",
                shortcut: "",
                enabled: true,
            },
        ]);
        if let Some(choice) =
            context_menu(ui, theme, &response, response.secondary_clicked(), || {
                vec![items]
            })
        {
            chosen = Some(match choice {
                PlusMenuChoice::NewHomeTab => TabAction::NewHomeTab,
                PlusMenuChoice::NewDesign => TabAction::Command(Command::NewFile),
                PlusMenuChoice::NewBoard => TabAction::Command(Command::NewBoard),
                PlusMenuChoice::NewDeck => TabAction::Command(Command::NewDeck),
                PlusMenuChoice::OpenFile => TabAction::Command(Command::OpenFile),
            });
        }
    });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::sample;
    use draftnook_ui::tokens::DARK;
    use eframe::egui::{Context, Modifiers, RawInput};
    use std::fs;

    fn test_app() -> (Context, EditorApp) {
        let ctx = Context::default();
        draftnook_ui::apply(&ctx, &DARK, draftnook_text::INTER);
        let app = EditorApp::new(&ctx, DARK, Document::new());
        (ctx, app)
    }

    #[test]
    fn opening_multiple_designs_creates_tabs_and_preserves_state() {
        let (_ctx, mut app) = test_app();
        let tab_a = app.open_new_tab(sample::cards(3), CurrentFile::default());
        let first_node = app.editor.scene().items[0].node;
        app.editor.rename(first_node, "Hero");
        app.editor.view = app.editor.view.pan_by((42.0, -18.0).into());
        let view_a = app.editor.view;

        let tab_b = app.open_new_tab(
            Document::of_kind(DocumentKind::Board),
            CurrentFile::default(),
        );
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, Some(tab_b));
        assert_eq!(app.editor.document().kind(), DocumentKind::Board);

        app.activate_tab(tab_a);
        assert_eq!(app.active_tab, Some(tab_a));
        assert_eq!(app.editor.view, view_a);
        assert_eq!(app.editor.document().node(first_node).unwrap().name, "Hero");
        assert!(app.file.is_changed(&app.editor));
    }

    #[test]
    fn opening_an_already_open_file_focuses_existing_tab() {
        let (ctx, mut app) = test_app();
        app.library = Some(crate::screens::library::LibraryScreen::new(&ctx, None));
        let dir =
            std::env::temp_dir().join(format!("draftnook-tabs-dedupe-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path_a = dir.join("Alpha.dnk");
        let path_b = dir.join("Beta.dnk");
        draftnook_file::save(&sample::cards(1), None, &path_a).unwrap();
        draftnook_file::save(&sample::cards(2), None, &path_b).unwrap();

        app.open(path_a.clone());
        let tab_a = app.active_tab.unwrap();

        // Click + to open Home in Tab 2, then open Beta -> reuses Tab 2 (browser-tab model).
        let tab_b = app.open_home_tab();
        assert!(app.in_library);
        assert_eq!(app.tabs.len(), 2);
        app.open(path_b.clone());
        assert!(!app.in_library);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, Some(tab_b));

        // Open a third Home tab via + and pick Alpha (already open in Tab 1):
        // focuses Tab 1 and drops the unused empty Home tab without hitting Lock::InUse.
        app.open_home_tab();
        assert_eq!(app.tabs.len(), 3);
        app.open(path_a.clone());
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, Some(tab_a));
        assert!(!app.in_library);
        assert!(app.question.is_none());

        // Drop app first so locks are released before cleaning up temp dir.
        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_design_inside_same_tab_stays_in_same_tab() {
        let (_ctx, mut app) = test_app();
        let dir = std::env::temp_dir().join(format!("draftnook-tabs-same-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path_a = dir.join("Alpha.dnk");
        let path_b = dir.join("Beta.dnk");
        draftnook_file::save(&sample::cards(1), None, &path_a).unwrap();
        draftnook_file::save(&sample::cards(2), None, &path_b).unwrap();

        app.open(path_a);
        let tab_id = app.active_tab.unwrap();
        assert_eq!(app.tabs.len(), 1);

        // Navigating to another design while in the same tab keeps it in that tab.
        app.open(path_b.clone());
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.active_tab, Some(tab_id));
        assert_eq!(app.file.path.as_deref(), Some(path_b.as_path()));

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clicking_tab_close_button_closes_the_tab() {
        let (ctx, mut app) = test_app();
        app.library = Some(crate::screens::library::LibraryScreen::new(&ctx, None));
        let tab_a = app.open_new_tab(sample::cards(1), CurrentFile::default());
        let tab_b = app.open_new_tab(sample::cards(2), CurrentFile::default());
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, Some(tab_b));

        let screen = Rect::from_min_size(eframe::egui::Pos2::ZERO, vec2(1280.0, 800.0));
        let mut run = |events| {
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| app.tab_bar(ui));
            output.drop_without_applying_deltas();
        };

        // First frame lays out the tab bar (2 tabs at MAX_TAB_WIDTH = 260px each).
        run(vec![]);

        // Compute the exact close button center of Tab 2:
        // left margin (8) + Main menu (36) + gap (6) + menu divider (2) + gap (6)
        // + Home (98) + gap (6) + sep (8) + gap (6) + Tab 1 (260) + gap (6) + Tab 2 (260)
        // close center x = tab_2_right - TAB_PAD_X + 4 - CLOSE_BUTTON_SIZE / 2
        let tab_2_right = space::S
            + MENU_BUTTON_WIDTH
            + TAB_GAP
            + MENU_DIVIDER_WIDTH
            + TAB_GAP
            + HOME_TAB_WIDTH
            + TAB_GAP
            + space::S
            + TAB_GAP
            + MAX_TAB_WIDTH
            + TAB_GAP
            + MAX_TAB_WIDTH;
        let close_x = tab_2_right - TAB_PAD_X + 4.0 - CLOSE_BUTTON_SIZE / 2.0;
        let close_y = (TAB_TOP_INSET + ACTIVE_ACCENT_HEIGHT + TAB_BAR_HEIGHT) * 0.5;
        let close_pos = pos2(close_x, close_y);

        run(vec![
            Event::PointerMoved(close_pos),
            Event::PointerButton {
                pos: close_pos,
                button: eframe::egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]);
        run(vec![
            Event::PointerMoved(close_pos),
            Event::PointerButton {
                pos: close_pos,
                button: eframe::egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]);

        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.active_tab, Some(tab_a));
    }

    #[test]
    fn home_button_keeps_open_tabs_alive() {
        let (ctx, mut app) = test_app();
        app.library = Some(crate::screens::library::LibraryScreen::new(&ctx, None));
        let tab_a = app.open_new_tab(sample::cards(2), CurrentFile::default());
        let tab_b = app.open_new_tab(sample::cards(4), CurrentFile::default());
        assert!(!app.in_library);

        app.show_pinned_home();
        assert!(app.in_library);
        assert_eq!(app.tabs.len(), 2);

        app.activate_tab(tab_a);
        assert!(!app.in_library);
        assert_eq!(app.active_tab, Some(tab_a));
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.tabs[1].id, tab_b);
    }

    #[test]
    fn closing_tabs_activates_neighbor_and_last_tab_returns_home() {
        let (ctx, mut app) = test_app();
        app.library = Some(crate::screens::library::LibraryScreen::new(&ctx, None));
        let tab_a = app.open_new_tab(sample::cards(1), CurrentFile::default());
        let tab_b = app.open_new_tab(sample::cards(2), CurrentFile::default());
        let tab_c = app.open_new_tab(sample::cards(3), CurrentFile::default());

        // Close middle tab -> activates right neighbor (tab_c).
        app.activate_tab(tab_b);
        assert!(app.request_close_tab(tab_b));
        assert_eq!(app.active_tab, Some(tab_c));
        assert_eq!(app.tabs.len(), 2);

        // Dirty untitled tab triggers unsaved confirmation instead of closing immediately.
        let node = app.editor.scene().items[0].node;
        app.editor.rename(node, "Unsaved");
        assert!(!app.request_close_tab(tab_c));
        assert!(matches!(
            app.question,
            Some(Question::Unsaved(Next::CloseTab(id))) if id == tab_c
        ));
        app.question = None;
        app.close_tab_discard(tab_c);
        assert_eq!(app.active_tab, Some(tab_a));

        // Closing the final tab returns to Home.
        assert!(app.request_close_tab(tab_a));
        assert!(app.tabs.is_empty());
        assert_eq!(app.active_tab, None);
        assert!(app.in_library);
    }

    #[test]
    fn ctrl_tab_cycles_through_home_and_tabs() {
        let (ctx, mut app) = test_app();
        app.library = Some(crate::screens::library::LibraryScreen::new(&ctx, None));
        let tab_a = app.open_new_tab(sample::cards(1), CurrentFile::default());
        let tab_b = app.open_new_tab(sample::cards(2), CurrentFile::default());
        assert_eq!(app.active_tab, Some(tab_b));
        assert!(!app.in_library);

        // Forward from last tab wraps to Home, then tab_a, then tab_b.
        app.cycle_tab(true);
        assert!(app.in_library);
        app.cycle_tab(true);
        assert!(!app.in_library);
        assert_eq!(app.active_tab, Some(tab_a));
        app.cycle_tab(true);
        assert_eq!(app.active_tab, Some(tab_b));

        // Backward from tab_a goes to Home, then wraps to tab_b.
        app.activate_tab(tab_a);
        app.cycle_tab(false);
        assert!(app.in_library);
        app.cycle_tab(false);
        assert!(!app.in_library);
        assert_eq!(app.active_tab, Some(tab_b));

        // Ctrl+W closes the active design tab via handle_tab_shortcuts.
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let input = RawInput {
            events: vec![Event::Key {
                key: Key::W,
                physical_key: Some(Key::W),
                pressed: true,
                repeat: false,
                modifiers: ctrl,
            }],
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| app.handle_tab_shortcuts(ui));
        output.drop_without_applying_deltas();
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.active_tab, Some(tab_a));
    }

    #[test]
    fn background_save_updates_original_tab_after_switch() {
        let (_ctx, mut app) = test_app();
        let tab_a = app.open_new_tab(sample::cards(2), CurrentFile::default());
        let node = app.editor.scene().items[0].node;
        app.editor.rename(node, "Edited");
        let saved_pos = app.editor.position();

        let tab_b = app.open_new_tab(sample::cards(3), CurrentFile::default());
        assert_eq!(app.active_tab, Some(tab_b));

        // Simulate late save completion for tab_a while tab_b is active.
        let path_a = PathBuf::from("/tmp/example-a.dnk");
        app.apply_saved_to_tab(tab_a, path_a.clone(), saved_pos, None);

        // tab_b stays untouched; tab_a reflects the completed save.
        assert_eq!(app.file.path, None);
        app.activate_tab(tab_a);
        assert_eq!(app.file.path.as_deref(), Some(path_a.as_path()));
        assert!(!app.file.is_changed(&app.editor));
    }
}
