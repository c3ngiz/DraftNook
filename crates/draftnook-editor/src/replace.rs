//! Finding and replacing texts and names (CMD-4).

use std::ops::Range;

use draftnook_doc::{NodeId, NodeKind, Op, PageId, Parent, Prop, VariableId};

use crate::Editor;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    pub text: String,
    /// Whether `a` and `A` are different.
    pub match_case: bool,
    /// Also on other pages, and in the names of variables.
    pub everywhere: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Text(PageId, NodeId),
    Name(PageId, NodeId),
    Component(PageId, NodeId),
    Variable(VariableId),
}

/// Something that contains the searched text.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub place: Place,
    pub text: String,
}

impl Search {
    /// Where the text occurs, from left to right.
    fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        let mut found = vec![];
        let mut end = 0;
        for (start, _) in text.char_indices() {
            if start >= end
                && let Some(length) = self.length_at(&text[start..])
            {
                end = start + length;
                found.push(start..end);
            }
        }
        found
    }

    /// How many bytes at the start of `text` match. This can be more or less than the bytes
    /// of the search, because some letters are longer in lower case.
    fn length_at(&self, text: &str) -> Option<usize> {
        if self.text.is_empty() {
            return None;
        }
        if self.match_case {
            return text.starts_with(&self.text).then_some(self.text.len());
        }
        let mut wanted = self.text.chars().flat_map(char::to_lowercase).peekable();
        for (index, letter) in text.char_indices() {
            if wanted.peek().is_none() {
                return Some(index);
            }
            if !letter
                .to_lowercase()
                .all(|part| wanted.next() == Some(part))
            {
                return None;
            }
        }
        wanted.peek().is_none().then_some(text.len())
    }

    fn replace(&self, text: &str, new: &str) -> String {
        let mut result = text.to_owned();
        for range in self.ranges(text).into_iter().rev() {
            result.replace_range(range, new);
        }
        result
    }
}

impl Editor {
    /// Everything that contains the text, in the order of the pages and layers.
    pub fn find_all(&self, search: &Search) -> Vec<Match> {
        let mut found = vec![];
        let mut add = |place, text: &str| {
            if !search.ranges(text).is_empty() {
                let text = text.to_owned();
                found.push(Match { place, text });
            }
        };
        let pages = self.document.pages().iter();
        for page in pages.filter(|page| search.everywhere || page.id == self.page) {
            let layers = page.children.iter();
            for id in layers.flat_map(|id| self.document.with_descendants(*id)) {
                let Some(node) = self.document.node(id) else {
                    continue;
                };
                let text = match &node.kind {
                    NodeKind::Text(content) => Some(&content.text),
                    _ => None,
                };
                if let Some(text) = text.filter(|text| !self.follows(id, text, search)) {
                    add(Place::Text(page.id, id), text);
                }
                // Names inside of an instance are those of its component. Many text layers
                // are named after their text.
                if self.document.is_inside_instance(id) || text == Some(&node.name) {
                    continue;
                }
                let is_component = node.component.is_some() || node.component_set.is_some();
                match is_component {
                    true => add(Place::Component(page.id, id), &node.name),
                    false => add(Place::Name(page.id, id), &node.name),
                }
            }
        }
        let collections = self.document.collections().iter();
        let own = collections.filter(|all| search.everywhere && !all.id.is_shared());
        for variable in own.flat_map(|collection| &collection.variables) {
            add(Place::Variable(variable.id), &variable.name);
        }
        found
    }

    /// Whether this layer of an instance shows the text of its component, and the search
    /// finds that one as well. Changing the component is enough then.
    fn follows(&self, id: NodeId, text: &str, search: &Search) -> bool {
        let origin = self.document.origin(id);
        let Some(original) = origin.and_then(|origin| origin.path.last()) else {
            return false;
        };
        let node = self.source.node(*original);
        let is_same = node.is_some_and(
            |node| matches!(&node.kind, NodeKind::Text(content) if content.text == text),
        );
        let mut place = Parent::Node(*original);
        while let Parent::Node(id) = place
            && let Some(node) = self.source.node(id)
        {
            place = node.parent;
        }
        let pages = self.source.pages().iter();
        let mut pages = pages.filter(|page| search.everywhere || page.id == self.page);
        is_same && pages.any(|page| place == Parent::Page(page.id))
    }

