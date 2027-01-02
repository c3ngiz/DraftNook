//! The state of an open file: document, page, selection, tool and view.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use draftnook_doc::kurbo::{Affine, Point, Rect, Size, Vec2};
use draftnook_doc::{
    CollectionId, Color, Document, DocumentKind, FileId, History, Mark, ModeId, Node, NodeId,
    NodeKind, Op, OpError, PageId, Prop, Stroke, StyleId, VariableId,
};
use draftnook_scene::{Scene, SceneItem};
use draftnook_text::Fonts;

use crate::clipboard::Duplicated;
use crate::components::libraries::LoadedLibrary;
use crate::gesture::{Gesture, Inks, PathEdit, Pen, Stamp, Tool, add_hidden_part};
use crate::handoff::ReadyFrame;
use crate::layout::arrange::in_page_order;
use crate::pages::OtherPages;
use crate::text::typing::Typing;
use crate::view::View;

/// The single owner of everything that is being edited. The app shows it and passes
/// input on to it.
pub struct Editor {
    /// What the user decided. Operations change it, and files contain it.
    pub(crate) source: Document,
    /// The source with the results of auto layout, renewed after every change. Everything
    /// that needs a position or a size reads it here.
    pub(crate) document: Document,
    pub(crate) history: History,
    /// The undo steps that agents have made. See `History::position`.
    pub(crate) agent_steps: BTreeSet<u64>,
    pub(crate) page: PageId,
    pub(crate) fonts: Arc<Fonts>,
    pub(crate) libraries: Vec<LoadedLibrary>,
    /// The ones that the app has tried to load.
    pub(crate) asked_libraries: Vec<FileId>,
    pub(crate) other_pages: OtherPages,
    /// The current state of the document, or during a gesture its preview.
    scene: Arc<Scene>,
    translated_layer: Option<(NodeId, Vec2)>,
    /// The document that a preview shows.
    pub(crate) preview: Option<Document>,
    /// Whether the inspector shows a preview.
    pub(crate) is_editing: bool,
    pub view: View,
    pub(crate) selection: Vec<NodeId>,
    pub tool: Tool,
    /// How much the pencil smooths a line, as the distance in pixels on the screen
    /// by which the result may miss it.
    pub smoothness: f64,
    pub(crate) inks: Inks,
    /// What the stamp tool puts on a board.
    pub stamp: Option<Stamp>,
    pub(crate) gesture: Option<Gesture>,
    pub(crate) typing: Option<Typing>,
    /// The layer whose picture is being moved behind its frame.
    pub(crate) cropping: Option<NodeId>,
    pub(crate) path_edit: Option<PathEdit>,
    /// The path that is being drawn.
    pub(crate) pen: Option<Pen>,
    /// The gradient that the canvas shows, and its layer.
    pub(crate) stop_place: Option<(NodeId, crate::StopPlace)>,
    /// The layers that were copied last.
    pub(crate) copied: Vec<NodeId>,
    /// Tells whether text on the clipboard comes from this document.
    pub(crate) copied_text_hash: u64,
    pub(crate) duplicated: Option<Duplicated>,
    /// What was selected before each step of the user, by the position after it.
    pub(crate) selections: BTreeMap<u64, Vec<NodeId>>,
    pub(crate) copied_look: Option<Node>,
    pub(crate) hides_guides: bool,
    pub(crate) shows_rulers: bool,
    /// Whether dragged and drawn layers end at whole numbers.
    pub(crate) snaps_to_pixels: bool,
    pub(crate) shows_outlines: bool,
    pub(crate) dev_mode: bool,
    /// Whether the prototype tab is open.
    pub is_prototyping: bool,
    /// The slide whose notes are being written, and the undo step for that.
    pub(crate) writing: Option<(NodeId, u64)>,
    /// See `ready_frames`, and for which state of the document that was.
    pub(crate) ready: (Option<u64>, Vec<ReadyFrame>),
    /// Unknown until the canvas was shown once.
    canvas_size: Option<Size>,
}

impl Editor {
    /// With Inter as the only font.
    pub fn new(document: Document) -> Self {
        Self::with_fonts(document, Arc::default())
    }

    /// The same document again, to try something out before it really happens.
    pub fn draft(&self) -> Self {
        Self::with_fonts(self.source.clone(), Arc::clone(&self.fonts))
    }

