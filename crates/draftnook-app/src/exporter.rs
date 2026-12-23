//! Writes exported files into a folder, without stopping the window meanwhile.

use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use draftnook_doc::{Document, ExportFormat, ExportSetting, Node, NodeId, NodeKind, PageId};
use draftnook_export::FileNames;
use draftnook_text::Fonts;
use draftnook_ui::tokens::space;
use draftnook_ui::{ButtonKind, Theme, checkbox, dialog, dialog_with};
use eframe::egui::{Context, ScrollArea};
use rfd::FileDialog;

/// Faster exports do not show a window, because it would only flicker. In seconds.
const DELAY: f64 = 0.3;
const LIST_HEIGHT: f32 = 320.0;
/// Frames whose tops are closer than this are in the same row of a page.
const ROW: f64 = 200.0;

#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub content: Content,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// Several only for a PDF, where each one gets its own page.
    Layers(Vec<NodeId>, ExportSetting),
    Text(String),
}

/// The files of all layers on all pages.
pub fn all_files(document: &Document) -> Vec<File> {
    let pages = document.pages().iter();
    let top = pages.flat_map(|page| &page.children);
    let nodes: Vec<_> = top.flat_map(|id| document.with_descendants(*id)).collect();
    files(document, &nodes)
}

/// One file for every export setting of these layers.
pub fn files(document: &Document, nodes: &[NodeId]) -> Vec<File> {
    let mut names = FileNames::default();
    let mut files = vec![];
    for id in nodes {
        let Some(node) = document.node(*id) else {
            continue;
        };
        for setting in &node.exports {
            files.push(File {
                content: Content::Layers(vec![*id], setting.clone()),
                name: names.add(&node.name, &setting.suffix, setting.format.ending()),
            });
        }
    }
    files
}

/// One PDF with all visible frames of a page, in reading order. `None` if there are none.
pub fn frames(document: &Document, page: PageId) -> Option<File> {
    let page = document.page(page)?;
    let nodes = page.children.iter().copied();
    let nodes = nodes.filter_map(|id| Some((id, document.node(id)?)));
    let is_frame =
        |(_, node): &(NodeId, &Node)| node.visible && matches!(node.kind, NodeKind::Frame { .. });
    let mut frames: Vec<_> = nodes.filter(is_frame).collect();
    // Frames in a row belong together, even if one is a little higher than the others.
    let row = |node: &Node| (node.transform.position.y / ROW).round() as i64;
    frames.sort_by(|(_, a), (_, b)| {
        let across = a.transform.position.x.total_cmp(&b.transform.position.x);
        row(a).cmp(&row(b)).then(across)
    });
    pdf(frames.iter().map(|(id, _)| *id).collect(), &page.name)
}

/// All visible slides of a deck, one on each page.
pub fn slides(document: &Document, name: &str) -> Option<File> {
    let mut slides = document.slides();
    slides.retain(|id| document.node(*id).is_some_and(|slide| slide.visible));
    pdf(slides, name)
}

/// Named after its number.
pub fn slide(document: &Document, slide: NodeId) -> Option<File> {
    let slides = document.slides();
    let index = slides.iter().position(|other| *other == slide)?;
    pdf(vec![slide], &format!("Slide {}", index + 1))
}

fn pdf(nodes: Vec<NodeId>, name: &str) -> Option<File> {
    let setting = ExportSetting {
        format: ExportFormat::Pdf,
        ..ExportSetting::new(1.0)
    };
    (!nodes.is_empty()).then(|| File {
        name: FileNames::default().add(name, "", setting.format.ending()),
        content: Content::Layers(nodes, setting),
    })
}

/// The variables as design tokens, one file for each mode.
pub fn tokens(document: &Document) -> Vec<File> {
    let mut names = FileNames::default();
    let files = draftnook_file::export_tokens(document).into_iter();
    let files = files.map(|file| File {
        name: names.add(&file.name, "", "tokens.json"),
        content: Content::Text(file.text),
    });
    files.collect()
}