    /// Changes these places, as one undo step. A name that would be empty or taken stays.
    pub fn replace(&mut self, search: &Search, matches: &[Match], new: &str) {
        let mut collections = self.document.collections().to_vec();
        let mut ops = vec![];
        for found in matches {
            let text = search.replace(&found.text, new);
            let (node, prop) = match found.place {
                Place::Text(_, node) => {
                    // A layer that is named after its text stays so.
                    let is_named = self
                        .source
                        .node(node)
                        .is_some_and(|all| all.name == found.text);
                    if is_named && !text.trim().is_empty() {
                        let prop = Prop::Name(text.clone());
                        ops.push(Op::Set { node, prop });
                    }
                    (node, Prop::Text(text))
                }
                Place::Variable(id) => {
                    let mut all = collections.iter_mut().map(|all| &mut all.variables);
                    let variables = all.find(|all| all.iter().any(|variable| variable.id == id));
                    if let Some(variables) = variables
                        && !text.trim().is_empty()
                        && variables.iter().all(|other| other.name != text.trim())
                        && let Some(variable) = variables.iter_mut().find(|all| all.id == id)
                    {
                        variable.name = text.trim().to_owned();
                    }
                    continue;
                }
                Place::Name(..) | Place::Component(..) if text.trim().is_empty() => continue,
                Place::Name(_, node) | Place::Component(_, node) => (node, Prop::Name(text)),
            };
            ops.push(Op::Set { node, prop });
        }
        if collections != self.document.collections() {
            ops.push(Op::SetCollections(collections));
        }
        self.commit(ops);
    }

    /// Selects the layer and brings it into view.
    pub fn show_match(&mut self, found: &Match) {
        match found.place {
            Place::Text(page, node) | Place::Name(page, node) | Place::Component(page, node) => {
                self.show_layer(page, node);
            }
            Place::Variable(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Document, Node, Parent, TextContent, VariableKind};

    fn search(text: &str) -> Search {
        Search {
            text: text.to_owned(),
            everywhere: true,
            ..Search::default()
        }
    }

    #[test]
    fn letters_in_any_case() {
        let any = search("ÜBER");
        assert_eq!(any.replace("über Über, darüber", "x"), "x x, darx");
        // The dotted capital I becomes two characters in lower case.
        assert_eq!(search("i").replace("İi", "x"), "İx");
        assert_eq!(search("a").replace("aAa", "aa"), "aaaaaa");
        assert_eq!(search("aa").replace("aaa", "x"), "xa");
        assert_eq!(search("").replace("abc", "x"), "abc");
        let exact = Search {
            match_case: true,
            ..any
        };
        assert!(exact.ranges("über").is_empty());
        assert_eq!(exact.replace("ÜBER", "x"), "x");
    }

    #[test]
    fn a_word_is_replaced_everywhere_in_one_step() {
        let mut document = Document::new();
        let first = Parent::Page(document.add_page("Page 1"));
        let second = Parent::Page(document.add_page("Page 2"));
        let rect = Rect::new(0.0, 0.0, 100.0, 40.0);
        let button = Node::frame(first, "Send button", rect);
        let button = document.add_node(button).unwrap();
        let text = |parent| Node {
            name: "Label".to_owned(),
            kind: NodeKind::Text(TextContent::new("Send")),
            ..Node::frame(parent, "", rect)
        };
        document.add_node(text(Parent::Node(button))).unwrap();
        document.add_node(text(second)).unwrap();
        let mut editor = Editor::new(document);
        editor.select(button);
        editor.run(Command::CreateComponent);
        editor.place_component(button, None);
        let instance = editor.selection()[0];
        let shown = |editor: &Editor| {
            let label = editor.document.node(instance).unwrap().children[0];
            match &editor.document.node(label).unwrap().kind {
                NodeKind::Text(content) => (label, content.text.clone()),
                kind => panic!("{kind:?}"),
            }
        };
        let collection = editor.add_collection();
        editor.add_variable(collection, VariableKind::Number);
        editor.add_variable(collection, VariableKind::Number);

        // The text of the instance follows its component, so it is not listed.
        let all = editor.find_all(&search("send"));
        let mut texts: Vec<_> = all.iter().map(|found| found.text.as_str()).collect();
        texts.sort_unstable();
        assert_eq!(texts, ["Send", "Send", "Send button", "Send button"]);
        editor.replace(&search("send"), &all, "Pay");
        assert_eq!(editor.find_all(&search("send")), []);
        assert_eq!(shown(&editor).1, "Pay");
        editor.run(Command::Undo);
        assert_eq!(editor.find_all(&search("send")), all);

        // A changed text of an instance is one of its own.
        let node = shown(&editor).0;
        let prop = Prop::Text("Send now".to_owned());
        editor.commit(vec![Op::Set { node, prop }]);
        let own = editor.find_all(&search("send now"));
        assert_eq!(own.len(), 1);
        editor.replace(&search("send"), &own, "Pay");
        assert_eq!(shown(&editor), (node, "Pay now".to_owned()));
        let label = editor.source.node(button).unwrap().children[0];
        assert_eq!(
            editor.source.node(label).unwrap().kind,
            NodeKind::Text(TextContent::new("Send"))
        );

        // Two variables cannot get the same name.
        let found = editor.find_all(&search("number 1"));
        editor.replace(&search("1"), &found, "2");
        assert_eq!(editor.find_all(&search("number")).len(), 2);
        editor.replace(&search("number"), &found, "size");
        assert_eq!(editor.find_all(&search("size 1")).len(), 1);

        let page = Search {
            everywhere: false,
            ..search("send")
        };
        assert!(editor.find_all(&page).len() < editor.find_all(&search("send")).len());
    }
}
