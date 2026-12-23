//! Checks and helpers for the whole document (S-2, Tools).

use draftnook_doc::{NodeId, NodeKind, PageId};
use draftnook_editor::{Deletion, Editor, Match, Place, Search};
use draftnook_render::{needed_contrast, text_contrasts};
use draftnook_ui::tokens::{height, space};
use draftnook_ui::{
    ButtonKind, Theme, ValueRow, button, checkbox, live_field, search_field, section,
    segmented_control, value_row,
};
use eframe::egui::{Key, RichText, ScrollArea, Ui};

const MATCHES_HEIGHT: f32 = 280.0;

#[derive(Default)]
pub struct Tools {
    search: Search,
    replacement: String,
    /// The match that is shown and gets replaced next.
    current: usize,
    /// Whether the search should get the keyboard.
    focus: bool,
    /// The texts of the last check that are hard to read, on this page.
    weak_texts: Option<(PageId, Vec<WeakText>)>,
}

struct WeakText {
    node: NodeId,
    name: String,
    ratio: f32,
}

impl Tools {
    pub fn start_search(&mut self) {
        self.focus = true;
    }

    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
        section(ui, theme, "Find and replace", None, |ui| {
            self.find(ui, theme, editor);
        });
        section(ui, theme, "Contrast", None, |ui| {
            self.contrast(ui, theme, editor);
        });
        section(ui, theme, "Unused styles", None, |ui| {
            unused_styles(ui, theme, editor);
        });
    }

    fn find(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
        let old = self.search.clone();
        let field = search_field(ui, theme, "Find", &mut self.search.text);
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        let goes_on = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        live_field(ui, theme, "Replace with", &mut self.replacement);
        let mut everywhere = Some(self.search.everywhere);
        let places = [(false, "This page"), (true, "Whole file")];
        segmented_control(ui, theme, &mut everywhere, &places);
        self.search.everywhere = everywhere.unwrap_or_default();
        let mut match_case = Some(self.search.match_case);
        checkbox(ui, theme, "Match case", &mut match_case);
        self.search.match_case = match_case.unwrap_or_default();
        if self.search != old {
            self.current = 0;
        }
        if self.search.text.is_empty() {
            return;
        }
        let matches = editor.find_all(&self.search);
        if matches.is_empty() {
            ui.label(RichText::new("Nothing found").color(theme.text_muted));
            return;
        }
        self.current = self.current.min(matches.len() - 1);
        if goes_on {
            // The first Enter shows the first match, and each next one goes further.
            let place = &matches[self.current].place;
            if is_shown(editor, place) {
                self.current = (self.current + 1) % matches.len();
            }
            editor.show_match(&matches[self.current]);
            field.request_focus();
        }
        self.list(ui, theme, editor, &matches);
        ui.add_space(space::XS);
        ui.horizontal(|ui| {
            if button(ui, theme, "Replace", ButtonKind::Secondary).clicked() {
                let found = &matches[self.current];
                editor.replace(&self.search, std::slice::from_ref(found), &self.replacement);
                let left = editor.find_all(&self.search);
                // The new text can contain the searched one again.
                let stays = left
                    .get(self.current)
                    .is_some_and(|next| next.place == found.place);
                self.current += usize::from(stays);
                if let Some(next) = left.get(self.current) {
                    editor.show_match(next);
                }
            }
            let label = format!("Replace all {}", matches.len());
            if button(ui, theme, &label, ButtonKind::Secondary).clicked() {
                editor.replace(&self.search, &matches, &self.replacement);
            }
        });
    }

    fn contrast(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
        if button(ui, theme, "Check this page", ButtonKind::Secondary).clicked() {
            self.weak_texts = Some((editor.page(), weak_texts(editor)));
        }
        let page = editor.page();
        let result = self
            .weak_texts
            .as_ref()
            .filter(|(checked, _)| *checked == page);
        let Some((_, texts)) = result else {
            let text = "Finds texts that are hard to read in front of what is behind them.";
            ui.label(RichText::new(text).color(theme.text_muted));
            return;
        };
        let text = match texts.is_empty() {
            true => "Every text has enough contrast.",
            false => "These need at least 4.5, or 3 if they are large.",
        };
        ui.label(RichText::new(text).color(theme.text_muted));
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let area = ScrollArea::vertical().max_height(MATCHES_HEIGHT);
            area.id_salt("contrast")
                .show_rows(ui, height::CONTROL, texts.len(), |ui, visible| {
                    for text in &texts[visible] {
                        let row = ValueRow {
                            name: &text.name,
                            color: None,
                            // Rounded down, so that 4.49 does not look like enough.
                            value: &format!("{:.1}", (text.ratio * 10.0).floor() / 10.0),
                            selected: editor.selection() == [text.node],
                        };
                        let row = ui.push_id(text.node, |ui| value_row(ui, theme, &row));
                        if row.inner.clicked() {
                            editor.show_layer(page, text.node);
                        }
                    }
                });
        });
    }

    fn list(&mut self, ui: &mut Ui, theme: &Theme, editor: &mut Editor, matches: &[Match]) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let area = ScrollArea::vertical().max_height(MATCHES_HEIGHT);
            area.show_rows(ui, height::CONTROL, matches.len(), |ui, visible| {
                for index in visible {
                    let found = &matches[index];
                    let (page, kind) = match found.place {
                        Place::Text(page, _) => (Some(page), "text"),
                        Place::Name(page, _) => (Some(page), "name"),
                        Place::Component(page, _) => (Some(page), "component"),
                        Place::Variable(_) => (None, "variable"),
                    };
                    let page = page.filter(|_| self.search.everywhere);
                    let page = page.and_then(|page| editor.document().page(page));
                    let row = ValueRow {
                        name: &found.text.replace('\n', " "),
                        color: None,
                        value: &match page {
                            Some(page) => format!("{kind}, {}", page.name),
                            None => kind.to_owned(),
                        },
                        selected: index == self.current,
                    };
                    let row = ui.push_id(index, |ui| value_row(ui, theme, &row));
                    if row.inner.clicked() {
                        self.current = index;
                        editor.show_match(found);
                    }
                }
            });
        });
    }
}

