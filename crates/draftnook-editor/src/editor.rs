use std::sync::Arc;

use draftnook_doc::kurbo::{Point, Rect, Size};
use draftnook_doc::{Document, History, NodeId, Op, PageId};
use draftnook_scene::{Scene, SceneItem};

use crate::View;

/// The single owner of everything that is being edited. The app shows it and passes
/// input on to it.
pub struct Editor {
    pub(crate) document: Document,
    pub(crate) history: History,
    page: PageId,
    /// Always belongs to the current state of the document.
    scene: Arc<Scene>,
    pub view: View,
    pub(crate) selection: Vec<NodeId>,
    /// Unknown until the canvas was shown once.
    canvas_size: Option<Size>,
}

impl Editor {
    /// Shows the first page. A document without pages gets one.
    pub fn new(mut document: Document) -> Self {
        let first = document.pages().first().map(|page| page.id);
        let page = first.unwrap_or_else(|| document.add_page("Page 1"));
        let mut editor = Self {
            document,
            history: History::default(),
            page,
            scene: Arc::default(),
            view: View::default(),
            selection: vec![],
            canvas_size: None,
        };
        editor.refresh();
        editor
    }

    pub fn scene(&self) -> &Arc<Scene> {
        &self.scene
    }

    /// The selected layers as they are shown.
    pub fn selected_items(&self) -> impl Iterator<Item = &SceneItem> {
        self.selection.iter().filter_map(|id| self.scene.item(*id))
    }

    /// Selects the layer in front at this point of the canvas, or nothing.
    pub fn pointer_down(&mut self, screen: Point) {
        let hit = self.scene.hit_test(self.view.to_page(screen));
        self.selection = Vec::from_iter(hit);
    }

    pub(crate) fn canvas_size(&self) -> Size {
        self.canvas_size.unwrap_or_default()
    }

    /// The app calls this for every frame. The first time, everything is zoomed to fit.
    pub fn set_canvas_size(&mut self, size: Size) {
        if self.canvas_size.replace(size).is_none() {
            self.zoom_to_fit();
        }
    }

    pub(crate) fn zoom_to_fit(&mut self) {
        self.view = View::fit(self.scene.bounds(), self.canvas_size());
    }

    pub(crate) fn zoom_to_selection(&mut self) {
        let bounds = self.selected_items().map(SceneItem::bounds);
        let bounds = bounds.reduce(|all, item: Rect| all.union(item));
        self.view = View::fit(bounds, self.canvas_size());
    }

    /// Changes the document as one undo step. An impossible change does nothing.
    pub fn commit(&mut self, ops: Vec<Op>) {
        if let Err(error) = self.history.commit(&mut self.document, ops) {
            debug_assert!(false, "the editor created an impossible change: {error}");
        }
        self.refresh();
    }

    /// Everything that depends on the document is updated here.
    pub(crate) fn refresh(&mut self) {
        self.scene = Arc::new(draftnook_scene::build(&self.document, self.page));
        // Undo, for example, can remove a selected layer.
        self.selection
            .retain(|id| self.document.node(*id).is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::sample;

    #[test]
    fn undo_and_redo_update_the_scene() {
        let mut editor = Editor::new(sample::cards(10));
        let node = editor.scene().items[0].node;
        editor.commit(vec![Op::Remove { node }]);
        assert_eq!(editor.scene().items.len(), 9);
        editor.run(Command::Undo);
        assert_eq!(editor.scene().items.len(), 10);
        editor.run(Command::Undo);
        editor.run(Command::Redo);
        assert_eq!(editor.scene().items.len(), 9);
    }

    #[test]
    fn clicking_selects_and_removed_layers_leave_the_selection() {
        let mut editor = Editor::new(sample::cards(1));
        let node = editor.scene().items[0].node;
        editor.view = View::default().pan_by((500.0, 0.0).into());
        editor.pointer_down(Point::new(505.0, 5.0));
        assert_eq!(editor.selection, [node]);
        editor.commit(vec![Op::Remove { node }]);
        assert!(editor.selection.is_empty());
        editor.run(Command::Undo);
        editor.pointer_down(Point::new(505.0, 5.0));
        editor.pointer_down(Point::new(495.0, 5.0));
        assert!(editor.selection.is_empty());
    }

    #[test]
    fn everything_is_visible_at_the_start_only() {
        let mut editor = Editor::new(sample::cards(10));
        editor.set_canvas_size(Size::new(800.0, 600.0));
        let fitted = editor.view;
        assert_ne!(fitted, View::default());
        editor.set_canvas_size(Size::new(400.0, 300.0));
        assert_eq!(editor.view, fitted);
    }
}