#[derive(Default)]
pub struct Exporter {
    state: State,
    /// Where the last files went.
    folder: Option<PathBuf>,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// Each file, and whether it will be written.
    Choose(Vec<(File, bool)>),
    /// The folder is still unknown.
    Ready(Vec<File>),
    /// Some of the files exist, and nobody has allowed to replace them.
    Replace(Vec<File>, PathBuf),
    Running(Running),
}

/// What there is to say about a file, or why it is missing.
type Outcome = Result<Option<String>, String>;

struct Running {
    total: usize,
    started: f64,
    cancelled: Arc<AtomicBool>,
    results: Receiver<Outcome>,
    done: usize,
    errors: Vec<String>,
    notes: Vec<String>,
}

impl Running {
    fn add(&mut self, result: Outcome) {
        self.done += 1;
        match result {
            Ok(note) => self.notes.extend(note),
            Err(error) => self.errors.push(error),
        }
    }
}

impl Exporter {
    pub fn start(&mut self, files: Vec<File>) {
        if matches!(self.state, State::Idle) && !files.is_empty() {
            self.state = State::Ready(files);
        }
    }

    /// Shows a list to choose from.
    pub fn choose(&mut self, files: Vec<File>) {
        if matches!(self.state, State::Idle) {
            self.state = State::Choose(files.into_iter().map(|file| (file, true)).collect());
        }
    }

    /// Asks and shows what is necessary. Returns a message at the end,
    /// which is an error if a file is missing.
    pub fn show(
        &mut self,
        ctx: &Context,
        theme: &Theme,
        frame: &eframe::Frame,
        document: &Document,
        fonts: &Arc<Fonts>,
    ) -> Option<Result<String, String>> {
        match std::mem::take(&mut self.state) {
            State::Idle => {}
            State::Choose(files) if files.is_empty() => {
                let text = "No layer has an export setting yet. Select a layer and add one \
                            in the panel on the right.";
                return Some(Err(text.to_owned()));
            }
            State::Choose(mut files) => {
                let answer = choose(ctx, theme, &mut files);
                let is_any = files.iter().any(|(_, chosen)| *chosen);
                self.state = match answer {
                    Some(true) if is_any => {
                        let chosen = files.into_iter().filter(|(_, chosen)| *chosen);
                        State::Ready(chosen.map(|(file, _)| file).collect())
                    }
                    Some(false) => State::Idle,
                    _ => State::Choose(files),
                };
            }
            State::Ready(files) => {
                let mut dialog = FileDialog::new().set_parent(frame);
                if let Some(folder) = &self.folder {
                    dialog = dialog.set_directory(folder);
                }
                let folder = dialog.pick_folder()?;
                self.folder = Some(folder.clone());
                self.state = if existing(&files, &folder) > 0 {
                    State::Replace(files, folder)
                } else {
                    run(ctx, document, fonts, files, folder)
                };
            }
            State::Replace(files, folder) => {
                let title = match existing(&files, &folder) {
                    1 => "Replace 1 file?".to_owned(),
                    count => format!("Replace {count} files?"),
                };
                let text = format!("They are already in {}.", folder.display());
                let choices = [
                    (true, "Replace", ButtonKind::Danger),
                    (false, "Cancel", ButtonKind::Secondary),
                ];
                self.state = match dialog(ctx, theme, &title, &text, &choices) {
                    Some(true) => run(ctx, document, fonts, files, folder),
                    Some(false) => State::Idle,
                    None => State::Replace(files, folder),
                };
            }
            State::Running(mut running) => {
                while let Ok(result) = running.results.try_recv() {
                    running.add(result);
                }
                let is_cancelled = running.cancelled.load(Ordering::Relaxed);
                if running.done == running.total || is_cancelled {
                    return Some(summary(&running));
                }
                if ctx.input(|input| input.time) - running.started > DELAY {
                    let text = format!("{} of {} files are finished.", running.done, running.total);
                    let choices = [((), "Cancel", ButtonKind::Secondary)];
                    if dialog(ctx, theme, "Exporting…", &text, &choices).is_some() {
                        running.cancelled.store(true, Ordering::Relaxed);
                        ctx.request_repaint();
                    }
                }
                self.state = State::Running(running);
            }
        }
        None
    }
}