    /// Shows the first page. A document without pages gets one.
    pub fn with_fonts(mut document: Document, fonts: Arc<Fonts>) -> Self {
        let first = document.pages().first().map(|page| page.id);
        let page = first.unwrap_or_else(|| document.add_page("Page 1"));
        // Only fails for a file that somebody changed by hand. Its slides stay where they are.
        let _ = document.tidy_slides();
        let mut editor = Self {
            source: document,
            document: Document::new(),
            history: History::default(),
            agent_steps: BTreeSet::new(),
            page,
            fonts,
            libraries: vec![],
            asked_libraries: vec![],
            other_pages: OtherPages::default(),
            scene: Arc::default(),
            preview: None,
            translated_layer: None,
            is_editing: false,
            view: View::default(),
            selection: vec![],
            tool: Tool::default(),
            smoothness: 2.0,
            inks: Inks::default(),
            stamp: None,
            gesture: None,
            typing: None,
            cropping: None,
            path_edit: None,
            pen: None,
            stop_place: None,
            copied: vec![],
            copied_text_hash: 0,
            duplicated: None,
            selections: BTreeMap::new(),
            copied_look: None,
            hides_guides: false,
            shows_rulers: false,
            snaps_to_pixels: true,
            shows_outlines: false,
            dev_mode: false,
            is_prototyping: false,
            writing: None,
            ready: (None, vec![]),
            canvas_size: None,
        };
        editor.refresh();
        editor
    }

    /// What a file contains. Layers inside of an auto layout have no useful position here.
    pub fn source(&self) -> &Document {
        &self.source
    }

    /// The document with the results of auto layout. For everything that is shown.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// See `History::position`.
    pub fn position(&self) -> u64 {
        self.history.position()
    }

    pub fn page(&self) -> PageId {
        self.page
    }

    /// An empty name changes nothing.
    pub fn rename(&mut self, node: NodeId, name: &str) {
        let name = name.trim();
        let old = self.document.node(node).map(|node| node.name.as_str());
        if !name.is_empty() && old.is_some_and(|old| old != name) {
            let prop = Prop::Name(name.to_owned());
            self.commit(vec![Op::Set { node, prop }]);
        }
    }

    pub fn scene(&self) -> &Arc<Scene> {
        &self.scene
    }

    pub fn shows_outlines(&self) -> bool {
        self.shows_outlines
    }

    /// For the outline view, if it is on: thin lines in this color.
    pub fn outlines(&self, color: Color) -> Option<Scene> {
        let line = Stroke::solid(color, 1.0 / self.view.zoom());
        let scene = || draftnook_scene::outlines(self.shown(), self.page, &self.fonts, &line);
        self.shows_outlines.then(scene)
    }

    /// Nothing but the selected layers.
    pub fn selected_scene(&self) -> Scene {
        let nodes = in_page_order(&self.document, self.page, &self.selection);
        draftnook_scene::build_layers(&self.document, &nodes, &self.fonts)
    }

    /// The selected layers as they are shown.
    pub fn selected_items(&self) -> impl Iterator<Item = &SceneItem> {
        self.selection.iter().filter_map(|id| self.scene.item(*id))
    }

    pub(crate) fn canvas_size(&self) -> Size {
        self.canvas_size.unwrap_or_default()
    }

    /// The part of the page that the canvas shows.
    pub(crate) fn visible_area(&self) -> Rect {
        let end = self.canvas_size().to_vec2().to_point();
        Rect::from_points(self.view.to_page(Point::ZERO), self.view.to_page(end))
    }

    /// The app calls this for every frame. The first time, everything is zoomed to fit.
    pub fn set_canvas_size(&mut self, size: Size) {
        self.check_crop();
        self.check_path_edit();
        self.check_pen();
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
        self.change(ops, false);
    }

    /// The same for changes that come from outside. They can be impossible in any way.
    pub fn try_commit(&mut self, ops: Vec<Op>) -> Result<(), OpError> {
        let (settled, ops) = self.settle(ops)?;
        self.record(&settled, ops)
    }

    /// Makes one undo step of what `settle` returned.
    pub(crate) fn record(&mut self, settled: &Document, ops: Vec<Op>) -> Result<(), OpError> {
        self.source.reserve_ids_of(settled);
        let result = self.history.commit(&mut self.source, ops);
        self.refresh();
        result
    }

