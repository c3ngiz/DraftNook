//! Writing directly on the canvas: the caret, the selected part and the keys.

use std::ops::Range;
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, Point, Rect, Vec2};
use draftnook_doc::{Document, DocumentKind, NodeId, NodeKind, Op, Prop, TextContent};
use draftnook_scene::{Scene, SceneItem};
use draftnook_text::{TextLayout, caret};

use crate::Editor;
use crate::gesture::add_hidden_part;

/// How long the name of a layer gets that is taken from its text.
const NAME_LENGTH: usize = 40;

/// Exists while someone types into a text layer. Positions are bytes of the text.
#[derive(Debug, Clone)]
pub(crate) struct Typing {
    node: NodeId,
    /// Which text of the layer, see `NodeKind::texts`.
    part: usize,
    /// The selected part lies between the anchor, where it started, and the caret.
    caret: usize,
    anchor: usize,
    /// Up and down keep to this place, also across shorter lines.
    goal: Option<f64>,
    /// The text before. If it is the same at the end, nothing has happened.
    original: String,
    /// The undo step that everything typed goes into. See `History::position`.
    step: Option<u64>,
    /// Undo inside the text, word by word.
    undo: Vec<State>,
    redo: Vec<State>,
    last: Option<Kind>,
    /// Whether the mouse button is held to select.
    selecting: bool,
    /// Unfinished characters of an input method, like an accent that waits for its
    /// letter. They are shown, but not part of the document yet.
    composition: String,
}

#[derive(Debug, Clone)]
struct State {
    text: String,
    caret: usize,
    anchor: usize,
}

/// Changes of the same kind that follow each other are one step inside the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Insert,
    Delete,
}

/// Where the caret goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    Start,
    End,
}

/// What the canvas shows while someone types, in coordinates of the layer.
#[derive(Debug, Clone, PartialEq)]
pub struct TextCursor {
    pub transform: Affine,
    pub caret: Rect,
    pub selection: Vec<Rect>,
    /// Where to underline text that is not finished yet.
    pub composition: Vec<Rect>,
}

impl Editor {
    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub(crate) fn typing_node(&self) -> Option<NodeId> {
        self.typing.as_ref().map(|typing| typing.node)
    }

    /// Which of its texts that is, see `NodeKind::texts`.
    pub(crate) fn typing_part(&self) -> Option<usize> {
        self.typing.as_ref().map(|typing| typing.part)
    }

    /// Starts typing at the end of the text. `is_new` is for a layer that the last undo
    /// step has created: it becomes one step with everything that is typed.
    pub(crate) fn type_into(&mut self, node: NodeId, is_new: bool) {
        self.type_into_part(node, 0, is_new);
    }

    pub(crate) fn type_into_part(&mut self, node: NodeId, part: usize, is_new: bool) {
        self.finish_typing();
        let Some(content) = self.text_part(node, part) else {
            return;
        };
        let original = content.text.clone();
        self.typing = Some(Typing {
            node,
            part,
            caret: original.len(),
            anchor: original.len(),
            goal: None,
            original,
            step: is_new.then(|| self.position()),
            undo: vec![],
            redo: vec![],
            last: None,
            selecting: false,
            composition: String::new(),
        });
        self.selection = vec![node];
        if self.is_truncated(node) {
            self.refresh();
        }
    }

    fn is_truncated(&self, node: NodeId) -> bool {
        self.text(node).is_some_and(|text| text.max_lines.is_some())
    }

    /// A text that is being edited is shown completely, even if it is too long otherwise.
    pub(crate) fn build_scene(&self, document: &Document) -> Arc<Scene> {
        let node = self.typing_node().filter(|node| self.is_truncated(*node));
        let full = node.and_then(|id| {
            let mut kind = document.node(id)?.kind.clone();
            if let NodeKind::Text(content) = &mut kind {
                content.max_lines = None;
            }
            let mut document = document.clone();
            let prop = Prop::Kind(kind);
            document.apply(Op::Set { node: id, prop }).ok()?;
            Some(document)
        });
        let document = full.as_ref().unwrap_or(document);
        let mut scene = draftnook_scene::build(document, self.page, &self.fonts);
        if document.kind() == DocumentKind::Board {
            // The app draws it, together with dots that the picture must not cover.
            scene.background = None;
        }
        if let Some(id) = self.cropping {
            add_hidden_part(document, &mut scene, id);
        }
        Arc::new(scene)
    }