fn choose(ctx: &Context, theme: &Theme, files: &mut [(File, bool)]) -> Option<bool> {
    let count = files.iter().filter(|(_, chosen)| *chosen).count();
    let label = format!("Export {count}…");
    let choices = [
        (true, label.as_str(), ButtonKind::Primary),
        (false, "Cancel", ButtonKind::Secondary),
    ];
    let text = "All layers with export settings, on every page.";
    dialog_with(ctx, theme, "Export", text, &choices, |ui| {
        let mut all = match count {
            0 => Some(false),
            _ if count == files.len() => Some(true),
            _ => None,
        };
        if checkbox(ui, theme, "All files", &mut all) {
            let all = all.unwrap_or(true);
            files.iter_mut().for_each(|(_, chosen)| *chosen = all);
        }
        ui.separator();
        ScrollArea::vertical()
            .max_height(LIST_HEIGHT)
            .show(ui, |ui| {
                for (file, chosen) in files {
                    let mut state = Some(*chosen);
                    if checkbox(ui, theme, &file.name, &mut state) {
                        *chosen = state.unwrap_or(true);
                    }
                }
            });
        ui.add_space(space::M);
    })
}

fn existing(files: &[File], folder: &Path) -> usize {
    let exists = |file: &&File| folder.join(&file.name).exists();
    files.iter().filter(exists).count()
}

fn run(
    ctx: &Context,
    document: &Document,
    fonts: &Arc<Fonts>,
    files: Vec<File>,
    folder: PathBuf,
) -> State {
    let (document, fonts, ctx2) = (document.clone(), Arc::clone(fonts), ctx.clone());
    let cancelled = Arc::new(AtomicBool::new(false));
    let is_cancelled = Arc::clone(&cancelled);
    let (sender, results) = channel();
    let total = files.len();
    thread::spawn(move || {
        for file in files {
            if is_cancelled.load(Ordering::Relaxed) {
                return;
            }
            let result = write(&document, &fonts, &file, &folder);
            let named = |text: &dyn Display| format!("{}: {text}", file.name);
            let result = result.map(|note| note.map(|note| named(&note)));
            // Fails only if the window was closed meanwhile.
            let _ = sender.send(result.map_err(|error| named(&error)));
            ctx2.request_repaint();
        }
    });
    let started = ctx.input(|input| input.time);
    // Without a movement of the mouse, nothing else would show the progress.
    ctx.request_repaint_after_secs(DELAY as f32 + 0.01);
    State::Running(Running {
        total,
        started,
        cancelled,
        results,
        done: 0,
        errors: vec![],
        notes: vec![],
    })
}

fn write(
    document: &Document,
    fonts: &Fonts,
    file: &File,
    folder: &Path,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let (nodes, setting) = match &file.content {
        Content::Layers(nodes, setting) => (nodes.iter(), setting),
        Content::Text(text) => {
            fs::write(folder.join(&file.name), text)?;
            return Ok(None);
        }
    };
    let scenes = nodes.map(|id| draftnook_scene::build_layers(document, &[*id], fonts));
    let exported = draftnook_export::file(&Vec::from_iter(scenes), setting, fonts)?;
    fs::write(folder.join(&file.name), exported.bytes)?;
    let notes = Vec::from_iter(exported.notes).join(", ");
    Ok((!notes.is_empty()).then_some(notes))
}

