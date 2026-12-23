use std::collections::BTreeMap;

use draftnook_doc::{Flow, NodeId, Op, Page, PageId, PageProp, Parent};

use crate::{Editor, View};

impl Editor {
    /// Shows another page. Each page keeps its view and selection while the app runs.
    pub fn show_page(&mut self, page: PageId) {
        if page == self.page || self.document.page(page).is_none() {
            return;
        }
        self.cancel_gesture();
        self.finish_typing();
        self.finish_pen(false);
        let old = (self.view, std::mem::take(&mut self.selection));
        self.other_pages.insert(self.page, old);
        self.page = page;
        self.refresh();
        match self.other_pages.remove(&page) {
            Some((view, selection)) => {
                self.view = view;
                self.selection = selection;
                self.refresh();
            }
            None => self.zoom_to_fit(),
        }
    }

    /// Adds an empty page behind the current one and shows it.
    pub fn add_page(&mut self) {
        let count = self.document.pages().len();
        let page = Page::new(self.source.reserve_page_id(), format!("Page {}", count + 1));
        let id = page.id;
        let index = self.page_index(self.page) + 1;
        self.commit(vec![Op::InsertPage { page, index }]);
        self.show_page(id);
    }

    /// Copies a page with all its layers and shows the copy.
    pub fn duplicate_page(&mut self, page: PageId) {
        let Some(original) = self.document.page(page).cloned() else {
            return;
        };
        let id = self.source.reserve_page_id();
        let mut ops = vec![Op::InsertPage {
            page: Page {
                background: original.background,
                modes: original.modes,
                device: original.device,
                ..Page::new(id, format!("{} copy", original.name))
            },
            index: self.page_index(page) + 1,
        }];
        let copies: Vec<_> = original
            .children
            .into_iter()
            .filter_map(|node| Some((node, self.copy_of(node)?)))
            .collect();
        // Every screen was copied alone, so its links still lead to the old page.
        // shortcut: screens in a section are not found, change it when somebody needs that.
        let new_ids: BTreeMap<_, _> = copies.iter().map(|(old, copy)| (*old, copy.root)).collect();
        let new_id = |id| new_ids.get(&id).copied().unwrap_or(id);
        let flows = original.flows.into_iter().map(|flow| Flow {
            start: new_id(flow.start),
            ..flow
        });
        let flows: Vec<_> = flows.collect();
        for (index, (_, mut subtree)) in copies.into_iter().enumerate() {
            let nodes = subtree.nodes.values_mut();
            nodes.for_each(|node| node.change_links(new_id));
            ops.push(Op::Insert {
                subtree,
                parent: Parent::Page(id),
                index,
            });
        }
        if !flows.is_empty() {
            ops.push(Op::SetPage {
                page: id,
                prop: PageProp::Flows(flows),
            });
        }
        self.commit(ops);
        self.show_page(id);
    }

    /// Removes a page with all its layers. The last page stays.
    pub fn delete_page(&mut self, page: PageId) {
        let Some(content) = self.document.page(page) else {
            return;
        };
        if self.document.pages().len() == 1 {
            return;
        }
        let remove = |node: &NodeId| Op::Remove { node: *node };
        let mut ops: Vec<_> = content.children.iter().map(remove).collect();
        ops.push(Op::RemovePage { page });
        self.commit(ops);
    }

    /// An empty name changes nothing.
    pub fn rename_page(&mut self, page: PageId, name: &str) {
        let name = name.trim();
        let old = self.document.page(page).map(|page| page.name.as_str());
        if !name.is_empty() && old.is_some_and(|old| old != name) {
            let prop = PageProp::Name(name.to_owned());
            self.commit(vec![Op::SetPage { page, prop }]);
        }
    }

    /// `index` counts without the moved page.
    pub fn move_page(&mut self, page: PageId, index: usize) {
        if index != self.page_index(page) && index < self.document.pages().len() {
            self.commit(vec![Op::MovePage { page, index }]);
        }
    }

    fn page_index(&self, page: PageId) -> usize {
        let pages = self.document.pages().iter();
        pages.take_while(|other| other.id != page).count()
    }

    /// Undo, for example, can remove the page that is shown.
    pub(crate) fn leave_missing_page(&mut self) {
        if self.document.page(self.page).is_none()
            && let Some(first) = self.document.pages().first()
        {
            self.page = first.id;
            self.selection.clear();
            let (view, selection) = self.other_pages.remove(&self.page).unwrap_or_default();
            self.view = view;
            self.selection = selection;
        }
    }
}

/// The view and the selection of the pages that are not shown.
pub(crate) type OtherPages = std::collections::HashMap<PageId, (View, Vec<NodeId>)>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::{Action, Interaction, Prop, Transition, Trigger, sample};

    #[test]
    fn a_duplicated_page_is_one_undo_step() {
        let mut editor = Editor::new(sample::cards(10));
        let first = editor.page;
        let before = editor.document.pages().to_vec();
        editor.duplicate_page(first);
        assert_eq!(editor.document.pages().len(), 2);
        assert_eq!(editor.scene().items.len(), 10);
        assert_ne!(editor.page, first);
        editor.run(Command::Undo);
        assert_eq!(editor.document.pages(), before);
        assert_eq!(editor.page, first);
    }

    #[test]
    fn a_copied_prototype_stays_on_its_page() {
        let mut editor = Editor::new(sample::cards(10));
        let page = editor.page;
        let children = editor.document.pages()[0].children.clone();
        let interaction = Interaction {
            trigger: Trigger::Click,
            actions: vec![Action::Navigate {
                target: Some(children[1]),
                transition: Transition::default(),
            }],
        };
        let flow = Flow {
            name: "Start".to_owned(),
            start: children[0],
        };
        editor.commit(vec![
            Op::Set {
                node: children[0],
                prop: Prop::Interactions(vec![interaction]),
            },
            Op::SetPage {
                page,
                prop: PageProp::Flows(vec![flow]),
            },
        ]);
        editor.duplicate_page(page);
        let copy = editor.document.page(editor.page).unwrap();
        assert_eq!(copy.flows[0].start, copy.children[0]);
        let first = editor.document.node(copy.children[0]).unwrap();
        let target = first.interactions[0].actions[0].target();
        assert_eq!(target, Some(Some(copy.children[1])));
    }

    #[test]
    fn each_page_keeps_its_view_and_selection() {
        let mut editor = Editor::new(sample::cards(10));
        let first = editor.page;
        editor.select(editor.scene().items[3].node);
        editor.view = editor.view.pan_by((50.0, 60.0).into());
        let (view, selection) = (editor.view, editor.selection.clone());
        editor.add_page();
        assert!(editor.selection.is_empty());
        editor.show_page(first);
        assert_eq!((editor.view, &editor.selection), (view, &selection));
    }

    #[test]
    fn deleting_a_page_shows_another_one_and_the_last_page_stays() {
        let mut editor = Editor::new(sample::cards(10));
        let first = editor.page;
        editor.add_page();
        let second = editor.page;
        editor.move_page(second, 0);
        assert_eq!(editor.document.pages()[0].id, second);
        editor.show_page(first);
        editor.delete_page(first);
        assert_eq!(editor.page, second);
        editor.delete_page(second);
        assert_eq!(editor.document.pages().len(), 1);
        editor.run(Command::Undo);
        editor.show_page(first);
        assert_eq!(editor.scene().items.len(), 10);
    }
}