    /// A text layer that stays empty disappears.
    pub fn finish_typing(&mut self) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let text = self.text_part(typing.node, typing.part);
        let Some(text) = text.map(|content| &content.text) else {
            return;
        };
        // A note without text is still a note.
        let is_text = self.text(typing.node).is_some();
        let is_shown_differently = !typing.composition.is_empty() || self.is_truncated(typing.node);
        let is_own_step = typing.step == Some(self.position());
        if is_text && is_own_step && *text == typing.original {
            self.history.revert(&mut self.source);
            self.refresh();
        } else if is_text && text.is_empty() {
            self.commit(vec![Op::Remove { node: typing.node }]);
        } else if is_shown_differently {
            self.refresh();
        }
    }

    /// For example after undo has removed the layer, or changed its text.
    pub(crate) fn leave_missing_text(&mut self) {
        let Some(mut typing) = self.typing.take() else {
            return;
        };
        if let Some(content) = self.text_part(typing.node, typing.part) {
            let limit = |index| content.text.floor_char_boundary(index);
            typing.caret = limit(typing.caret);
            typing.anchor = limit(typing.anchor);
            self.typing = Some(typing);
        }
    }

    /// Shows characters that are not finished yet in place of the selected part. An empty
    /// text ends that.
    pub fn compose_text(&mut self, new: &str) {
        let Some(typing) = &mut self.typing else {
            return;
        };
        if new.is_empty() && typing.composition.is_empty() {
            return;
        }
        typing.composition = new.to_owned();
        let Some((typing, content)) = self.typed() else {
            return;
        };
        if new.is_empty() {
            self.refresh();
            return;
        }
        let mut text = content.text.clone();
        text.replace_range(typing.selected(), new);
        let node = typing.node;
        let ops = self.written(text).map(|prop| Op::Set { node, prop });
        self.preview(Vec::from_iter(ops));
    }

    /// Replaces the selected part.
    pub fn insert_text(&mut self, new: &str) {
        let Some((typing, content)) = self.typed() else {
            return;
        };
        // Windows ends lines with two characters.
        let new = new.replace("\r\n", "\n").replace('\r', "\n");
        let range = typing.selected();
        let mut text = content.text.clone();
        text.replace_range(range.clone(), &new);
        // Each word is one step, together with the space in front of it.
        let same_word = !new.starts_with(char::is_whitespace) && range.is_empty();
        self.write(text, range.start + new.len(), Kind::Insert, same_word);
    }

    /// Deletes the selected part, or else everything up to where the motion leads.
    pub fn delete_text(&mut self, motion: Motion) {
        let Some((typing, content)) = self.typed() else {
            return;
        };
        let mut range = typing.selected();
        if range.is_empty() {
            let target = self.target(motion).unwrap_or(typing.caret);
            range = target.min(typing.caret)..target.max(typing.caret);
        }
        if range.is_empty() {
            return;
        }
        let mut text = content.text.clone();
        text.replace_range(range.clone(), "");
        let same_step = typing.selected().is_empty();
        self.write(text, range.start, Kind::Delete, same_step);
    }

    /// With `select`, the anchor stays where it is.
    pub fn move_caret(&mut self, motion: Motion, select: bool) {
        let Some((typing, _)) = self.typed() else {
            return;
        };
        let range = typing.selected();
        // Without Shift, the first key press only leaves the selection.
        let target = match motion {
            Motion::Left if !select && !range.is_empty() => Some(range.start),
            Motion::Right if !select && !range.is_empty() => Some(range.end),
            _ => self.target(motion),
        };
        let goal = match motion {
            Motion::Up | Motion::Down => typing.goal.or_else(|| Some(self.caret()?.x0)),
            _ => None,
        };
        if let (Some(typing), Some(target)) = (&mut self.typing, target) {
            typing.place(target, select);
            typing.goal = goal;
        }
    }

    pub fn select_all_text(&mut self) {
        let end = self.typed().map(|(_, content)| content.text.len());
        if let (Some(typing), Some(end)) = (&mut self.typing, end) {
            typing.place(0, false);
            typing.place(end, true);
        }
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (typing, content) = self.typed()?;
        Some(&content.text[typing.selected()]).filter(|text| !text.is_empty())
    }

    pub fn text_cursor(&self) -> Option<TextCursor> {
        let typing = self.typing.as_ref()?;
        let texts = self.shown().node(typing.node)?.kind.texts();
        let text = &texts.get(typing.part)?.text;
        let (item, layout) = self.layout()?;
        let start = typing.selected().start;
        let composed = start..start + typing.composition.len();
        let (caret, selected) = match composed.is_empty() {
            true => (typing.caret, typing.selected()),
            false => (composed.end, 0..0),
        };
        Some(TextCursor {
            transform: item.transform,
            caret: layout.caret(text, caret),
            selection: layout.selection(text, selected),
            composition: layout.selection(text, composed),
        })
    }

    /// Whether a click there would place the caret.
    pub fn is_in_text(&self, screen: Point) -> bool {
        // A small text is hard to hit, and one that is still empty has no width.
        let reach = 8.0 / self.view.zoom();
        self.layout().is_some_and(|(item, layout)| {
            let area = item.size.to_rect().union(layout.size.to_rect());
            area.inflate(reach, reach)
                .contains(item.transform.inverse() * self.view.to_page(screen))
        })
    }

    /// Puts the caret there. Returns false if the point is outside of the text.
    pub(crate) fn click_text(&mut self, screen: Point, select: bool) -> bool {
        if !self.is_in_text(screen) {
            return false;
        }
        let index = self.index_at(screen);
        if let (Some(typing), Some(index)) = (&mut self.typing, index) {
            typing.place(index, select);
            typing.selecting = true;
        }
        true
    }

    pub(crate) fn drag_text(&mut self, screen: Point) {
        if !self.typing.as_ref().is_some_and(|typing| typing.selecting) {
            return;
        }
        let index = self.index_at(screen);
        if let (Some(typing), Some(index)) = (&mut self.typing, index)
            && index != typing.caret
        {
            typing.place(index, true);
        }
    }

    pub(crate) fn stop_text_drag(&mut self) {
        if let Some(typing) = &mut self.typing {
            typing.selecting = false;
        }
    }

    /// Selects the word under the caret, or with `paragraph` everything up to the next
    /// new lines.
    pub(crate) fn select_around(&mut self, paragraph: bool) {
        let Some((typing, content)) = self.typed() else {
            return;
        };
        let text = &content.text;
        let range = if paragraph {
            let start = text[..typing.caret]
                .rfind('\n')
                .map_or(0, |index| index + 1);
            let end = text[typing.caret..].find('\n');
            start..end.map_or(text.len(), |index| typing.caret + index)
        } else {
            caret::word_at(text, typing.caret)
        };
        if let Some(typing) = &mut self.typing {
            typing.place(range.start, false);
            typing.place(range.end, true);
        }
    }

    pub(crate) fn can_undo_typing(&self, redo: bool) -> bool {
        self.typing.as_ref().is_some_and(|typing| match redo {
            true => !typing.redo.is_empty(),
            false => !typing.undo.is_empty(),
        })
    }

    pub(crate) fn undo_typing(&mut self, redo: bool) {
        let Some((typing, content)) = self.typed() else {
            return;
        };
        let now = typing.state(&content.text);
        let Some(typing) = &mut self.typing else {
            return;
        };
        let (from, to) = match redo {
            true => (&mut typing.redo, &mut typing.undo),
            false => (&mut typing.undo, &mut typing.redo),
        };
        let Some(state) = from.pop() else {
            return;
        };
        to.push(now);
        typing.caret = state.caret;
        typing.anchor = state.anchor;
        typing.last = None;
        self.write_text(state.text);
    }

    fn typed(&self) -> Option<(&Typing, &TextContent)> {
        let typing = self.typing.as_ref()?;
        Some((typing, self.text_part(typing.node, typing.part)?))
    }

    fn layout(&self) -> Option<(&SceneItem, &TextLayout)> {
        let typing = self.typing.as_ref()?;
        let mut items = self.scene().items.iter();
        let item = items.find(|item| {
            let part = item.part.or(item.text.is_some().then_some(0));
            item.node == typing.node && part == Some(typing.part)
        })?;
        Some((item, item.text.as_deref()?))
    }

    /// The property that gives the text that is being edited these words.
    fn written(&self, words: String) -> Option<Prop> {
        let typing = self.typing.as_ref()?;
        let mut kind = self.document.node(typing.node)?.kind.clone();
        kind.texts_mut().get_mut(typing.part)?.text = words;
        Some(Prop::Kind(kind))
    }

    /// One of the texts of a layer, see `NodeKind::texts`.
    pub(crate) fn text_part(&self, id: NodeId, part: usize) -> Option<&TextContent> {
        self.document.node(id)?.kind.texts().get(part)
    }

    fn caret(&self) -> Option<Rect> {
        self.text_cursor().map(|cursor| cursor.caret)
    }

    fn index_at(&self, screen: Point) -> Option<usize> {
        let (_, content) = self.typed()?;
        let (item, layout) = self.layout()?;
        let point = item.transform.inverse() * self.view.to_page(screen);
        Some(layout.index_at(&content.text, point))
    }

    fn target(&self, motion: Motion) -> Option<usize> {
        let (typing, content) = self.typed()?;
        let (_, layout) = self.layout()?;
        let (text, index) = (&content.text, typing.caret);
        let line = layout.line_at(index);
        let vertical = |offset: f64| {
            let caret = layout.caret(text, index);
            let x = typing.goal.unwrap_or(caret.x0);
            let point = Point::new(x, caret.center().y) + Vec2::new(0.0, offset * caret.height());
            layout.index_at(text, point)
        };
        Some(match motion {
            Motion::Left => caret::previous(text, index),
            Motion::Right => caret::next(text, index),
            Motion::WordLeft => caret::previous_word(text, index),
            Motion::WordRight => caret::next_word(text, index),
            Motion::Up if line == 0 => 0,
            Motion::Down if line + 1 == layout.lines.len() => text.len(),
            Motion::Up => vertical(-1.0),
            Motion::Down => vertical(1.0),
            Motion::LineStart => layout.lines.get(line)?.range.start,
            Motion::LineEnd => layout.line_end(text, line),
            Motion::Start => 0,
            Motion::End => text.len(),
        })
    }

    /// Shows a new text and remembers the old one for undo.
    fn write(&mut self, text: String, caret: usize, kind: Kind, joins: bool) {
        if text.len() > TextContent::MAX_BYTES {
            return;
        }
        let Some((typing, content)) = self.typed() else {
            return;
        };
        let now = typing.state(&content.text);
        if let Some(typing) = &mut self.typing {
            if !joins || typing.last != Some(kind) {
                typing.undo.push(now);
            }
            typing.redo.clear();
            typing.place(caret, false);
            typing.last = Some(kind);
        }
        self.write_text(text);
    }

    fn write_text(&mut self, text: String) {
        if let Some(typing) = &mut self.typing {
            typing.composition.clear();
        }
        let Some((typing, content)) = self.typed() else {
            return;
        };
        let id = typing.node;
        let joins = typing.step == Some(self.position());
        let set = |prop| Op::Set { node: id, prop };
        let mut ops = vec![];
        // The name follows the text until someone changes it.
        if let Some(node) = self.document.node(id)
            && node.kind.texts().len() == 1
            && node.name == name_of(&node.kind, &content.text)
        {
            ops.push(set(Prop::Name(name_of(&node.kind, &text))));
        }
        ops.extend(self.written(text).map(set));
        self.change(ops, joins);
        let position = self.position();
        if let Some(typing) = &mut self.typing {
            typing.step = Some(position);
        }
    }
}