fn summary(running: &Running) -> Result<String, String> {
    let written = running.done - running.errors.len();
    let files = if written == 1 { "file" } else { "files" };
    let mut text = match written == running.total {
        true => format!("{written} {files} exported."),
        false => format!("{written} of {} files exported.", running.total),
    };
    for line in running.errors.iter().chain(&running.notes) {
        text = format!("{text}\n{line}");
    }
    match running.errors.is_empty() {
        true => Ok(text),
        false => Err(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Color, DocumentKind, ExportScale, Node, Op, Parent};

    #[test]
    fn a_pdf_has_the_frames_in_reading_order() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let empty = document.add_page("Page 2");
        let mut add = |name: &str, x: f64, y: f64| {
            let rect = Rect::new(x, y, x + 10.0, y + 10.0);
            let node = Node::frame(Parent::Page(page), name, rect);
            document.add_node(node).unwrap()
        };
        let [third, second, first] = [
            add("Below", 0.0, 900.0),
            add("Right", 500.0, 0.0),
            add("Left", 0.0, 20.0),
        ];
        let nodes = |file: &File| match &file.content {
            Content::Layers(nodes, _) => nodes.clone(),
            content => panic!("{content:?}"),
        };
        let file = frames(&document, page).unwrap();
        assert_eq!(nodes(&file), [first, second, third]);
        assert_eq!(file.name, "Page 1.pdf");
        assert_eq!(frames(&document, empty), None);
    }

    #[test]
    fn a_deck_is_exported_in_the_order_of_its_slides() {
        let mut deck = Document::of_kind(DocumentKind::Deck);
        let page = Parent::Page(deck.add_page("Page 1"));
        let mut add = |visible| {
            let node = Node {
                visible,
                ..deck.new_slide().unwrap()
            };
            deck.add_node(node).unwrap()
        };
        let [first, second, third] = [add(true), add(false), add(true)];
        let op = Op::Move {
            node: first,
            parent: page,
            index: 2,
        };
        deck.apply(op).unwrap();
        let nodes = |file: &File| match &file.content {
            Content::Layers(nodes, _) => nodes.clone(),
            content => panic!("{content:?}"),
        };
        let file = slides(&deck, "Talk").unwrap();
        assert_eq!(
            (nodes(&file), file.name.as_str()),
            (vec![third, first], "Talk.pdf")
        );
        let file = slide(&deck, second).unwrap();
        assert_eq!(
            (nodes(&file), file.name.as_str()),
            (vec![second], "Slide 1.pdf")
        );
    }

    #[test]
    fn a_failing_file_does_not_stop_the_others() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut node = Node::rectangle(page, "Card", rect, Color::hex(0));
        let huge = ExportSetting {
            scale: ExportScale::Width(1e5),
            ..ExportSetting::new(2.0)
        };
        node.exports = vec![ExportSetting::new(1.0), huge, ExportSetting::new(2.0)];
        let id = document.add_node(node).unwrap();
        let mut saved = std::io::Cursor::new(vec![]);
        draftnook_file::write(&document, &mut saved).unwrap();
        saved.set_position(0);
        let opened = draftnook_file::read(saved).unwrap();
        assert_eq!(opened.node(id), document.node(id));

        let files = files(&document, &[id]);
        let names: Vec<_> = files.iter().map(|file| &file.name).collect();
        assert_eq!(names, ["Card.png", "Card@2x.png", "Card@2x 2.png"]);

        let folder = std::env::temp_dir().join(format!("draftnook-export-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(existing(&files, &folder), 0);
        let fonts = Arc::new(Fonts::new());
        let ctx = Context::default();
        let State::Running(mut running) =
            run(&ctx, &document, &fonts, files.clone(), folder.clone())
        else {
            panic!("not started");
        };
        while let Ok(result) = running.results.recv() {
            running.add(result);
        }
        assert_eq!(existing(&files, &folder), 2);
        let text = summary(&running).unwrap_err();
        assert!(
            text.starts_with("2 of 3 files exported.\nCard@2x.png: 100000 x"),
            "{text}"
        );
        fs::remove_dir_all(folder).unwrap();
    }
}
