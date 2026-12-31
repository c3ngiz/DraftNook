//! The endpoint `/mcp/script`: one tool to look and one to edit. Agents pay for each word that
//! they read or write, and lines need far fewer words than JSON.
//!
//! `parse` splits a script into lines and words, `props` gives the words a meaning, `layers`
//! and `commands` change the design, `files` reads files before that, `look` answers questions,
//! `lines` writes layers in the same words, and `help` has the texts for agents.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::Value;

use self::files::Files;
use self::layers::creates_layer;
use self::lines::ranges;
use self::parse::{Fault, Line, Read, parse, words};
use self::props::{Context, Keys, Styles};
use crate::ids;
use crate::queue::Design;
use crate::read::{self, find};

mod commands;
mod files;
pub(crate) mod help;
mod layers;
mod lines;
mod look;
mod parse;
mod props;

pub(crate) use look::look;

/// What an agent gets back.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    pub text: String,
    /// As PNG.
    pub pictures: Vec<Vec<u8>>,
    pub is_error: bool,
}

/// The requests of the single tools. They check everything, so nothing here has to.
fn request<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| error.to_string())
}

/// A script with all its files, before the app has anything to do with it.
pub(crate) struct Prepared {
    lines: Read<Vec<Line>>,
    files: Files,
}

impl Prepared {
    /// Can take a while. `folder` has the files that the script names.
    pub fn read(script: &str, folder: Option<&Path>) -> Self {
        let lines = parse(script);
        let files = match &lines {
            Ok(lines) => Files::read(lines, folder),
            Err(_) => Files::default(),
        };
        Self { lines, files }
    }

    /// One undo step for the user, however many lines there are.
    pub fn run(self, design: &mut Design) -> Answer {
        let lines = match self.lines {
            Ok(lines) => lines,
            Err(fault) => {
                let line = fault.line.unwrap_or(1);
                return Answer {
                    text: format!("nothing applied\nline {line} failed: {}", fault.text),
                    is_error: true,
                    ..Answer::default()
                };
            }
        };
        let earlier = design.changes.len();
        let start = design.editor.mark();
        let start_position = design.editor.position();
        let is_atomic = lines.iter().any(|line| line.text == ATOMIC);
        let mut script = Script {
            design,
            files: &self.files,
            styles: Styles::new(),
            state: State::default(),
            start: start_position,
            is_atomic,
            started: Instant::now(),
            is_stopped: false,
            done: 0,
            failed: vec![],
        };
        script.run(&lines);
        let is_undone = script.done == 0 || is_atomic && !script.failed.is_empty();
        let answer = script.answer(is_undone);
        if is_undone {
            design.editor.rewind_agent(&start);
            design.changes.truncate(earlier);
        }
        let mut changes = design.changes.split_off(earlier).into_iter();
        if let Some(first) = changes.next() {
            design.editor.join_agent(&start);
            let mut layers = first.layers;
            let mut others = 0;
            for change in changes {
                layers.extend(change.layers);
                others += 1;
            }
            let mut known = BTreeSet::new();
            layers.retain(|id| known.insert(*id));
            let text = match others {
                0 => first.text,
                1 => format!("{} and 1 more change", first.text),
                _ => format!("{} and {others} more changes", first.text),
            };
            design.record(text, layers);
        }
        answer
    }
}

/// The line that lets a script change everything or nothing.
const ATOMIC: &str = "all_or_nothing";

/// The window stands still while a script runs. The agent also gives up when the queue does.
const PATIENCE: Duration = Duration::from_secs(5);

/// A script while it runs.
struct Script<'a, 'd> {
    design: &'a mut Design<'d>,
    files: &'a Files,
    styles: Styles,
    state: State,
    /// The position in the history before the script.
    start: u64,
    is_atomic: bool,
    started: Instant,
    /// Whether the remaining lines do not matter any more.
    is_stopped: bool,
    /// How many parts have worked, without styles, because these change nothing.
    done: usize,
    failed: Vec<Failure>,
}

/// What the lines above have left for those below, and for the answer.
#[derive(Default)]
struct State {
    keys: Keys,
    /// All `on` lines of each layer until now.
    interactions: BTreeMap<String, Vec<Value>>,
    /// The new layers in the order of the script.
    made: Vec<String>,
    /// The layers that came out of files.
    contents: Vec<String>,
    touched: Vec<String>,
    notes: Vec<String>,
    pictures: Vec<Vec<u8>>,
}

struct Failure {
    line: usize,
    text: String,
    help: Option<&'static str>,
}