impl Typing {
    fn selected(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    fn place(&mut self, index: usize, select: bool) {
        self.caret = index;
        if !select {
            self.anchor = index;
        }
        self.goal = None;
        self.last = None;
    }

    fn state(&self, text: &str) -> State {
        State {
            text: text.to_owned(),
            caret: self.caret,
            anchor: self.anchor,
        }
    }
}

fn name_of(kind: &NodeKind, text: &str) -> String {
    let empty = match kind {
        NodeKind::Board(layer) => layer.name(),
        _ => "Text",
    };
    name_of_text(text).unwrap_or_else(|| empty.to_owned())
}

/// The start of the first line, for the list of layers. `None` if there is nothing to read.
pub fn name_of_text(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.chars().take(NAME_LENGTH).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers, Tool};
    use draftnook_doc::Document;
    use draftnook_doc::kurbo::Size;

    /// Clicks with the text tool and types.
    fn typing(text: &str) -> Editor {
        let mut editor = Editor::new(Document::new());
        editor.set_canvas_size(Size::new(800.0, 600.0));
        editor.tool = Tool::Text;
        editor.pointer_down(Point::new(100.0, 100.0), Modifiers::NONE);
        editor.pointer_up();
        for character in text.chars() {
            editor.insert_text(&character.to_string());
        }
        editor
    }