    /// Like `try_commit`, for an agent. A request that changes nothing makes no undo step,
    /// and returns false.
    pub fn commit_for_agent(&mut self, ops: Vec<Op>) -> Result<bool, OpError> {
        // Even without operations, settling can measure texts again.
        if ops.is_empty() {
            return Ok(false);
        }
        let (settled, ops) = self.settle(ops)?;
        if settled == self.source {
            return Ok(false);
        }
        self.record(&settled, ops)?;
        self.agent_steps.insert(self.position());
        Ok(true)
    }

    /// Runs a command that exists for the user as a step of an agent. It works on `layers` as
    /// if they were selected, and the real selection stays.
    pub(crate) fn as_agent<T>(
        &mut self,
        layers: &[NodeId],
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.finish_typing();
        let selection = std::mem::replace(&mut self.selection, layers.to_vec());
        // The dev mode only stops the user.
        let dev_mode = std::mem::take(&mut self.dev_mode);
        let before = self.position();
        let result = work(self);
        self.dev_mode = dev_mode;
        self.selection = selection;
        if self.position() != before {
            self.agent_steps.insert(self.position());
            self.refresh();
        }
        result
    }

    /// How a step can be taken back. `step` is the position after it.
    pub fn way_back(&self, step: u64) -> WayBack {
        // The panel asks for many steps in every frame, and the history can be long.
        let Some(count) = self.history.undos_to(step) else {
            return WayBack::Gone;
        };
        let mut steps = self.history.steps().take(count);
        match steps.all(|step| self.agent_steps.contains(&step)) {
            true => WayBack::Steps(count),
            false => WayBack::Blocked,
        }
    }

    /// Takes back this step and all after it, but only if agents have made them all.
    /// Returns false if nothing was done.
    pub fn undo_agents_to(&mut self, step: u64) -> bool {
        // A text that the user is still typing is a step of the user.
        self.finish_typing();
        let WayBack::Steps(count) = self.way_back(step) else {
            return false;
        };
        if self.is_dragging() {
            return false;
        }
        for _ in 0..count {
            self.history.undo(&mut self.source);
        }
        self.refresh();
        true
    }

    /// Takes back the last step, but only if an agent has made it. Returns false if the
    /// user has changed something since, or if there is no such step.
    pub fn undo_for_agent(&mut self) -> bool {
        self.finish_typing();
        self.undo_agents_to(self.position())
    }

    /// Where a longer piece of work of an agent begins. See `rewind_agent` and `join_agent`.
    pub fn mark(&mut self) -> Mark {
        // A text that the user is still typing is a step of the user.
        self.finish_typing();
        self.history.mark()
    }

    /// Takes back what an agent has done since the mark, as if it had never happened.
    pub fn rewind_agent(&mut self, mark: &Mark) {
        let before = self.position();
        self.history.rewind(&mut self.source, mark);
        if self.position() != before {
            self.forget_steps_since(self.position());
            self.refresh();
        }
    }

    /// Makes one undo step of what an agent has done since the mark.
    pub fn join_agent(&mut self, mark: &Mark) {
        let end = self.position();
        self.history.join_since(mark);
        if self.history.undos_to(end) == Some(1) && self.agent_steps.contains(&end) {
            let start = self.history.steps().nth(1).unwrap_or_default();
            self.forget_steps_since(start);
            self.agent_steps.insert(end);
        }
    }

    fn forget_steps_since(&mut self, position: u64) {
        self.agent_steps.split_off(&(position + 1));
        self.selections.split_off(&(position + 1));
    }

    /// See `Document::file_id`.
    pub fn file_id(&mut self) -> FileId {
        self.source.file_id()
    }

    pub fn renew_file_id(&mut self) {
        self.source.renew_file_id();
    }

    pub fn reserve_id(&mut self) -> NodeId {
        self.source.reserve_id()
    }

    pub fn reserve_page_id(&mut self) -> PageId {
        self.source.reserve_page_id()
    }

    pub fn reserve_collection_id(&mut self) -> CollectionId {
        self.source.reserve_collection_id()
    }

    pub fn reserve_mode_id(&mut self) -> ModeId {
        self.source.reserve_mode_id()
    }

    pub fn reserve_style_id(&mut self) -> StyleId {
        self.source.reserve_style_id()
    }

    pub fn reserve_variable_id(&mut self) -> VariableId {
        self.source.reserve_variable_id()
    }

    /// With `joins`, the change becomes part of the last undo step.
    pub(crate) fn change(&mut self, ops: Vec<Op>, joins: bool) {
        self.change_with(ops, joins, false);
    }