/// What can happen together, in one step.
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Style,
    Layer,
    Change,
    Command,
}

impl Sort {
    fn of(line: &Line) -> Self {
        let word = line.first_word();
        let mut letters = word.chars();
        match letters.next() {
            Some('.') if letters.next().is_some_and(char::is_alphabetic) => Self::Style,
            Some('@' | '0'..='9') => Self::Change,
            _ if creates_layer(word) => Self::Layer,
            _ => Self::Command,
        }
    }
}

impl Script<'_, '_> {
    fn run(&mut self, lines: &[Line]) {
        let lines: Vec<_> = lines
            .iter()
            .filter(|line| line.text != ATOMIC)
            .cloned()
            .collect();
        for group in lines.chunk_by(|a, b| {
            let sort = Sort::of(a);
            sort == Sort::of(b) && matches!(sort, Sort::Layer | Sort::Change)
        }) {
            self.parts(Sort::of(&group[0]), group);
            if self.is_stopped {
                return;
            }
        }
    }

    /// Together, lines are much faster. But one mistake stops all of them, so this looks for it
    /// in both halves.
    fn parts(&mut self, sort: Sort, lines: &[Line]) {
        let [first, others @ ..] = lines else { return };
        if self.is_stopped {
            return;
        }
        if self.started.elapsed() > PATIENCE {
            let text = "the script takes too long, so nothing from this line on has happened; send \
                        the rest as another script";
            self.failed.push(failure(first, text.into()));
            self.is_stopped = true;
            return;
        }
        match self.attempt(|script| script.group(sort, lines)) {
            Ok(()) if sort != Sort::Style => self.done += lines.len(),
            Ok(()) => {}
            Err(fault) if others.is_empty() => {
                self.failed.push(failure(first, fault));
                self.is_stopped = self.is_atomic;
            }
            Err(_) => {
                let (first, second) = lines.split_at(lines.len() / 2);
                self.parts(sort, first);
                self.parts(sort, second);
            }
        }
        // Its properties are indented, but parts of their own.
        if first.first_word() == "component" {
            for inside in first.inside.chunks(1) {
                self.parts(Sort::Command, inside);
            }
        }
    }

    /// Does everything, or leaves no trace.
    fn attempt(&mut self, work: impl FnOnce(&mut Self) -> Read<()>) -> Read<()> {
        let mark = self.design.editor.mark();
        let changes = self.design.changes.len();
        let keys = self.state.keys.clone();
        let interactions = self.state.interactions.clone();
        let state = &self.state;
        // The lists only grow, and can be long.
        let [made, contents, touched, notes] =
            [&state.made, &state.contents, &state.touched, &state.notes].map(Vec::len);
        let pictures = state.pictures.len();
        work(self).map_err(|mut fault| {
            fault.text = self.with_names(&without_tools(&fault.text));
            self.design.editor.rewind_agent(&mark);
            self.design.changes.truncate(changes);
            let state = &mut self.state;
            (state.keys, state.interactions) = (keys, interactions);
            state.made.truncate(made);
            state.contents.truncate(contents);
            state.touched.truncate(touched);
            state.notes.truncate(notes);
            state.pictures.truncate(pictures);
            fault
        })
    }

    fn group(&mut self, sort: Sort, lines: &[Line]) -> Read<()> {
        match sort {
            Sort::Layer => self.create(lines, None, None),
            Sort::Change => self.change(lines),
            Sort::Style => lines.iter().try_for_each(|line| self.style(line)),
            Sort::Command => lines.iter().try_for_each(|line| self.command(line)),
        }
    }

    fn style(&mut self, line: &Line) -> Read<()> {
        if let Some(inside) = line.inside.first() {
            return Err(Fault::from("a style takes no indented lines").at(inside));
        }
        let words = words(&line.text)?;
        let style = self.context().read(&words[1..])?;
        style.check_no_values()?;
        self.styles.insert(words[0][1..].to_owned(), style);
        Ok(())
    }

