//! The endpoint `/mcp/script`: one tool to look and one to edit. Agents pay for each word that
//! they read or write, and lines need far fewer words than JSON.
//!
//! `parse` splits a script into lines and words, `props` gives the words a meaning, `layers`
//! and `commands` change the design, `files` reads files before that, `look` answers questions,
//! `lines` writes layers in the same words, `fold` puts similar ones together, and `help` has the texts for agents.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::Value;

use self::files::Files;
use self::layers::creates_layer;
use self::lines::ranges;
use self::parse::{Fault, Line, Parsed, Read, parse, words};
use self::props::{Context, Keys, Styles, shorter};
use crate::ids;
use crate::queue::Design;
use crate::read::{self, find};

mod commands;
mod files;
mod fold;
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
    script: Read<Parsed>,
    files: Files,
}

impl Prepared {
    /// Can take a while. `folder` has the files that the script names.
    pub fn read(script: &str, folder: Option<&Path>) -> Self {
        let script = parse(script);
        let files = match &script {
            Ok(script) => Files::read(&script.lines, folder),
            Err(_) => Files::default(),
        };
        Self { script, files }
    }

    /// One undo step for the user, however many lines there are.
    pub fn run(self, design: &mut Design) -> Answer {
        let Parsed { lines, notes } = match self.script {
            Ok(script) => script,
            Err(fault) => {
                let line = fault.line.map_or(1, |line| line.row.unwrap_or(line.number));
                return Answer {
                    text: format!("nothing applied\nline {line}: {}", fault.text),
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
            state: State {
                notes,
                ..State::default()
            },
            start: start_position,
            is_atomic,
            started: Instant::now(),
            is_stopped: false,
            done: 0,
            failed: vec![],
        };
        script.run(&lines);
        let has_faults = !script.failed.is_empty() || !script.state.faults.is_empty();
        let is_undone = script.done == 0 || is_atomic && has_faults;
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
    /// Everything that each layer with an `on` line does, and whether this script says so.
    interactions: BTreeMap<String, Vec<(Value, bool)>>,
    /// The new layers in the order of the script.
    made: Vec<String>,
    /// The layers that came out of files.
    contents: Vec<String>,
    touched: Vec<String>,
    /// Those that only got other interactions.
    linked: Vec<String>,
    notes: Vec<String>,
    pictures: Vec<Vec<u8>>,
    /// Words that were left out. The rest of their lines has worked.
    faults: Vec<Fault>,
    /// Which layer a line has made, by the place of the line.
    places: BTreeMap<usize, String>,
}

/// A line that was left out.
struct Failure {
    fault: Fault,
    /// The place of the line around it, and how many layers are before it in there.
    around: Option<(usize, usize)>,
    help: Option<String>,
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
            _ if creates_layer(line) => Self::Layer,
            Some('@' | '\'' | '"' | '0'..='9') => Self::Change,
            _ => Self::Command,
        }
    }
}

impl Script<'_, '_> {
    fn run(&mut self, lines: &[Line]) {
        let lines: Vec<_> = lines
            .iter()
            .filter(|line| line.text != ATOMIC && line.first_word() != "dir")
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
        if self.is_stopped || self.is_too_late(first) {
            return;
        }
        match self.attempt(|script| script.group(sort, lines)) {
            Ok(()) if sort != Sort::Style => self.done += lines.len(),
            Ok(()) => {}
            Err(fault) if others.is_empty() => {
                self.repair(sort, first, fault);
                self.is_stopped |= self.is_atomic;
            }
            Err(_) => {
                let (first, second) = lines.split_at(lines.len() / 2);
                self.parts(sort, first);
                self.parts(sort, second);
            }
        }
        self.is_stopped |= self.is_atomic && !self.state.faults.is_empty();
        // Its properties are inside, but parts of their own.
        if first.first_word() == "component" {
            for inside in first.inside.chunks(1) {
                self.parts(Sort::Command, inside);
            }
        }
    }

    fn is_too_late(&mut self, line: &Line) -> bool {
        if self.started.elapsed() <= PATIENCE {
            return false;
        }
        let text = "the script takes too long, so nothing from this line on has happened; send \
                    the rest as another script";
        self.failed.push(failure(line, line, text.into()));
        self.is_stopped = true;
        true
    }