    pub(crate) fn change_with(&mut self, ops: Vec<Op>, joins: bool, ignore_constraints: bool) {
        if self.dev_mode {
            return;
        }
        let before = self.position();
        let result = self
            .settle_with(ops, ignore_constraints)
            .and_then(|(settled, ops)| {
                self.source.reserve_ids_of(&settled);
                match joins {
                    true => self.history.amend(&mut self.source, ops),
                    false => self.history.commit(&mut self.source, ops),
                }
            });
        if let Err(error) = result {
            debug_assert!(
                error.is_limit(),
                "the editor created an impossible change: {error}"
            );
        }
        if self.position() != before {
            // Steps with a higher number were undone, and nothing leads there any more.
            self.selections.split_off(&(before + 1));
            let first = self.selections.remove(&before).filter(|_| joins);
            let selection = first.unwrap_or_else(|| self.selection.clone());
            self.selections.insert(self.position(), selection);
        }
        self.refresh();
    }

    /// Shows what the operations would do, without doing it.
    pub(crate) fn preview(&mut self, ops: Vec<Op>) {
        self.preview_with(ops, false);
    }

    pub(crate) fn preview_with(&mut self, ops: Vec<Op>, ignore_constraints: bool) {
        if self.dev_mode {
            return;
        }
        match self.settle_with(ops, ignore_constraints) {
            Ok((document, settled)) => {
                self.translated_layer = None;
                if self.preview_layer(&settled) || self.preview_resize(&settled) {
                    return;
                }
                let document = draftnook_scene::laid_out(&document, &self.fonts);
                self.scene = self.build_scene(&document);
                self.preview = Some(document);
            }
            // The canvas keeps showing the last possible state.
            Err(error) => debug_assert!(error.is_limit(), "impossible preview: {error}"),
        }
    }

    /// The canvas can prepare textures before the selected layer starts moving.
    /// While dragging, identify the same original scene even as the preview changes.
    pub fn layer_drag(&self) -> Option<(&Arc<Scene>, NodeId, Vec2)> {
        if self.shows_outlines() || self.document.kind() != DocumentKind::Design {
            return None;
        }
        if let Some((id, delta)) = self.translated_layer {
            return Some((&self.gesture.as_ref()?.before, id, delta));
        }
        let &[id] = self.selection() else { return None };
        (self.preview.is_none() && self.movable_layer(&self.scene, id).is_some()).then_some((
            &self.scene,
            id,
            Vec2::ZERO,
        ))
    }

    /// Reuse the stationary layers during a move, resize or scale. Resizing can
    /// change constraints inside a frame, but must not change its surroundings.
    pub fn layer_preview(&self) -> Option<(&Arc<Scene>, NodeId)> {
        if let Some((base, id, _)) = self.layer_drag() {
            if self.translated_layer.is_some()
                && let Some((_, split)) = &self.gesture.as_ref()?.split
            {
                return Some((split, id));
            }
            return Some((base, id));
        }
        let gesture = self.gesture.as_ref()?;
        let &[id] = self.selection() else { return None };
        if !gesture.resizes_layer()
            || self.shows_outlines()
            || self.document.kind() != DocumentKind::Design
        {
            return None;
        }
        let base = &gesture.before;
        let index = self.movable_layer(base, id)?;
        let old = &base.items[index];
        let new = self.scene.items.get(index)?;
        (new.node == id
            && new.end == old.end
            && self.scene.items[..index] == base.items[..index]
            && self.scene.items[new.end..] == base.items[old.end..]
            && self.scene.patterns == base.patterns)
            .then_some((base, id))
    }

    // Frames keep their geometry when a child moves. Groups and automatic
    // layouts can reposition other layers and require a full rebuild.
    fn movable_layer(&self, scene: &Scene, id: NodeId) -> Option<usize> {
        let index = scene.items.iter().position(|item| item.node == id)?;
        let mut siblings = scene.top_items();
        loop {
            // A preceding sibling mask reaches the selected layer, but masks
            // inside an unrelated subtree are self-contained.
            let (at, item) = siblings.find(|(_, item)| item.mask.is_some() || item.end > index)?;
            let layer = self.document.node(item.node)?;
            if item.mask.is_some()
                || scene.patterns.contains_key(&item.node)
                || layer.component.is_some()
                || layer.component_set.is_some()
                || self.document.layout_around(layer).is_some()
            {
                return None;
            }
            if at == index {
                return Some(index);
            }
            if !matches!(layer.kind, NodeKind::Frame { .. } | NodeKind::Section) {
                return None;
            }
            siblings = scene.children(at);
        }
    }