    fn text(editor: &Editor) -> String {
        let nodes = &editor.document().pages()[0].children;
        let text = nodes.first().and_then(|id| editor.text(*id));
        text.map_or("none".to_owned(), |content| content.text.clone())
    }

    #[test]
    fn a_new_text_is_one_undo_step() {
        let mut editor = typing("Größe\nand more");
        assert_eq!(text(&editor), "Größe\nand more");
        editor.finish_typing();
        let name = |editor: &Editor| {
            let id = editor.document().pages()[0].children[0];
            editor.document().node(id).unwrap().name.clone()
        };
        assert_eq!(name(&editor), "Größe");
        editor.run(Command::Undo);
        assert_eq!(text(&editor), "none");
        editor.run(Command::Redo);
        assert_eq!(
            (text(&editor).as_str(), name(&editor)),
            ("Größe\nand more", "Größe".to_owned())
        );
    }

    #[test]
    fn an_empty_text_disappears_without_a_trace() {
        let mut editor = typing("");
        assert_eq!(text(&editor), "");
        editor.finish_typing();
        assert_eq!((text(&editor).as_str(), editor.position()), ("none", 0));
        assert!(!editor.is_enabled(Command::Redo));

        // Emptying a text that has existed before can be undone.
        let mut editor = typing("One");
        editor.finish_typing();
        let id = editor.document().pages()[0].children[0];
        editor.type_into(id, false);
        editor.select_all_text();
        editor.delete_text(Motion::Left);
        editor.finish_typing();
        assert_eq!(text(&editor), "none");
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert_eq!(text(&editor), "One");
    }