fn is_shown(editor: &Editor, place: &Place) -> bool {
    match place {
        Place::Text(_, node) | Place::Name(_, node) | Place::Component(_, node) => {
            editor.selection() == [*node]
        }
        Place::Variable(_) => true,
    }
}

/// The weakest ones first.
fn weak_texts(editor: &Editor) -> Vec<WeakText> {
    let found = text_contrasts(editor.scene()).into_iter();
    let weak = found.filter_map(|found| {
        let node = editor.document().node(found.node)?;
        let NodeKind::Text(content) = &node.kind else {
            return None;
        };
        let is_weak = found.ratio < needed_contrast(content.size, content.weight);
        is_weak.then(|| WeakText {
            node: found.node,
            name: content.text.replace('\n', " "),
            ratio: found.ratio,
        })
    });
    let mut weak: Vec<_> = weak.collect();
    weak.sort_by(|a, b| a.ratio.total_cmp(&b.ratio));
    weak
}

fn unused_styles(ui: &mut Ui, theme: &Theme, editor: &mut Editor) {
    let unused = editor.unused_styles();
    if unused.is_empty() {
        ui.label(RichText::new("Every style is in use").color(theme.text_muted));
        return;
    }
    for style in unused.iter().filter_map(|id| editor.document().style(*id)) {
        ui.label(&style.name);
    }
    ui.add_space(space::XS);
    if button(ui, theme, "Delete unused styles", ButtonKind::Secondary).clicked() {
        let deletions: Vec<_> = unused.into_iter().map(Deletion::Style).collect();
        editor.delete_all(&deletions);
    }
}
