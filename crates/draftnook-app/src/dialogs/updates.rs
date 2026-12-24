//! Compares the copies in this file with a new version of their library (S-16).

use draftnook_doc::{Document, ItemContent, ItemId, ItemKind, NodeId};
use draftnook_editor::{Editor, LoadedLibrary, Update};
use draftnook_ui::tokens::{radius, space};
use draftnook_ui::{ButtonKind, Theme, checkbox, dialog, dialog_with};
use eframe::egui::{Context, Sense, TextureHandle, Ui, vec2};

use crate::dialogs::comparison::{Row, TITLES, changed_values, show_rows, shown_style};
use crate::dialogs::publish::kind_name;
use crate::previews::{self, WHOLE};

const LIST_HEIGHT: f32 = 380.0;
/// The side of a picture, in points.
const PICTURE: f32 = 140.0;

pub struct UpdatesDialog {
    entries: Vec<Entry>,
}

struct Entry {
    update: Update,
    /// `None` if there is nothing to accept.
    accepted: Option<bool>,
    comparison: Comparison,
}

/// The old and the new state.
enum Comparison {
    Pictures([Option<TextureHandle>; 2]),
    Values(Vec<Row>),
}

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Accept,
    Decline,
    Later,
}

impl UpdatesDialog {
    pub fn new(ctx: &Context, editor: &Editor) -> Self {
        let entries = editor.updates().into_iter().map(|update| Entry {
            accepted: update.new_name.is_some().then_some(true),
            comparison: compare(ctx, editor, &update),
            update,
        });
        Self {
            entries: entries.collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns an error to show, or an empty answer once the dialog is done.
    pub fn show(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        editor: &mut Editor,
    ) -> Option<Result<(), String>> {
        let title = "Library updates";
        if self.is_empty() {
            let choices = [((), "Close", ButtonKind::Secondary)];
            let text = "Everything is up to date.";
            return dialog(ctx, theme, title, text, &choices).map(Ok);
        }
        let can_accept = self.entries.iter().any(|entry| entry.accepted.is_some());
        let choices = match can_accept {
            true => vec![
                (Answer::Accept, "Update", ButtonKind::Primary),
                (
                    Answer::Decline,
                    "Keep all as they are",
                    ButtonKind::Secondary,
                ),
                (Answer::Later, "Later", ButtonKind::Secondary),
            ],
            false => vec![(Answer::Decline, "Close", ButtonKind::Secondary)],
        };
        let text = "A library was published again. Choose what this file takes over. Your own \
                    changes of instances stay.";
        let answer = dialog_with(ctx, theme, title, text, &choices, |ui| {
            super::scroll_list(ui, LIST_HEIGHT, |ui| {
                for entry in &mut self.entries {
                    ui.push_id(entry.update.id, |ui| entry.show(ui, theme));
                    ui.add_space(space::M);
                }
            });
        })?;
        let accepted: Vec<ItemId> = match answer {
            Answer::Later => return Some(Ok(())),
            Answer::Decline => vec![],
            Answer::Accept => {
                let accepted = self.entries.iter();
                let accepted = accepted.filter(|entry| entry.accepted == Some(true));
                accepted.map(|entry| entry.update.id).collect()
            }
        };
        let result = editor.accept_updates(&accepted);
        Some(result.map_err(|error| format!("The update does not fit into this file: {error}.")))
    }
}

impl Entry {
    fn show(&mut self, ui: &mut Ui, theme: &Theme) {
        let Update {
            name,
            new_name,
            kind,
            ..
        } = &self.update;
        let kind = kind_name(*kind);
        let Some(new_name) = new_name else {
            ui.label(format!("{name} ({kind})"));
            let text = "Removed from the library. This file keeps its copy.";
            ui.weak(text);
            return;
        };
        let label = match new_name == name {
            true => format!("{name} ({kind})"),
            false => format!("{name} → {new_name} ({kind})"),
        };
        checkbox(ui, theme, &label, &mut self.accepted);
        match &self.comparison {
            Comparison::Pictures(pictures) => {
                ui.columns_const(|columns: &mut [Ui; 2]| {
                    for ((ui, title), picture) in columns.iter_mut().zip(TITLES).zip(pictures) {
                        ui.weak(title);
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(PICTURE, PICTURE), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(rect, radius::CONTROL, theme.preview_background);
                        if let Some(picture) = picture {
                            let color = eframe::egui::Color32::WHITE;
                            painter.image(picture.id(), rect, WHOLE, color);
                        }
                    }
                });
            }
            Comparison::Values(rows) => show_rows(ui, rows),
        }
    }
}

fn compare(ctx: &Context, editor: &Editor, update: &Update) -> Comparison {
    let mut libraries = editor.libraries().iter();
    let library = libraries.find(|loaded| loaded.library().id == update.library);
    let documents = [
        Some(editor.document()),
        library.map(LoadedLibrary::document),
    ];
    let contents = documents.map(|document| Some((document?, document?.item(update.id)?)));
    let draw = |document: &Document, id: NodeId| {
        let scene = draftnook_scene::build_layers(document, &[id], editor.fonts());
        let picture = previews::square(&scene, PICTURE, ctx.pixels_per_point())?;
        Some(ctx.load_texture("update", picture, Default::default()))
    };
    if update.kind == ItemKind::Component {
        return Comparison::Pictures(contents.map(|content| match content {
            Some((document, ItemContent::Component(subtree))) => draw(document, subtree.root),
            _ => None,
        }));
    }
    match contents {
        [
            Some((old, ItemContent::Collection(old_all))),
            Some((new, ItemContent::Collection(new_all))),
        ] => Comparison::Values(changed_values([(old, &old_all), (new, &new_all)])),
        [
            Some((old, ItemContent::Style(old_style))),
            Some((new, ItemContent::Style(new_style))),
        ] => Comparison::Values(vec![Row {
            name: String::new(),
            values: [shown_style(old, &old_style), shown_style(new, &new_style)],
        }]),
        _ => Comparison::Values(vec![]),
    }
}