    #[test]
    fn undo_inside_the_text_goes_word_by_word() {
        let mut editor = typing("one two three");
        editor.delete_text(Motion::Left);
        editor.delete_text(Motion::Left);
        let mut seen = vec![];
        for _ in 0..5 {
            editor.run(Command::Undo);
            seen.push(text(&editor));
        }
        assert_eq!(seen, ["one two three", "one two", "one", "", ""]);
        assert!(editor.is_typing());
        editor.run(Command::Redo);
        editor.run(Command::Redo);
        assert_eq!(text(&editor), "one two");
    }

    #[test]
    fn the_caret_moves_and_deletes_whole_characters() {
        let mut editor = typing("ße\u{301}👨‍👩‍👧‍👦");
        editor.delete_text(Motion::Left);
        assert_eq!(text(&editor), "ße\u{301}");
        editor.move_caret(Motion::Left, false);
        editor.insert_text("-");
        assert_eq!(text(&editor), "ß-e\u{301}");
        editor.move_caret(Motion::Start, false);
        editor.delete_text(Motion::Right);
        assert_eq!(text(&editor), "-e\u{301}");
    }

    #[test]
    fn up_and_down_keep_their_place_across_short_lines() {
        let mut editor = typing("long line\nx\nlong line");
        editor.move_caret(Motion::Up, false);
        editor.move_caret(Motion::Up, false);
        editor.insert_text("!");
        assert_eq!(text(&editor), "long line!\nx\nlong line");
        editor.move_caret(Motion::LineStart, true);
        assert_eq!(editor.selected_text(), Some("long line!"));
        editor.insert_text("a\r\nb");
        assert_eq!(text(&editor), "a\nb\nx\nlong line");
    }