    /// Does the line without those lines inside that have a mistake. So one wrong word does not
    /// cost a whole screen.
    fn repair(&mut self, sort: Sort, whole: &Line, mut fault: Fault) {
        let can_lose = sort == Sort::Layer || matches!(whole.first_word(), "in" | "vars");
        let mut line = whole.clone();
        let mut lost: Vec<Fault> = vec![];
        loop {
            let is_known = |place: &parse::Place| line.find(place.order).is_some();
            let place = fault.line.filter(is_known).map(|place| place.order);
            let place = match place {
                Some(order) => order,
                None if can_lose && !line.inside.is_empty() => self.blame(sort, &line),
                None => line.order,
            };
            let found = line.find(place).unwrap_or(&line);
            fault = fault_at(fault, found);
            let is_whole = place == line.order;
            lost.push(fault);
            if is_whole || !can_lose || self.is_atomic {
                break;
            }
            line = line.without(place);
            // Without its lines, such a command does nothing.
            if sort == Sort::Command && line.inside.is_empty() {
                break;
            }
            if self.is_too_late(whole) {
                return;
            }
            match self.attempt(|script| script.group(sort, std::slice::from_ref(&line))) {
                Ok(()) => {
                    self.done += 1;
                    break;
                }
                Err(next) => fault = next,
            }
        }
        self.failed
            .extend(lost.into_iter().map(|fault| failure(whole, &line, fault)));
    }

    /// The first line that makes the whole fail. An error of the document does not say which
    /// one it means.
    fn blame(&mut self, sort: Sort, line: &Line) -> usize {
        let orders = line.orders();
        let (mut good, mut bad) = (None, orders.len() - 1);
        while good.map_or(0, |good| good + 1) < bad {
            let middle = good.map_or(0, |good: usize| good + 1).midpoint(bad);
            let part = line.until(orders[middle]);
            let works = || Fault::from("");
            let tried = self.attempt(|script| {
                script.group(sort, std::slice::from_ref(&part))?;
                Err(works())
            });
            match tried == Err(works()) {
                true => good = Some(middle),
                false => bad = middle,
            }
        }
        orders[bad]
    }

    /// Does everything, or leaves no trace.
    fn attempt(&mut self, work: impl FnOnce(&mut Self) -> Read<()>) -> Read<()> {
        let mark = self.design.editor.mark();
        let changes = self.design.changes.len();
        let keys = self.state.keys.clone();
        let interactions = self.state.interactions.clone();
        let state = &self.state;
        // The lists only grow, and can be long.
        let [made, contents, touched, linked, notes] = [
            &state.made,
            &state.contents,
            &state.touched,
            &state.linked,
            &state.notes,
        ]
        .map(Vec::len);
        let (pictures, faults) = (state.pictures.len(), state.faults.len());
        work(self).map_err(|mut fault| {
            fault.text = self.with_names(&without_tools(&fault.text));
            self.design.editor.rewind_agent(&mark);
            self.design.changes.truncate(changes);
            let state = &mut self.state;
            (state.keys, state.interactions) = (keys, interactions);
            state.made.truncate(made);
            state.contents.truncate(contents);
            state.touched.truncate(touched);
            state.linked.truncate(linked);
            state.faults.truncate(faults);
            state.notes.truncate(notes);
            state.pictures.truncate(pictures);
            fault
        })
    }