    // A standalone shape can rebuild just its own path and extent. Keep full
    // layout for text, containers, linked properties and dependent edits.
    fn preview_resize(&mut self, ops: &[Op]) -> bool {
        let Some(gesture) = &self.gesture else {
            return false;
        };
        let &[id] = self.selection() else {
            return false;
        };
        if !gesture.resizes_layer() || self.document.kind() != DocumentKind::Design
            || self.cropping.is_some()
            || !ops.iter().all(|op| matches!(op, Op::Set { node, prop: Prop::Transform(_) | Prop::Size(_) } if *node == id))
        {
            return false;
        }
        let Some(layer) = self.document.node(id) else {
            return false;
        };
        if !matches!(
            layer.kind,
            NodeKind::Rectangle
                | NodeKind::Ellipse { .. }
                | NodeKind::Polygon { .. }
                | NodeKind::Star { .. }
                | NodeKind::Line { .. }
                | NodeKind::Path(_)
        ) || !layer.bindings.is_empty()
            || self.source.node(id) != Some(layer)
        {
            return false;
        }
        let Some(index) = self.movable_layer(&gesture.before, id) else {
            return false;
        };
        let mut document = self.document.clone();
        for op in ops {
            if document.apply(op.clone()).is_err() {
                return false;
            }
        }
        let mut rebuilt = draftnook_scene::build_layers(&document, &[id], &self.fonts);
        let Some(mut item) = rebuilt.items.pop() else {
            return false;
        };
        let mut scene = (*gesture.before).clone();
        item.end = index + 1;
        scene.items[index] = item;
        refresh_frames(&mut scene, &gesture.before, index);
        self.preview = Some(document);
        self.scene = Arc::new(scene);
        true
    }

    /// Moving a layer without changing layout translates its entire subtree.
    /// Match the committed stacking order when crossing frames. Copies and dependent edits still use a full rebuild.
    fn preview_layer(&mut self, ops: &[Op]) -> bool {
        let Some(gesture) = &self.gesture else {
            return false;
        };
        if ops.is_empty() {
            let &[node] = self.selection() else {
                return false;
            };
            if !gesture.moves_layer(node)
                || self.document.kind() != DocumentKind::Design
                || self.movable_layer(&gesture.before, node).is_none()
            {
                return false;
            }
            self.preview = Some(self.document.clone());
            self.scene = Arc::clone(&gesture.before);
            if let Some(gesture) = &mut self.gesture {
                gesture.split = None;
            }
            self.translated_layer = Some((node, Vec2::ZERO));
            return true;
        }
        let Some((
            Op::Set {
                node,
                prop: Prop::Transform(to),
            },
            prefix,
        )) = ops.split_last()
        else {
            return false;
        };
        let Some(layer) = self.document.node(*node) else {
            return false;
        };
        let destination = match prefix {
            [] => None,
            [
                Op::Move {
                    node: moved,
                    parent,
                    index,
                },
            ] if moved == node
                && *index
                    == self
                        .front_of(*parent)
                        .saturating_sub(usize::from(layer.parent == *parent)) =>
            {
                Some(*parent)
            }
            _ => return false,
        };
        let Some(index) = self.movable_layer(&gesture.before, *node) else {
            return false;
        };
        if !gesture.moves_layer(*node)
            || self.document.kind() != DocumentKind::Design
            || self
                .source
                .node(*node)
                .is_none_or(|n| n.transform != layer.transform)
        {
            return false;
        }
        let item = &gesture.before.items[index];
        let before_transform =
            self.document.to_page(layer.parent) * layer.transform.to_affine(layer.size);
        let transform =
            self.document.to_page(destination.unwrap_or(layer.parent)) * to.to_affine(layer.size);
        if transform.as_coeffs()[..4]
            .iter()
            .zip(before_transform.as_coeffs())
            .any(|(a, b)| (a - b).abs() > 1e-9)
        {
            return false;
        }
        let delta = transform.translation() - before_transform.translation();
        let mut document = self.document.clone();
        for op in ops {
            if document.apply(op.clone()).is_err() {
                return false;
            }
        }
        let mut scene = (*gesture.before).clone();
        for child in &mut scene.items[index..item.end] {
            child.transform = Affine::translate(delta) * child.transform;
            child.extent = child.extent + delta;
        }
        if let Some(parent) = destination {
            scene.lift_to_front(index);
            refresh_frames(&mut scene, &gesture.before, index);
            if let Some(id) = parent.node() {
                let Some(at) = self.movable_layer(&scene, id) else {
                    return false;
                };
                let Some(frame) = document.node(id) else {
                    return false;
                };
                if !matches!(frame.kind, NodeKind::Frame { .. } | NodeKind::Section)
                    || frame.auto_layout().is_some()
                    || frame
                        .children
                        .iter()
                        .any(|child| document.node(*child).is_some_and(|n| n.mask.is_some()))
                {
                    return false;
                }
                let dest = scene.items[at].end;
                scene.nest_last(at, item.end - index);
                for i in (0..=at).rev() {
                    if scene.items[i].end > dest && !scene.items[i].clip {
                        scene.refresh_frame_extent(i);
                    }
                }
            }
        } else {
            refresh_frames(&mut scene, &gesture.before, index);
        }
        self.preview = Some(document);
        self.scene = Arc::new(scene);
        // The textures on either side of the layer only need rebuilding
        // when a sibling crosses the split. A new clip alone is cheap.
        let at = self.scene.items.iter().position(|item| item.node == *node);
        if let Some(gesture) = &mut self.gesture {
            if let Some(at) = at.filter(|at| *at != index) {
                if gesture.split.as_ref().is_none_or(|(old, _)| *old != at) {
                    gesture.split = Some((at, Arc::new((*self.scene).clone())));
                }
            } else {
                gesture.split = None;
            }
        }
        self.translated_layer = Some((*node, delta));
        true
    }