    #[test]
    fn a_selection_can_go_backward_across_lines() {
        let mut editor = typing("first\nsecond");
        editor.move_caret(Motion::Up, true);
        editor.move_caret(Motion::LineStart, true);
        assert_eq!(editor.selected_text(), Some("first\nsecond"));
        assert_eq!(editor.text_cursor().unwrap().selection.len(), 2);
        editor.move_caret(Motion::Left, false);
        assert_eq!(editor.selected_text(), None);
        editor.move_caret(Motion::WordRight, true);
        assert_eq!(editor.selected_text(), Some("first"));
    }

    #[test]
    fn unfinished_characters_are_shown_but_not_saved() {
        let mut editor = typing("caf");
        editor.compose_text("´");
        assert_eq!(text(&editor), "caf");
        let cursor = editor.text_cursor().unwrap();
        assert_eq!(cursor.composition.len(), 1);
        assert_eq!(cursor.caret.x0, cursor.composition[0].x1);
        editor.insert_text("é");
        assert_eq!(text(&editor), "café");
        assert_eq!(editor.text_cursor().unwrap().composition, []);

        editor.compose_text("´");
        editor.compose_text("");
        assert_eq!(editor.shown(), editor.document());
    }

    #[test]
    fn a_truncated_text_is_shown_completely_while_typing() {
        let mut editor = typing("one\ntwo\nthree");
        editor.finish_typing();
        let id = editor.document().pages()[0].children[0];
        let mut content = editor.text(id).unwrap().clone();
        content.max_lines = Some(1);
        let prop = Prop::Kind(NodeKind::Text(content));
        editor.commit(vec![Op::Set { node: id, prop }]);
        let lines = |editor: &Editor| {
            let item = editor.scene().item(id).unwrap();
            item.text.as_ref().unwrap().lines.len()
        };
        assert_eq!(lines(&editor), 1);
        editor.type_into(id, false);
        assert_eq!(lines(&editor), 3);
        editor.finish_typing();
        assert_eq!(lines(&editor), 1);
    }

    #[test]
    fn clicking_places_the_caret_and_outside_finishes() {
        let mut editor = typing("one two");
        let id = editor.document().pages()[0].children[0];
        let bounds = editor.scene().item(id).unwrap().bounds();
        let left = editor
            .view
            .to_screen(Point::new(bounds.x0 + 1.0, bounds.center().y));
        editor.pointer_down(left, Modifiers::NONE);
        editor.pointer_move(left + Vec2::new(500.0, 0.0), Modifiers::NONE);
        editor.pointer_up();
        assert_eq!(editor.selected_text(), Some("one two"));
        editor.pointer_down(left, Modifiers::NONE);
        editor.pointer_up();
        editor.double_click(left);
        assert_eq!(editor.selected_text(), Some("one"));
        editor.pointer_down(Point::new(700.0, 500.0), Modifiers::NONE);
        assert!(!editor.is_typing());
        assert_eq!(text(&editor), "one two");
    }
}