    fn context(&self) -> Context<'_> {
        Context {
            document: self.design.editor.document(),
            keys: &self.state.keys,
            styles: &self.styles,
        }
    }

    fn has_changed(&self) -> bool {
        self.design.editor.position() != self.start
    }

    /// The agent knows `@card`, and not the ID of a layer that is gone again.
    fn with_names(&self, text: &str) -> String {
        let is_part = |c: char| c.is_alphanumeric() || "_@#.".contains(c);
        let ids = self.state.keys.ids.iter();
        let names: BTreeMap<_, _> = ids.map(|(name, id)| (id.as_str(), name)).collect();
        let mut all = String::new();
        let mut rest = text;
        while !rest.is_empty() {
            let first = is_part(rest.chars().next().unwrap_or_default());
            let end = rest.find(|c| is_part(c) != first).unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            // A dot can also end the sentence.
            let bare = word.trim_end_matches('.');
            match names.get(bare) {
                Some(name) => {
                    all += &format!("@{name}{}", &word[bare.len()..]);
                }
                None => all += word,
            }
            rest = after;
        }
        all
    }

    fn note_missing(&mut self, missing: Vec<String>) {
        if !missing.is_empty() {
            let missing = missing.join(", ");
            self.state
                .notes
                .push(format!("svg features not supported: {missing}"));
        }
    }

    fn warn_about_fonts(&mut self, layers: &[String]) {
        let layers: Vec<_> = layers.iter().filter_map(|id| ids::read_layer(id)).collect();
        let answer = read::outcome_ids(self.design, &layers, 0);
        let mut warnings: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (id, warning) in answer["warnings"].as_object().into_iter().flatten() {
            let warning = warning.as_str().unwrap_or_default();
            warnings.entry(warning).or_default().push(id.clone());
        }
        for (warning, mut ids) in warnings {
            ids.sort_by_key(|id| id.parse::<u64>().ok());
            let note = format!("{}: {warning}", ranges(&ids));
            self.state.notes.push(note);
        }
    }

    /// With `is_undone`, the design is as before.
    fn answer(mut self, is_undone: bool) -> Answer {
        let mut lines: Vec<_> = self
            .failed
            .iter()
            .map(|failure| format!("line {} failed: {}", failure.line, failure.text))
            .collect();
        let is_error = !lines.is_empty();
        let mut pictures = vec![];
        let keys = self.state.keys.ids.iter();
        let keys: String = keys.map(|(name, id)| format!(" @{name}={id}")).collect();
        if is_undone && is_error {
            lines.insert(0, "nothing applied".to_owned());
        } else {
            if is_error {
                let ids = if keys.is_empty() {
                    ""
                } else {
                    " (IDs instead of @keys)"
                };
                lines.push(format!(
                    "all other lines applied; send only the corrected ones{ids}"
                ));
            }
            let mut done = "ok".to_owned();
            // A later line can have deleted some of them.
            let exists = |id: &String| find(self.design, id).is_ok();
            let made: Vec<_> = self
                .state
                .made
                .iter()
                .filter(|id| exists(id))
                .cloned()
                .collect();
            if !made.is_empty() {
                done += &format!(" {}", ranges(&made));
            }
            if !self.state.contents.is_empty() {
                done += &format!("; file contents {}", ranges(&self.state.contents));
            }
            lines.push(done + &keys);
            lines.append(&mut self.state.notes);
            let touched = self.state.touched.iter();
            let touched = touched
                .filter_map(|id| find(self.design, id).ok())
                .collect();
            // A "check" in the script has already named some of them.
            let mut problems = look::new_problems(self.design, &touched);
            problems.retain(|problem| {
                !lines
                    .iter()
                    .any(|text| text.lines().any(|line| line == problem))
            });
            lines.extend(problems);
            pictures = self.state.pictures;
        }
        let mut topics = vec![];
        for topic in self.failed.iter().filter_map(|failure| failure.help) {
            if !topics.contains(&topic) {
                topics.push(topic);
            }
        }
        lines.extend(topics.into_iter().map(str::to_owned));
        Answer {
            text: lines.join("\n"),
            pictures,
            is_error,
        }
    }
}

fn failure(part: &Line, fault: Fault) -> Failure {
    let line = fault.line.unwrap_or(part.number);
    let mut text = fault.text;
    let is_block = creates_layer(part.first_word()) || matches!(part.first_word(), "in" | "vars");
    if is_block && !part.inside.is_empty() {
        let end = part.end();
        text += &format!("; send the block of lines {}-{end} again", part.number);
    }
    let command = line_in(part, line).unwrap_or(part).first_word();
    // The help says nothing about a wrong ID.
    let help = match text.starts_with("There is no layer") || text.contains("not defined above") {
        true => None,
        false => help::about(command),
    };
    Failure { line, text, help }
}

fn line_in(part: &Line, number: usize) -> Option<&Line> {
    if part.number == number {
        return Some(part);
    }
    part.inside.iter().find_map(|line| line_in(line, number))
}