    /// Everything that depends on the document is updated here.
    pub(crate) fn refresh(&mut self) {
        self.document = draftnook_scene::laid_out(&self.source, &self.fonts);
        self.leave_missing_page();
        self.preview = None;
        self.translated_layer = None;
        self.scene = self.build_scene(&self.document);
        // Undo, for example, can remove a selected layer.
        self.selection
            .retain(|id| is_reachable(&self.document, *id));
        self.leave_missing_text();
    }

    /// A text that is being edited is shown completely, even if it is too long otherwise.
    fn build_scene(&self, document: &Document) -> Arc<Scene> {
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
}

// Read the original ranges because lifting the last child shortens them.
fn refresh_frames(scene: &mut Scene, before: &Scene, index: usize) {
    for (at, parent) in before.items[..index].iter().enumerate().rev() {
        if parent.end > index && !parent.clip {
            scene.refresh_frame_extent(at);
        }
    }
}

/// Whether the layer exists on a page that people can open. Deleted components that
/// instances still use lie on another one.
pub(crate) fn is_reachable(document: &Document, id: NodeId) -> bool {
    let page = document.page_of(id);
    page.is_some_and(|page| page != PageId::REMOVED)
}

/// The value, if all have the same one.
pub(crate) fn common(mut all: impl Iterator<Item = Option<NodeId>>) -> Option<NodeId> {
    let first = all.next()??;
    all.all(|other| other == Some(first)).then_some(first)
}

/// This name, or the first one with a number that is free.
pub(crate) fn free_name(name: &str, is_free: impl Fn(&str) -> bool) -> String {
    let numbered = (2..).map(|number| format!("{name} {number}"));
    let mut names = [name.to_owned()].into_iter().chain(numbered);
    names.find(|name| is_free(name)).unwrap_or_default()
}

/// See `Editor::way_back`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayBack {
    /// With this many steps, all of them from agents.
    Steps(usize),
    /// The user has changed something since, and that must not get lost.
    Blocked,
    /// It was taken back already.
    Gone,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Modifiers};
    use draftnook_doc::{AutoLayout, Color, Direction, DocumentKind, Gap, Parent, Subtree, sample};

    const NONE: Modifiers = Modifiers::NONE;

    #[test]
    fn calculated_positions_are_not_saved() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut frame = Node::frame(page, "Frame", Rect::new(10.0, 0.0, 200.0, 100.0));
        frame.layout = Some(AutoLayout {
            gap: Gap::Fixed(5.0),
            ..AutoLayout::new(Direction::Row)
        });
        let frame = document.add_node(frame).unwrap();
        let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
        let item = Node::rectangle(Parent::Node(frame), "Item", rect, Color::hex(0));
        document.add_node(item.clone()).unwrap();
        let second = document.add_node(item).unwrap();
        let mut editor = Editor::new(document.clone());
        let left = |editor: &Editor| editor.document.node(second).unwrap().transform.position.x;
        assert_eq!(left(&editor), 25.0);
        assert_eq!(editor.scene.item(second).unwrap().bounds().x0, 35.0);
        assert_eq!(editor.source, document);

        // What leaves the layout starts from the place where it was shown.
        editor.move_layers(&[second], page, 1);
        assert_eq!(left(&editor), 35.0);
        editor.run(Command::Undo);
        assert_eq!(left(&editor), 25.0);
        assert_eq!(editor.source.pages(), document.pages());
    }

    #[test]
    fn steps_of_agents_go_back_together_but_never_those_of_the_user() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut editor = Editor::new(document);
        let add = |editor: &mut Editor| {
            let node = Node::frame(page, "Frame", Rect::new(0.0, 0.0, 10.0, 10.0));
            let id = editor.reserve_id();

            let subtree = Subtree::single(id, node);
            let op = Op::Insert {
                subtree,
                parent: page,
                index: 0,
            };
            assert_eq!(editor.commit_for_agent(vec![op]), Ok(true));
            editor.position()
        };
        let steps = [add(&mut editor), add(&mut editor), add(&mut editor)];
        assert_eq!(
            steps.map(|step| editor.way_back(step)),
            [3, 2, 1].map(WayBack::Steps)
        );
        assert!(editor.undo_agents_to(steps[1]));
        assert_eq!(editor.document().nodes().count(), 1);
        assert_eq!(editor.way_back(steps[2]), WayBack::Gone);
        assert!(!editor.undo_agents_to(steps[2]));

        // Redo brings the same steps back.
        editor.run(Command::Redo);
        editor.run(Command::Redo);
        assert_eq!(editor.way_back(steps[0]), WayBack::Steps(3));

        let layer = editor.document().pages()[0].children[0];
        editor.select(layer);
        editor.run(Command::Duplicate);
        let last = add(&mut editor);
        assert_eq!(editor.way_back(steps[0]), WayBack::Blocked);
        assert!(!editor.undo_agents_to(steps[0]));
        assert_eq!(editor.document().nodes().count(), 5);
        assert!(editor.undo_agents_to(last));
        assert_eq!(editor.document().nodes().count(), 4);
    }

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
        editor.pointer_down((505.0, 5.0).into(), NONE);
        assert_eq!(editor.selection, [node]);
        editor.commit(vec![Op::Remove { node }]);
        assert!(editor.selection.is_empty());
        editor.run(Command::Undo);
        editor.pointer_down((505.0, 5.0).into(), NONE);
        editor.pointer_down((495.0, 5.0).into(), NONE);
        assert!(editor.selection.is_empty());
    }

    #[test]
    fn a_deleted_layer_returns_to_its_place() {
        let mut editor = Editor::new(sample::cards(10));
        let before = editor.document.clone();
        editor.selection = vec![editor.scene().items[4].node];
        editor.run(Command::Delete);
        assert_eq!(editor.scene().items.len(), 9);
        assert!(!editor.is_enabled(Command::Delete));
        editor.run(Command::Undo);
        assert_eq!(editor.document, before);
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

    #[test]
    fn a_deck_always_has_a_slide() {
        let mut deck = Editor::new(Document::of_kind(DocumentKind::Deck));
        let first = deck.document().slides()[0];
        let place = |deck: &Editor, index: usize| {
            let slide = deck.document().slides()[index];
            deck.document().node(slide).unwrap().transform.position.x
        };
        deck.selection = vec![first];
        deck.run(Command::Duplicate);
        assert_eq!(deck.document().slides().len(), 2);
        assert_eq!(place(&deck, 1), 2120.0);

        // The second one takes the place of the first one.
        deck.selection = vec![first];
        deck.run(Command::Delete);
        assert_eq!(place(&deck, 0), 0.0);
        let second = deck.document().slides()[0];
        deck.selection = vec![second];
        deck.run(Command::Delete);
        let slides = deck.document().slides();
        assert!(slides.len() == 1 && slides[0] != second);
        deck.run(Command::Undo);
        assert_eq!(deck.document().slides(), [second]);
        assert!(!deck.is_enabled(Command::AddPage));
        assert!(!deck.is_enabled(Command::StickyTool));
    }
}