    fn group(&mut self, sort: Sort, lines: &[Line]) -> Read<()> {
        if let Some(fault) = lines.iter().find_map(Line::first_fault) {
            return Err(fault);
        }
        match sort {
            Sort::Layer => self.create_placed(lines),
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
        let (mut style, mut faults) = self.context().read_some(&words[1..]);
        faults.extend(style.drop_values());
        self.leave_out(line, faults);
        self.styles.insert(words[0][1..].to_owned(), style);
        Ok(())
    }

    /// Remembers what is wrong with some words of a line.
    fn leave_out(&mut self, line: &Line, faults: Vec<String>) {
        let faults = faults.into_iter().map(|text| Fault::from(text).at(line));
        self.state.faults.extend(faults);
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
        let mut lines = self.mistakes(is_undone);
        let is_error = !lines.is_empty();
        let mut pictures = vec![];
        if is_undone && is_error {
            lines.insert(0, "nothing applied".to_owned());
        } else {
            let keys = self.state.keys.ids.iter();
            let keys: String = keys.map(|(name, id)| format!(" @{name}={id}")).collect();
            // A later line can have deleted some of them.
            let exists = |id: &&String| find(self.design, id).is_ok();
            let made: Vec<_> = self.state.made.iter().filter(exists).cloned().collect();
            let mut done = "ok".to_owned();
            if !made.is_empty() {
                done += &format!(" {}", ranges(&made));
            }
            if !self.state.contents.is_empty() {
                done += &format!(", files {}", ranges(&self.state.contents));
            }
            done += &keys;
            if is_error {
                done = format!("all else {done}; send only what is missing");
                if !keys.is_empty() {
                    done += ", with IDs instead of @names";
                }
            }
            lines.push(done);
            lines.append(&mut self.state.notes);
            let layers = |ids: &[String]| -> BTreeSet<_> {
                let ids = ids.iter().filter_map(|id| find(self.design, id).ok());
                ids.collect()
            };
            let touched = layers(&self.state.touched);
            let linked = layers(&self.state.linked);
            let problems = look::new_problems(self.design, &touched, &linked);
            // A "check" in the script has already named some of them.
            let is_new = |problem: &String| {
                let mut known = lines.iter().flat_map(|text| text.lines());
                !known.any(|line| line == problem)
            };
            let problems: Vec<_> = problems.into_iter().filter(is_new).collect();
            lines.extend(problems);
            pictures = self.state.pictures;
        }
        Answer {
            text: lines.join("\n"),
            pictures,
            is_error,
        }
    }

    /// One line for each distinct mistake (grouping repeated causes), and below them how to write
    /// these commands.
    fn mistakes(&self, is_undone: bool) -> Vec<String> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Outcome {
            Undone,
            DoneBut,
            Skipped,
        }

        struct Entry {
            place: Option<parse::Place>,
            outcome: Outcome,
            cause: String,
            layer: Option<String>,
            around: Option<(String, usize)>,
            count: usize,
        }

        let faults = self.state.faults.iter().map(|fault| {
            let place = fault.line;
            let layer = place
                .filter(|_| !is_undone)
                .and_then(|place| self.state.places.get(&place.order))
                .cloned();
            let outcome = if is_undone {
                Outcome::Undone
            } else {
                Outcome::DoneBut
            };
            Entry {
                place,
                outcome,
                cause: fault.text.clone(),
                layer,
                around: None,
                count: 1,
            }
        });
        let failed = self.failed.iter().map(|failure| {
            let around = failure
                .around
                .filter(|_| !is_undone)
                .and_then(|(order, index)| {
                    let id = self.state.places.get(&order)?;
                    Some((id.clone(), index))
                });
            Entry {
                place: failure.fault.line,
                outcome: Outcome::Skipped,
                cause: failure.fault.text.clone(),
                layer: None,
                around,
                count: 1,
            }
        });

        // First collapse repeated rows of the same `*` template block.
        let mut collapsed: Vec<Entry> = vec![];
        for entry in faults.chain(failed) {
            let number = |place: Option<parse::Place>| place.map(|place| place.number);
            let same = collapsed.iter_mut().find(|other| {
                number(other.place) == number(entry.place)
                    && other.outcome == entry.outcome
                    && shared_cause(&other.cause) == shared_cause(&entry.cause)
            });
            match same {
                Some(other) => other.count += 1,
                None => collapsed.push(entry),
            }
        }
        collapsed.sort_by_key(|entry| entry.place.map(|place| place.order));

        // Then group distinct lines that failed with the exact same underlying cause.
        let mut groups: Vec<(Outcome, String, Vec<Entry>)> = vec![];
        for entry in collapsed {
            let key = shared_cause(&entry.cause).to_owned();
            let same = groups
                .iter_mut()
                .find(|(outcome, cause, _)| *outcome == entry.outcome && *cause == key);
            match same {
                Some((_, _, items)) => items.push(entry),
                None => groups.push((entry.outcome, key, vec![entry])),
            }
        }

        let line_of = |entry: &Entry| {
            entry.place.map_or(1, |place| match entry.count {
                1 => place.row.unwrap_or(place.number),
                _ => place.number,
            })
        };

        let mut lines = vec![];
        for (outcome, cause, items) in groups {
            if let [entry] = &items[..] {
                let line = line_of(entry);
                let cause = if entry.count > 1 {
                    cause.as_str()
                } else {
                    entry.cause.as_str()
                };
                let times = if entry.count > 1 {
                    format!(" ({} times)", entry.count)
                } else {
                    String::new()
                };
                let text = match outcome {
                    Outcome::Undone => format!("line {line} {cause}{times}"),
                    Outcome::DoneBut => {
                        let layer = entry
                            .layer
                            .as_ref()
                            .map_or(String::new(), |id| format!(" (layer {id})"));
                        format!("line {line}{layer} done, but {cause}{times}")
                    }
                    Outcome::Skipped => {
                        let around = entry.around.as_ref().map_or(String::new(), |(id, index)| {
                            format!("; its place is: in {id} {index}")
                        });
                        format!("line {line} skipped: {cause}{around}{times}")
                    }
                };
                lines.push(text);
                continue;
            }

            let line_list = format_line_numbers(
                &items
                    .iter()
                    .map(|entry| (line_of(entry), entry.count))
                    .collect::<Vec<_>>(),
            );
            match outcome {
                Outcome::Undone => lines.push(format!("lines {line_list}: {cause}")),
                Outcome::DoneBut => {
                    let layer_ids: Vec<_> = items
                        .iter()
                        .filter_map(|entry| entry.layer.clone())
                        .collect();
                    let layers = if layer_ids.is_empty() {
                        String::new()
                    } else {
                        format!(" (layers {})", ranges(&layer_ids))
                    };
                    lines.push(format!("lines {line_list}{layers} done, but {cause}"));
                }
                Outcome::Skipped => {
                    let places: Vec<_> = items
                        .iter()
                        .filter_map(|entry| {
                            let (id, index) = entry.around.as_ref()?;
                            Some((line_of(entry), id.as_str(), *index))
                        })
                        .collect();
                    let all_same_place = places.len() == items.len()
                        && places.first().is_some_and(|(_, id, idx)| {
                            places
                                .iter()
                                .all(|(_, o_id, o_idx)| o_id == id && o_idx == idx)
                        });
                    if all_same_place && let Some((_, id, index)) = places.first() {
                        lines.push(format!(
                            "lines {line_list} skipped: {cause}; its place is: in {id} {index}"
                        ));
                    } else {
                        lines.push(format!("lines {line_list} skipped: {cause}"));
                        if !places.is_empty() {
                            let summary: Vec<_> = places
                                .into_iter()
                                .map(|(line, id, index)| format!("line {line}: in {id} {index}"))
                                .collect();
                            lines.push(format!(" places: {}", summary.join("; ")));
                        }
                    }
                }
            }
        }
        for help in self
            .failed
            .iter()
            .filter_map(|failure| failure.help.clone())
        {
            if !lines.contains(&help) {
                lines.push(help);
            }
        }
        lines
    }
}

/// Strips a leading `"Layer Name": ` prefix added by `write::prepare` so identical mistakes on
/// differently named layers still group together.
fn shared_cause(cause: &str) -> &str {
    cause
        .strip_prefix('"')
        .and_then(|rest| rest.split_once("\": "))
        .filter(|(name, _)| !name.contains('\n'))
        .map_or(cause, |(_, tail)| tail)
}

/// Formats script line numbers compactly, collapsing contiguous runs of 3+ plain numbers.
fn format_line_numbers(items: &[(usize, usize)]) -> String {
    let mut parts = vec![];
    let mut i = 0;
    while i < items.len() {
        let (start, count) = items[i];
        if count > 1 {
            parts.push(format!("{start} ({count} times)"));
            i += 1;
            continue;
        }
        let mut end = start;
        let mut j = i + 1;
        while j < items.len() && items[j].1 == 1 && items[j].0 == end + 1 {
            end = items[j].0;
            j += 1;
        }
        if j - i >= 3 {
            parts.push(format!("{start}..{end}"));
            i = j;
        } else {
            parts.push(start.to_string());
            i += 1;
        }
    }
    parts.join(", ")
}

fn fault_at(mut fault: Fault, line: &Line) -> Fault {
    fault.line = Some(line.place());
    fault
}

/// `rest` is what remains of `whole` without the lines that were left out.
fn failure(whole: &Line, rest: &Line, fault: Fault) -> Failure {
    let fault = fault.at(whole);
    let order = fault.line.map_or(whole.order, |line| line.order);
    let around = whole.around(order).and_then(|around| {
        let rest = rest.find(around.order)?;
        let before = rest.inside.iter().filter(|line| line.order < order);
        let layers = before.filter(|line| line.first_word() != "on");
        Some((around.order, layers.count()))
    });
    let command = whole.find(order).unwrap_or(whole).first_word();
    // Other mistakes already say what is wrong. Only a wrong form needs an explanation.
    const FORMS: [&str; 7] = [
        "cannot read",
        "is missing",
        "at least",
        "missing field",
        "unknown",
        "there is no command",
        "use: ",
    ];
    let is_form = FORMS.iter().any(|form| fault.text.contains(form));
    let help = is_form.then(|| help::about(command)).flatten();
    Failure {
        fault,
        around,
        help,
    }
}

/// The single tools name each other in their errors. Here, they are commands.
fn without_tools(text: &str) -> String {
    const WORDS: [(&str, &str); 12] = [
        (
            "the ID of a color variable, or none",
            "$variable, linear(180,#FFF,#000) or none",
        ),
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
    let unknown = text.strip_prefix("unknown variant `");
    let start = match unknown.and_then(|text| text.split_once('`')) {
        Some((word, _)) => format!("{word}: {}", shorter(text)),
        None => text.to_owned(),
    };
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
            "all_or_nothing\nrect : B\n rect : C",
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
        lines[700] = "nonsense";
        lines[1500] = "move 1";
        let (answer, changes) = run(&mut editor, &lines.join("\n"));
        assert!(
            answer.text.starts_with("line 701 skipped"),
            "{}",
            answer.text
        );
        assert!(
            answer.text.contains("\nline 1501 skipped"),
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
        let id = answer.text.split("@label=").nth(1).unwrap();
        let id = id.split([';', '\n']).next().unwrap();
        let (answer, _) = run(&mut editor, &format!("rect @x : A\nmove @x {id}"));
        assert!(answer.text.contains("line 2 skipped"), "{}", answer.text);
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