/// The single tools name each other in their errors. Here, they are commands.
fn without_tools(text: &str) -> String {
    const WORDS: [(&str, &str); 11] = [
        ("Nothing was changed. ", ""),
        ("Nothing was created. ", ""),
        ("Nothing was undone. ", ""),
        ("Use create_component first", "Write \"component ID\" first"),
        ("Use get_layers.", "Look at the tree."),
        ("Use list_pages.", "Look at the pages."),
        ("Use list_components.", "Look at the components."),
        (
            "Use list_variables or list_styles.",
            "Look at the vars and styles.",
        ),
        ("Use list_variables.", "Look at the vars."),
        ("Use list_styles.", "Look at the styles."),
        ("use import_svg for an SVG", "use svg or file for an SVG"),
    ];
    let start = text.to_owned();
    WORDS
        .iter()
        .fold(start, |text, (from, to)| text.replace(from, to))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use draftnook_doc::Document;
    use draftnook_editor::{Command, Editor};

    use super::*;
    use crate::queue::Change;

    fn run(editor: &mut Editor, script: &str) -> (Answer, Vec<Change>) {
        let mut design = Design::new(editor, "Test");
        let answer = Prepared::read(script, None).run(&mut design);
        (answer, design.changes)
    }

    fn names(editor: &Editor) -> Vec<String> {
        let nodes = editor.document().nodes();
        nodes.map(|(_, node)| node.name.clone()).collect()
    }

    #[test]
    fn a_script_is_one_step_for_the_user() {
        let mut editor = Editor::new(Document::new());
        let script = "frame @a : A\nrect : B\nvars T\n n 4\nchart line #F00 values=1,2 in=@a : C\n\
                      @a radius=$n\n9999 #FFF";
        let (answer, changes) = run(&mut editor, script);
        assert!(answer.is_error, "the last line is wrong");
        let [change] = &changes[..] else {
            panic!("{changes:?}");
        };
        assert_eq!(change.text, "Created 2 layers and 4 more changes");
        assert_eq!(change.step, editor.position());
        assert_eq!(names(&editor)[..3], ["A", "B", "C"]);
        editor.run(Command::Undo);
        assert!(names(&editor).is_empty());
        assert!(editor.document().collections().is_empty());
        editor.run(Command::Redo);
        assert_eq!(names(&editor)[..3], ["A", "B", "C"]);

        // The agent takes back all of it as well.
        let (answer, changes) = run(&mut editor, "undo\nrect : D");
        assert!(!answer.is_error, "{}", answer.text);
        assert_eq!(changes.len(), 1);
        assert_eq!(names(&editor), ["D"]);
    }

    #[test]
    fn a_script_without_a_change_leaves_no_trace() {
        let mut editor = Editor::new(Document::new());
        run(&mut editor, "rect : A");
        editor.run(Command::Undo);
        for script in [
            "all_or_nothing\nrect : B\nrect : C\nfrme",
            "rect : B\n rect : C",
            "rect\n* 1\n  rect",
            "check",
        ] {
            let (_, changes) = run(&mut editor, script);
            assert!(changes.is_empty(), "{script}");
            assert!(names(&editor).is_empty(), "{script}");
        }
        // What the user has undone is still there.
        editor.run(Command::Redo);
        assert_eq!(names(&editor), ["A"]);
    }

    #[test]
    fn a_long_script_with_mistakes_is_still_fast() {
        let mut editor = Editor::new(Document::new());
        let mut lines = vec!["rect 1,2,3,4 #FFF : R"; 2000];
        lines[700] = "rect 1,2,3,4 nonsense";
        lines[1500] = "rect 1,2,3,4 .no";
        let (answer, changes) = run(&mut editor, &lines.join("\n"));
        assert!(
            answer.text.starts_with("line 701 failed"),
            "{}",
            answer.text
        );
        assert!(
            answer.text.contains("\nline 1501 failed"),
            "{}",
            answer.text
        );
        assert_eq!((changes.len(), names(&editor).len()), (1, 1998));
    }

    #[test]
    fn errors_use_the_names_from_the_script() {
        let mut editor = Editor::new(Document::new());
        let (answer, _) = run(
            &mut editor,
            "text @label : A\n@label #FFF\nprop @label text B",
        );
        let id = answer
            .text
            .split("@label=")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap();
        let (answer, _) = run(&mut editor, &format!("rect @x : A\nmove @x {id}"));
        assert!(answer.text.contains("line 2 failed"), "{}", answer.text);
        let (answer, _) = run(
            &mut editor,
            "all_or_nothing\nframe @card : Card\n@card points=5",
        );
        assert!(
            answer.text.contains("Layer @card \"Card\""),
            "{}",
            answer.text
        );
    }
}
