//! Components, and changes of layers that belong to an instance.

use std::collections::{BTreeMap, BTreeSet};

use draftnook_doc::kurbo::Size;
use draftnook_doc::{
    BindTarget, Component, Constraint, Document, Node, NodeId, NodeKind, Op, Origin, Override,
    Page, PageId, Parent, Prop, Property, PropertyValue, Sizing, Subtree, TextContent,
};

use crate::Editor;
use crate::components::properties::set_default;
use crate::design_system::deletion::hide_linked_colors;
use crate::editor::common;
use crate::text::resized;

impl Editor {
    /// Frames become components. Everything else gets a frame first.
    pub(crate) fn create_component(&mut self) {
        let is_plain = |id: &NodeId| {
            let node = self.document.node(*id);
            let is_frame = node.is_some_and(Node::is_frame);
            is_frame && self.document.instance(*id).is_none()
        };
        let is_wrapped = !self.selection.iter().all(is_plain);
        if is_wrapped {
            self.wrap_selection(NodeKind::Frame { clip: false });
        }
        let ops = self.selection.iter().map(|id| Op::Set {
            node: *id,
            prop: Prop::Component(Some(Component::default())),
        });
        self.change(ops.collect(), is_wrapped);
    }

    /// Whether this is a component, an instance or a part of one.
    pub fn is_component(&self, id: NodeId) -> bool {
        let node = self.document.node(id);
        let is_component = |node: &Node| node.component.is_some() || node.component_set.is_some();
        node.is_some_and(is_component) || self.document.origin(id).is_some()
    }

    /// Whether this component was deleted while instances still use it.
    pub fn is_removed(&self, component: NodeId) -> bool {
        let place = self.source.place(component);
        let is_hidden = |(parent, _)| parent == Parent::Page(PageId::REMOVED);
        place.is_some_and(is_hidden) && !component.is_shared()
    }

    pub(crate) fn can_create_component(&self) -> bool {
        // A set cannot be a component itself.
        self.selected_nodes()
            .all(|node| node.component_set.is_none())
            && self.selected_nodes().any(|node| node.component.is_none())
    }

    /// The component that all selected instances show.
    pub fn selected_component(&self) -> Option<NodeId> {
        common(self.selection.iter().map(|id| {
            let instance = self.document.instance(*id);
            instance.map(|instance| instance.component)
        }))
    }

    /// The components that the selected instances can show without containing themselves.
    pub fn swap_options(&self) -> Vec<NodeId> {
        let origins = self
            .selection
            .iter()
            .filter_map(|id| self.document.origin(*id));
        let instances = origins.map(|origin| origin.instance).collect();
        self.offered(self.selected_component(), &instances)
    }

    /// The components to choose from for a property, the preferred ones first.
    pub fn property_options(&self, property: &Property, current: Option<NodeId>) -> Vec<NodeId> {
        let mut places: BTreeSet<_> = self
            .selection
            .iter()
            .filter_map(|id| Some(self.document.origin(*id)?.instance))
            .collect();
        if let Some(owner) = self.selected_owner() {
            places.extend(self.source.layers_with(owner, property.id));
        }
        let mut options = self.offered(current, &places);
        options.sort_by_key(|id| !property.preferred.contains(id));
        options
    }

    /// All components, except for those that contain one of these layers.
    fn offered(&self, current: Option<NodeId>, places: &BTreeSet<NodeId>) -> Vec<NodeId> {
        let is_allowed = |component: &NodeId| {
            let mut places = places.iter();
            !places.any(|place| self.source.contains(*component, *place))
        };
        let components = self.source.components().map(|(_, component)| component);
        // One variant stands for its set. If the set is shown already, that is the one.
        let current_set = current.and_then(|id| self.source.set_of(id));
        let is_listed = |component: &NodeId| match self.source.set_of(*component) {
            set if set.is_some() && set == current_set => Some(*component) == current,
            _ => self.source.default_variant(*component) == *component,
        };
        let shared = self.library_components().into_iter();
        let shared = shared.flat_map(|(_, _, components)| components);
        // The current one stands for its set, also if that comes from a library.
        let is_current =
            |id: &NodeId| current_set.is_some() && self.source.set_of(*id) == current_set;
        let shared = shared.map(|id| current.filter(|_| is_current(&id)).unwrap_or(id));
        components
            .filter(is_listed)
            .chain(shared)
            .filter(is_allowed)
            .collect()
    }

    /// The selected instances show another component.
    pub fn swap_component(&mut self, new: NodeId) {
        self.commit(self.swap_ops(&self.selection, new));
    }

    /// What this layer, as a part of an instance, shows differently than the component.
    /// For an instance, this includes the layers inside of it.
    pub fn changes(&self, id: NodeId) -> Vec<&Override> {
        let Some(origin) = self.document.origin(id) else {
            return vec![];
        };
        let instance = self.source.node(origin.instance).and_then(Node::instance);
        let changes = instance.into_iter().flat_map(|shown| &shown.overrides);
        changes
            .filter(|change| change.path.starts_with(&origin.path))
            .collect()
    }

    /// The layer that a change of the selected instance belongs to. `None` if the
    /// component does not have it any more.
    pub fn changed_layer(&self, id: NodeId, change: &Override) -> Option<&Node> {
        let instance = self.document.origin(id)?.instance;
        let layer = self.document.id_inside(instance, &change.path);
        self.document.node(layer)
    }

    /// Takes back one change of the selected layers.
    pub fn reset_change(&mut self, change: &Override) {
        self.change_instances(|_, node, _| node.reset(&change.path, &change.prop));
    }

    pub(crate) fn reset_instances(&mut self) {
        self.change_instances(|_, node, origin| {
            if let NodeKind::Instance(instance) = &mut node.kind {
                let is_inside = |change: &Override| change.path.starts_with(&origin.path);
                instance.overrides.retain(|change| !is_inside(change));
            }
        });
    }

    pub(crate) fn go_to_component(&mut self) {
        if let Some(component) = self.selected_component() {
            self.show_component(component);
        }
    }

    /// Shows and selects the component, also on another page.
    pub fn show_component(&mut self, component: NodeId) {
        let place = self.source.components().find(|(_, id)| *id == component);
        if let Some((page, _)) = place {
            self.show_layer(page, component);
        }
    }

    pub fn show_layer(&mut self, page: PageId, layer: NodeId) {
        self.show_page(page);
        self.select(layer);
        self.zoom_to_selection();
    }

    /// The instances become ordinary layers that look the same.
    pub(crate) fn detach_instances(&mut self) {
        let mut ops = vec![];
        for id in self.selection.clone() {
            let is_instance = self.document.instance(id).is_some();
            let Some(subtree) = self.document.detached(id).filter(|_| is_instance) else {
                continue;
            };
            let Some((parent, index)) = self.document.place(id) else {
                continue;
            };
            let Ok(mut subtree) = self.source.renumber(&subtree) else {
                continue;
            };
            // The layer itself stays the same one, for everything that refers to it.
            if let Some(node) = subtree.nodes.remove(&subtree.root) {
                for child in &node.children {
                    if let Some(child) = subtree.nodes.get_mut(child) {
                        child.parent = Parent::Node(id);
                    }
                }
                subtree.root = id;
                subtree.nodes.insert(id, node);
            }
            ops.push(Op::Remove { node: id });
            ops.push(Op::Insert {
                subtree,
                parent,
                index,
            });
        }
        self.commit(ops);
    }

    /// The deleted layer that is or contains this component.
    pub(crate) fn removed_layer(&self, component: NodeId) -> Option<NodeId> {
        if component.is_shared() {
            return None;
        }
        let mut layer = component;
        loop {
            match self.source.node(layer)?.parent {
                Parent::Page(page) => return (page == PageId::REMOVED).then_some(layer),
                Parent::Node(parent) => layer = parent,
            }
        }
    }

    /// Brings a deleted component back, on the page that is shown.
    pub(crate) fn restore_component(&mut self) {
        let component = self.selected_component();
        let Some(node) = component.and_then(|id| self.removed_layer(id)) else {
            return;
        };
        let parent = Parent::Page(self.page);
        let index = self.front_of(parent);
        self.commit(vec![Op::Move {
            node,
            parent,
            index,
        }]);
        self.select_new(vec![node]);
        self.zoom_to_selection();
    }

    /// Changes the instances in the document that show the selected layers.
    pub(crate) fn change_instances(&mut self, change: impl Fn(&Document, &mut Node, &Origin)) {
        let ops = self.instance_ops(&self.source, &self.selection, change);
        self.commit(ops);
    }

    /// Lets instances show another component. Changes stay where they fit.
    pub fn swap_ops(&self, instances: &[NodeId], new: NodeId) -> Vec<Op> {
        self.instance_ops(
            &self.source_with(new),
            instances,
            |document, node, origin| {
                show(document, node, origin, new);
            },
        )
    }

    fn instance_ops(
        &self,
        document: &Document,
        layers: &[NodeId],
        change: impl Fn(&Document, &mut Node, &Origin),
    ) -> Vec<Op> {
        let mut changed = BTreeMap::new();
        for origin in layers.iter().filter_map(|id| self.document.origin(*id)) {
            let node = changed.entry(origin.instance);
            let node = node.or_insert_with(|| self.source.node(origin.instance).cloned());
            if let Some(node) = node {
                change(document, node, origin);
            }
        }
        let ops = changed.into_iter().filter_map(|(id, node)| {
            let kind = node?.kind;
            let is_new = self.source.node(id)?.kind != kind;
            is_new.then_some(Op::Set {
                node: id,
                prop: Prop::Kind(kind),
            })
        });
        ops.collect()
    }

    /// Whether a selected layer is a part of an instance. Its structure comes from the
    /// component and cannot be changed here.
    pub fn is_structure_fixed(&self) -> bool {
        let mut ids = self.selection.iter();
        ids.any(|id| self.document.is_inside_instance(*id))
    }

    /// Changes of layers inside of an instance become overrides of the instance. `document`
    /// is the source after all operations before this one.
    pub(crate) fn to_source(&self, document: &Document, op: Op) -> Vec<Op> {
        let shows =
            |parent| matches!(parent, Parent::Node(id) if self.document.origin(id).is_some());
        match op {
            Op::Insert { parent, .. } if shows(parent) => vec![],
            Op::Move { node, parent, .. }
                if shows(parent) || self.document.is_inside_instance(node) =>
            {
                vec![]
            }
            Op::Remove { node } if self.document.is_inside_instance(node) => {
                let prop = Prop::Visible(false);
                Vec::from_iter(self.overridden(document, node, prop))
            }
            Op::Remove { node } => removal(document, node),
            Op::Set { node, prop } => {
                let is_whole = matches!(prop, Prop::Kind(NodeKind::Instance(_)));
                let origin = self.document.origin(node);
                match origin {
                    Some(origin) if !is_whole && (!origin.path.is_empty() || !prop.is_own()) => {
                        Vec::from_iter(self.overridden(document, node, prop))
                    }
                    _ => {
                        let default = default_change(document, node, &prop);
                        default
                            .into_iter()
                            .flatten()
                            .chain([Op::Set { node, prop }])
                            .collect()
                    }
                }
            }
            op => vec![op],
        }
    }

    /// The component that decides about this property of a layer. `None` if the property
    /// can be changed here. The value has to be a new one.
    pub fn decided_by(&self, id: NodeId, prop: &Prop) -> Option<NodeId> {
        let origin = self.document.origin(id)?;
        let shown = self.document.node(id)?;
        let is_root = origin.path.is_empty();
        if (is_root && prop.is_own()) || !split(shown, shown, prop.clone(), true).is_empty() {
            return None;
        }
        // The nearest instance around the layer shows it.
        let mut around = if is_root { id } else { shown.parent.node()? };
        loop {
            if let Some(instance) = self.document.instance(around) {
                return Some(instance.component);
            }
            around = self.document.node(around)?.parent.node()?;
        }
    }

    /// A component that fills the layout around it can have another size than the saved
    /// one. Where no layout stretches its instance, that starts with the size on the screen.
    pub fn keep_shown_size(&self, subtree: &mut Subtree, parent: Parent) {
        let Some(node) = subtree.nodes.get_mut(&subtree.root) else {
            return;
        };
        let Some(component) = node.instance().map(|instance| instance.component) else {
            return;
        };
        let is_arranged = parent.node().and_then(|id| self.document.node(id));
        if is_arranged.is_some_and(|frame| frame.auto_layout().is_some()) {
            return;
        }
        let document = self.source_with(component);
        let shown = document.shown_in(node, &[]);
        if shown.is_some_and(|shown| shown.sizing.contains(&Sizing::Fill)) {
            let prop = Prop::Size(node.size);
            node.change(&[], prop.clone());
            forget_same(&document, node, &[], &prop);
        }
    }

    fn overridden(&self, document: &Document, id: NodeId, prop: Prop) -> Option<Op> {
        let origin = self.document.origin(id)?;
        let shown = self.document.node(id)?;
        let old = document.node(origin.instance)?;
        let mut new = old.clone();
        let current = document.shown_in(old, &origin.path);
        let current = current.unwrap_or_else(|| shown.clone());
        let is_direct = origin.path.is_empty() || self.document.layout_around(shown).is_some();
        for prop in split(shown, &current, prop, is_direct) {
            let (path, prop) = document.as_value(&origin.path, prop);
            new.change(&path, prop.clone());
            forget_same(document, &mut new, &path, &prop);
        }
        (new != *old).then_some(Op::Set {
            node: origin.instance,
            prop: Prop::Kind(new.kind),
        })
    }
}

/// Gives an instance, or one inside of it, another component.
pub(crate) fn show(document: &Document, node: &mut Node, origin: &Origin, new: NodeId) {
    let Some(shown) = &origin.shows else {
        return;
    };
    document.swap_component(node, &origin.path, shown.component, new);
    if !origin.path.is_empty() {
        let (path, prop) = document.as_value(&origin.path, Prop::Swap(new));
        forget_same(document, node, &path, &prop);
    }
}

/// A property decides about this layer of a component, so its default has to change.
fn default_change(document: &Document, node: NodeId, prop: &Prop) -> Option<Vec<Op>> {
    let value = match prop {
        Prop::Kind(NodeKind::Text(content)) => PropertyValue::Text(content.text.clone()),
        Prop::Kind(NodeKind::Instance(shown)) => PropertyValue::Component(shown.component),
        prop => PropertyValue::from_prop(prop)?,
    };
    let (owner, property) = document.linked(node, value.kind())?;
    (property.default != value).then(|| set_default(document, owner, property.id, &value))
}

/// What is the same as in the component should follow it again.
pub(crate) fn forget_same(document: &Document, node: &mut Node, path: &[NodeId], prop: &Prop) {
    let mut plain = node.clone();
    plain.reset(path, prop);
    if let Prop::Value(id, _) = prop {
        let value = |node: &Node| document.value_in(node, path, *id);
        if value(node) == value(&plain) {
            *node = plain;
        }
        return;
    }
    let shown = |node: &Node| {
        let mut shown = document.shown_in(node, path)?;
        hide_linked_colors(&mut shown);
        Some(shown)
    };
    if shown(node) == shown(&plain) {
        *node = plain;
    }
}

/// Deletes a layer. Components that instances still need move to a page that nobody sees.
fn removal(document: &Document, node: NodeId) -> Vec<Op> {
    let dropped: BTreeSet<_> = document.with_descendants(node).into_iter().collect();
    let needed = document.needed_components(&dropped);
    let mut ops = vec![];
    let parent = Parent::Page(PageId::REMOVED);
    let count = match document.children(parent) {
        Some(children) => children.len(),
        None if needed.is_empty() => 0,
        None => {
            let page = Page::new(PageId::REMOVED, "Removed components");
            let index = document.pages().len();
            ops.push(Op::InsertPage { page, index });
            0
        }
    };
    for (offset, id) in needed.iter().enumerate() {
        let Some(component) = document.node(*id) else {
            continue;
        };
        ops.push(Op::Move {
            node: *id,
            parent,
            index: count + offset,
        });
        // On the page, it stays where it was. This is where it comes back.
        let place = document.to_page(component.parent);
        let place = place * component.transform.to_affine(component.size);
        let transform = component.transform.with_affine(place, component.size);
        ops.push(Op::Set {
            node: *id,
            prop: Prop::Transform(transform),
        });
    }
    if !needed.contains(&node) {
        ops.push(Op::Remove { node });
    }
    ops
}

/// The changes that an instance can store. `shown` is the layer on the screen, and
/// `current` is what the instance has stored so far. See `stored_size` for `is_direct`.
fn split(shown: &Node, current: &Node, prop: Prop, is_direct: bool) -> Vec<Prop> {
    match prop {
        // The text and its look are separate, so that a label of its own still gets the
        // new font of the component.
        Prop::Kind(NodeKind::Text(new)) => {
            let NodeKind::Text(old) = &shown.kind else {
                return vec![];
            };
            let look = |content: &TextContent| TextContent {
                text: String::new(),
                ..content.clone()
            };
            let text = (new.text != old.text).then(|| Prop::Text(new.text.clone()));
            let look = (look(&new) != look(old)).then(|| Prop::Kind(NodeKind::Text(look(&new))));
            text.into_iter().chain(look).collect()
        }
        // A group is as large as its layers, whose places belong to the component.
        Prop::Size(_) if shown.kind.is_group() => vec![],
        Prop::Size(new) if new == shown.size => {
            // It comes from a variable, and should stay without it.
            let is_size = |target| matches!(target, &BindTarget::Width | &BindTarget::Height);
            let is_bound = shown.bindings.keys().any(is_size);
            Vec::from_iter(is_bound.then_some(prop))
        }
        Prop::Size(new) => {
            let is_new = [
                new.width != shown.size.width,
                new.height != shown.size.height,
            ];
            let size = stored_size(shown, current, new, is_direct);
            let mut sizing = shown.sizing;
            for axis in [0, 1] {
                if is_new[axis] {
                    sizing[axis] = Sizing::Fixed;
                }
            }
            let mut props = vec![Prop::Size(size), Prop::Sizing(sizing)];
            if let NodeKind::Text(content) = &current.kind {
                let sizing = resized(content.sizing, is_new[1]);
                let content = TextContent {
                    text: String::new(),
                    sizing,
                    ..content.clone()
                };
                props.push(Prop::Kind(NodeKind::Text(content)));
            }
            props
        }
        Prop::Sizing(new) => {
            // Where the size is fixed from now on, it stays as it is on the screen.
            let stays =
                |axis: usize| new[axis] == Sizing::Fixed && current.sizing[axis] != Sizing::Fixed;
            let kept = stored_size(shown, current, shown.size, is_direct);
            let mut size = current.size;
            if stays(0) {
                size.width = kept.width;
            }
            if stays(1) {
                size.height = kept.height;
            }
            let size = (size != current.size).then_some(Prop::Size(size));
            size.into_iter().chain([prop]).collect()
        }
        Prop::Layout(Some(new)) => {
            let is_allowed = shown
                .layout
                .as_ref()
                .is_some_and(|old| old.with_distances(&new) == new);
            Vec::from_iter(is_allowed.then_some(Prop::Layout(Some(new))))
        }
        // The place and the name of a layer belong to the component.
        Prop::Transform(_)
        | Prop::Name(_)
        | Prop::Locked(_)
        | Prop::Absolute(_)
        | Prop::Constraints(_)
        | Prop::Grid(_)
        | Prop::Exports(_)
        | Prop::Annotations(_)
        | Prop::Notes(_)
        | Prop::Interactions(_)
        | Prop::Scroll(_)
        | Prop::WhenScrolled(_)
        | Prop::Ready(_)
        | Prop::Layout(None)
        | Prop::Component(_)
        | Prop::ComponentSet(_)
        | Prop::Link(..) => vec![],
        prop => vec![prop],
    }
}

/// Which size an instance has to store, so that a layer inside gets this one on the screen.
/// Without an auto layout around it, a layer also follows its frame, and the difference
/// comes on top of the stored size. `is_direct` is true if that cannot happen.
fn stored_size(shown: &Node, current: &Node, new: Size, is_direct: bool) -> Size {
    let along = |axis: usize, shown_length: f64, current_length: f64, new: f64| {
        // shortcut: a frame that hugs its content and is attached to both sides of the frame
        // around it gets the difference on top, until someone needs that.
        if is_direct || shown.sizing[axis] == Sizing::Hug {
            return new;
        }
        let length = match shown.constraints[axis] {
            Constraint::Scale if shown_length > 0.0 => new * current_length / shown_length,
            _ => new + current_length - shown_length,
        };
        length.max(0.0)
    };
    let (from, to) = (shown.size, current.size);
    Size::new(
        along(0, from.width, to.width, new.width),
        along(1, from.height, to.height, new.height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{AutoLayout, Color, Direction, Fill};

    /// A button with a label, and two instances of it.
    fn example() -> (Editor, NodeId, NodeId, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut button = Node::frame(page, "Button", Rect::new(0.0, 0.0, 80.0, 30.0));
        button.layout = Some(AutoLayout {
            padding: [10.0; 4],
            ..AutoLayout::new(Direction::Row)
        });
        button.sizing = [Sizing::Hug; 2];
        let button = document.add_node(button).unwrap();
        let kind = NodeKind::Text(TextContent::new("Label"));
        let label = Node::new(Parent::Node(button), "Label", Rect::ZERO, kind);
        let mut editor = Editor::new(document);
        let label = Op::Insert {
            subtree: draftnook_doc::Subtree::single(editor.source.reserve_id(), label),
            parent: Parent::Node(button),
            index: 0,
        };
        editor.commit(vec![label]);
        let label = editor.document.node(button).unwrap().children[0];
        editor.select(button);
        editor.run(Command::CreateComponent);
        let copies = [(); 2].map(|()| {
            editor.select(button);
            editor.run(Command::Duplicate);
            editor.selection[0]
        });
        (editor, button, label, copies)
    }

    impl Editor {
        fn move_to_page(&mut self, node: NodeId, page: PageId) {
            let parent = Parent::Page(page);
            let index = 0;
            self.commit(vec![Op::Move {
                node,
                parent,
                index,
            }]);
        }
    }

    fn set(editor: &mut Editor, node: NodeId, prop: Prop) {
        editor.commit(vec![Op::Set { node, prop }]);
    }

    fn label_with(editor: &Editor, id: NodeId, text: &str, size: f64) -> Prop {
        let content = editor.text(id).unwrap().clone();
        let text = text.to_owned();
        Prop::Kind(NodeKind::Text(TextContent {
            text,
            size,
            ..content
        }))
    }

    #[test]
    fn a_copy_of_a_component_is_an_instance() {
        let (mut editor, button, _, [first, second]) = example();
        for id in [first, second] {
            let instance = editor.source.node(id).unwrap().instance().unwrap();
            assert_eq!(instance.component, button);
            assert!(instance.overrides.is_empty());
        }
        // Creating is one step, also with a new frame.
        let page = Parent::Page(editor.page());
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let node = Node::rectangle(page, "Icon", rect, Color::hex(0));
        let icon = editor.source.add_node(node).unwrap();
        editor.refresh();
        let before = editor.source.clone();
        editor.select(icon);
        editor.run(Command::CreateComponent);
        let component = editor.document.node(editor.selection[0]).unwrap();
        assert!(component.component.is_some());
        assert_eq!(component.children, [icon]);
        assert!(!editor.is_enabled(Command::CreateComponent));
        editor.run(Command::Undo);
        assert_eq!(editor.source.node(icon), before.node(icon));
        assert_eq!(editor.source.pages(), before.pages());
    }

    #[test]
    fn a_filling_component_keeps_its_size_on_a_page() {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut column = Node::frame(page, "Column", Rect::new(0.0, 0.0, 340.0, 400.0));
        column.layout = Some(AutoLayout::new(Direction::Column));
        let column = document.add_node(column).unwrap();
        let mut bar = Node::frame(
            Parent::Node(column),
            "Bar",
            Rect::new(0.0, 0.0, 100.0, 48.0),
        );
        bar.sizing = [Sizing::Fill, Sizing::Fixed];
        bar.component = Some(Component::default());
        let bar = document.add_node(bar).unwrap();
        let mut editor = Editor::new(document);
        let size = |editor: &Editor| {
            let node = editor.document.node(editor.selection[0]).unwrap();
            (node.parent == page, node.size)
        };
        // From the list of components, next to the original, and from the clipboard.
        editor.place_component(bar, None);
        assert_eq!(size(&editor), (true, Size::new(340.0, 48.0)));
        let instance = editor.selection[0];
        editor.move_layers(&[instance], Parent::Node(column), 0);
        set(&mut editor, column, Prop::Size(Size::new(500.0, 400.0)));
        editor.select(instance);
        assert_eq!(size(&editor), (false, Size::new(500.0, 48.0)));
        editor.select(bar);
        let text = editor.copy().unwrap();
        editor.run(Command::Duplicate);
        assert_eq!(size(&editor), (false, Size::new(500.0, 48.0)));
        assert!(editor.changes(editor.selection[0]).is_empty());
        editor.selection.clear();
        editor.paste(&text, crate::PastePlace::Center);
        assert_eq!(size(&editor), (true, Size::new(500.0, 48.0)));
    }

    /// What a layer has and how large it is on the screen.
    fn shown(editor: &Editor, id: NodeId) -> (Size, [Sizing; 2]) {
        let node = editor.document.node(id).unwrap();
        (node.size, node.sizing)
    }

    #[test]
    fn an_instance_has_its_own_padding_and_gap() {
        let (mut editor, button, label, [first, second]) = example();
        let before = editor.source.clone();
        let width = |editor: &Editor, id| shown(editor, id).0.width;
        let old = width(&editor, first);
        let mut layout = editor.document.node(first).unwrap().layout.clone().unwrap();
        layout.padding = [10.0, 30.0, 10.0, 30.0];
        set(&mut editor, first, Prop::Layout(Some(layout.clone())));
        assert_eq!(width(&editor, first), old + 40.0);
        assert_eq!(width(&editor, second), old);
        assert_eq!(editor.changes(first).len(), 1);

        // How the layers are arranged still comes from the component.
        let refused = AutoLayout {
            direction: Direction::Column,
            ..layout
        };
        let unchanged = editor.source.clone();
        assert!(
            editor
                .decided_by(first, &Prop::Layout(Some(refused.clone())))
                .is_some()
        );
        set(&mut editor, first, Prop::Layout(Some(refused.clone())));
        set(&mut editor, first, Prop::Layout(None));
        assert_eq!(editor.source, unchanged);
        let red = vec![Fill::solid(Color::hex(0xFF0000))];
        set(&mut editor, button, Prop::Fills(red.clone()));
        set(
            &mut editor,
            button,
            Prop::Layout(Some(AutoLayout {
                padding: [2.0; 4],
                ..refused
            })),
        );
        let node = editor.document.node(first).unwrap();
        let layout = node.layout.as_ref().unwrap();
        assert_eq!(node.fills, red);
        assert_eq!(layout.direction, Direction::Column);
        assert_eq!(layout.padding, [10.0, 30.0, 10.0, 30.0]);
        editor.run(Command::Undo);
        editor.run(Command::Undo);

        let change = editor.changes(first)[0].clone();
        editor.select(first);
        editor.reset_change(&change);
        assert_eq!(editor.source, before);
        // A text that breaks its lines.
        let inner = editor.document.id_inside(first, &[label]);
        let size = shown(&editor, inner).0;
        set(&mut editor, inner, Prop::Size(Size::new(20.0, size.height)));
        assert_eq!(shown(&editor, inner).0.width, 20.0);
        assert_eq!(
            editor.text(inner).unwrap().sizing,
            draftnook_doc::TextSizing::AutoHeight
        );
        assert_eq!(width(&editor, first), 40.0);
        editor.select(inner);
        editor.run(Command::ResetInstance);
        assert_eq!(editor.source, before);
    }

    /// A row with a bar that fills it, and an instance that is 100 wider.
    fn wide_instance(layout: Option<AutoLayout>) -> (Editor, NodeId, NodeId) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let mut row = Node::frame(page, "Row", Rect::new(0.0, 0.0, 200.0, 40.0));
        row.component = Some(Component::default());
        row.layout = layout;
        let row = document.add_node(row).unwrap();
        let rect = Rect::new(0.0, 0.0, 150.0, 20.0);
        let mut bar = Node::rectangle(Parent::Node(row), "Bar", rect, Color::hex(0));
        bar.sizing = [Sizing::Fill, Sizing::Fixed];
        bar.constraints = [Constraint::Both, Constraint::Start];
        let bar = document.add_node(bar).unwrap();
        let mut editor = Editor::new(document);
        editor.place_component(row, None);
        let instance = editor.selection[0];
        set(&mut editor, instance, Prop::Size(Size::new(300.0, 40.0)));
        let bar = editor.document.id_inside(instance, &[bar]);
        (editor, instance, bar)
    }

    #[test]
    fn a_layer_inside_gets_exactly_the_size_that_was_wanted() {
        // In a layout, the bar fills everything. Without one, it follows the frame.
        for (layout, old) in [
            (Some(AutoLayout::new(Direction::Row)), 300.0),
            (None, 250.0),
        ] {
            let is_arranged = layout.is_some();
            let (mut editor, instance, bar) = wide_instance(layout);
            assert_eq!(shown(&editor, bar).0, Size::new(old, 20.0));
            let before = editor.source.clone();
            // Fixing keeps the size on the screen.
            set(&mut editor, bar, Prop::Sizing([Sizing::Fixed; 2]));
            assert_eq!(
                shown(&editor, bar),
                (Size::new(old, 20.0), [Sizing::Fixed; 2])
            );
            for width in [120.0, 180.0] {
                set(&mut editor, bar, Prop::Size(Size::new(width, 20.0)));
                assert_eq!(
                    shown(&editor, bar),
                    (Size::new(width, 20.0), [Sizing::Fixed; 2])
                );
            }
            // It still follows the frame, from its own size on.
            set(&mut editor, instance, Prop::Size(Size::new(310.0, 40.0)));
            let expected = if is_arranged { 180.0 } else { 190.0 };
            assert_eq!(shown(&editor, bar).0.width, expected);
            for _ in 0..4 {
                editor.run(Command::Undo);
            }
            assert_eq!(editor.source, before);
        }
    }

    #[test]
    fn a_nested_icon_can_be_swapped() {
        // An icon in a button in a card: three levels.
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
        let mut add = |node: Node, is_component: bool| {
            let component = is_component.then(Component::default);
            document.add_node(Node { component, ..node }).unwrap()
        };
        let icons = ["Plus", "Check"].map(|name| {
            let icon = add(Node::frame(page, name, rect), true);
            // Another layer in front, so only the name leads to the same shape.
            if name == "Check" {
                add(
                    Node::rectangle(Parent::Node(icon), "Dot", rect, Color::hex(0)),
                    false,
                );
            }
            let shape = Node::rectangle(Parent::Node(icon), "Shape", rect, Color::hex(0));
            [icon, add(shape, false)]
        });
        let instance = |parent, component| {
            let kind = NodeKind::Instance(draftnook_doc::Instance::new(component));
            Node::new(parent, "Instance", rect, kind)
        };
        let [[plus, old_shape], [check, new_shape]] = icons;
        let button = add(Node::frame(page, "Button", rect), true);
        let icon = add(instance(Parent::Node(button), plus), false);
        let card = add(Node::frame(page, "Card", rect), true);
        let inner_button = add(instance(Parent::Node(card), button), false);
        let shown = add(instance(page, card), false);
        let mut editor = Editor::new(document);

        let id = |path: &[NodeId]| editor.document.id_inside(shown, path);
        let shown_icon = id(&[inner_button, icon]);
        let [shape, other_shape] =
            [old_shape, new_shape].map(|shape| id(&[inner_button, icon, shape]));
        let red = vec![Fill::solid(Color::hex(0xFF0000))];
        set(&mut editor, shape, Prop::Fills(red.clone()));
        let before = editor.source.clone();
        editor.select(shown_icon);
        assert_eq!(editor.selected_component(), Some(plus));
        assert_eq!(editor.swap_options(), [plus, check, button, card]);
        editor.swap_component(check);
        assert_eq!(editor.selected_component(), Some(check));
        assert_eq!(editor.document.node(other_shape).unwrap().fills, red);
        // The component itself still has the old icon.
        let in_card = editor.document.id_inside(inner_button, &[icon]);
        assert_eq!(editor.document.instance(in_card).unwrap().component, plus);
        editor.swap_component(plus);
        assert_eq!(editor.source, before);

        // The icon in the button cannot become a card, which contains the button.
        editor.select(icon);
        assert_eq!(editor.swap_options(), [plus, check]);
        editor.swap_component(card);
        assert_eq!(editor.source, before);
    }

    #[test]
    fn detached_layers_look_the_same() {
        let (mut editor, button, label, [first, second]) = example();
        let inner = editor.document.id_inside(first, &[label]);
        let prop = label_with(&editor, inner, "Own label", 18.0);
        set(&mut editor, inner, prop);
        // The card contains an instance and is shown by another one.
        editor.selection = vec![first, second];
        editor.run(Command::CreateComponent);
        editor.run(Command::Duplicate);
        let card = editor.selection[0];
        let looks = |editor: &Editor| {
            let items = editor.scene().items.iter();
            let looks =
                items.map(|item| format!("{:?} {:?} {:?}", item.transform, item.size, item.fills));
            looks.collect::<Vec<_>>()
        };
        let before = looks(&editor);
        editor.run(Command::DetachInstance);
        assert_eq!(looks(&editor), before);
        assert_eq!(editor.selection, [card]);
        let node = editor.source.node(card).unwrap();
        assert_eq!(node.children.len(), 2);
        // The buttons in the card are still instances, with their own changes.
        for child in node.children.clone() {
            let instance = editor.source.node(child).unwrap().instance().unwrap();
            assert_eq!(instance.component, button);
        }
        assert!(!editor.is_enabled(Command::DetachInstance));
    }

    #[test]
    fn changes_can_be_reset_one_by_one_or_all_at_once() {
        let (mut editor, _, label, [first, _]) = example();
        let inner = editor.document.id_inside(first, &[label]);
        let before = editor.source.clone();
        editor.select(first);
        assert!(!editor.is_enabled(Command::ResetInstance));
        let prop = label_with(&editor, inner, "Own", 20.0);
        set(&mut editor, inner, prop);
        set(&mut editor, first, Prop::Opacity(0.5));
        let change = editor.changes(first)[0].clone();
        assert_eq!(editor.changes(first).len(), 3);
        assert_eq!(editor.changes(inner).len(), 2);
        assert_eq!(editor.changed_layer(first, &change).unwrap().name, "Label");
        editor.reset_change(&change);
        assert_eq!(editor.text(inner).unwrap().text, "Label");
        assert_eq!(editor.text(inner).unwrap().size, 20.0);
        editor.run(Command::ResetInstance);
        assert_eq!(editor.source, before);
    }

    #[test]
    fn a_deleted_component_can_be_restored() {
        let (mut editor, button, _, [first, _]) = example();
        let page = editor.page();
        editor.add_page();
        let other_page = editor.page();
        editor.show_page(page);
        editor.select(button);
        editor.run(Command::Delete);
        editor.select(first);
        assert!(!editor.is_enabled(Command::GoToComponent));
        editor.run(Command::RestoreComponent);
        assert_eq!(editor.selection, [button]);
        assert!(!editor.is_removed(button));

        editor.run(Command::Cut);
        editor.run(Command::Undo);
        editor.move_to_page(button, other_page);
        editor.select(first);
        editor.run(Command::GoToComponent);
        assert_eq!(
            (editor.page(), editor.selection()),
            (other_page, &[button][..])
        );
    }

    #[test]
    fn replaced_fonts_change_the_component() {
        let (mut editor, _, label, [first, _]) = example();
        let mut content = editor.text(label).unwrap().clone();
        content.family = "Missing".to_owned();
        set(&mut editor, label, Prop::Kind(NodeKind::Text(content)));
        assert_eq!(editor.missing_fonts().len(), 1);
        let fonts = [("Missing".to_owned(), "Inter".to_owned())];
        editor.replace_fonts(&BTreeMap::from(fonts));
        assert!(editor.missing_fonts().is_empty());
        assert!(editor.changes(first).is_empty());
    }

    #[test]
    fn cutting_a_component_moves_it() {
        let (mut editor, button, label, [first, _]) = example();
        editor.select(button);
        let text = editor.copy().unwrap();
        let before = editor.source.clone();
        editor.run(Command::Cut);
        assert!(editor.is_removed(button));
        assert_eq!(editor.document.pages().len(), 1);
        // The instances still show it.
        assert_eq!(editor.document.node(first).unwrap().children.len(), 1);
        editor.run(Command::Undo);
        assert_eq!(editor.source.pages(), before.pages());
        editor.run(Command::Redo);

        editor.add_page();
        editor.paste(&text, crate::PastePlace::Center);
        assert_eq!(editor.selection, [button]);
        assert_eq!(
            editor.document.place(button).unwrap().0,
            Parent::Page(editor.page())
        );
        // Now that it exists, pasting again creates an instance.
        editor.paste(&text, crate::PastePlace::Center);
        let copy = editor.selection[0];
        assert_eq!(editor.document.instance(copy).unwrap().component, button);

        // Another file does not know the component. There, it is a new one.
        let mut other = Editor::new(Document::new());
        other.paste(&text, crate::PastePlace::Center);
        let node = other.source.node(other.selection[0]).unwrap();
        assert!(node.component.is_some());
        editor.show_page(editor.document.pages()[0].id);
        editor.select(first);
        let inner = editor.document.id_inside(first, &[label]);
        let own = label_with(&editor, inner, "Own", 16.0);
        set(&mut editor, inner, own);
        let text = editor.copy().unwrap();
        other.paste(&text, crate::PastePlace::Center);
        let node = other.source.node(other.selection[0]).unwrap();
        assert!(node.instance().is_none() && node.component.is_none());
        assert_eq!(other.text(node.children[0]).unwrap().text, "Own");
    }

    #[test]
    fn a_label_of_its_own_still_follows_the_look() {
        let (mut editor, _, label, [first, second]) = example();
        let [own, other] = [first, second].map(|id| editor.document.id_inside(id, &[label]));
        let text = |editor: &Editor, id| {
            let content = editor.text(id).unwrap();
            (content.text.clone(), content.size)
        };
        let width = |editor: &Editor, id| editor.document.node(id).unwrap().size.width;
        let old_width = width(&editor, first);
        let prop = label_with(&editor, own, "A longer label", 16.0);
        set(&mut editor, own, prop);
        assert_eq!(text(&editor, own), ("A longer label".to_owned(), 16.0));
        // The instance grows with its label.
        assert!(width(&editor, first) > old_width + 20.0);
        assert_eq!(width(&editor, second), old_width);

        let prop = label_with(&editor, label, "New", 20.0);
        set(&mut editor, label, prop);
        assert_eq!(text(&editor, own), ("A longer label".to_owned(), 20.0));
        assert_eq!(text(&editor, other), ("New".to_owned(), 20.0));

        // The same text as in the component is no change any more.
        let prop = label_with(&editor, own, "New", 20.0);
        set(&mut editor, own, prop);
        let instance = editor.document.instance(first).unwrap();
        assert!(instance.overrides.is_empty(), "{instance:?}");
    }

    #[test]
    fn only_the_look_of_inner_layers_can_change() {
        let (mut editor, button, label, [first, second]) = example();
        let inner = editor.document.id_inside(first, &[label]);
        let red = vec![Fill::solid(Color::hex(0xFF0000))];
        set(&mut editor, inner, Prop::Fills(red.clone()));
        set(&mut editor, first, Prop::Opacity(0.5));
        assert_eq!(editor.document.node(inner).unwrap().fills, red);
        assert_eq!(editor.document.node(first).unwrap().opacity, 0.5);
        assert_eq!(editor.document.node(second).unwrap().opacity, 1.0);

        // Renaming and moving the original changes nothing about that.
        let page = Parent::Page(editor.page());
        let extra = Node::rectangle(page, "Icon", Rect::new(0.0, 0.0, 5.0, 5.0), Color::hex(0));
        let extra = editor.source.add_node(extra).unwrap();
        editor.refresh();
        editor.move_layers(&[extra], Parent::Node(button), 0);
        editor.rename(label, "Text");
        let shown = editor.document.node(inner).unwrap();
        assert_eq!((shown.name.as_str(), &shown.fills), ("Text", &red));

        let before = editor.source.clone();
        editor.select(inner);
        for command in [Command::Group, Command::Cut, Command::BringToFront] {
            assert!(!editor.is_enabled(command), "{command:?}");
        }
        editor.rename(inner, "Other");
        editor.nudge((10.0, 0.0).into());
        editor.move_layers(&[inner], page, 0);
        editor.move_layers(&[extra], Parent::Node(first), 0);
        assert_eq!(editor.source, before);
        editor.run(Command::Delete);
        assert!(!editor.document.node(inner).unwrap().visible);
        editor.run(Command::Undo);

        // An instance as a whole can get another size.
        set(&mut editor, first, Prop::Size(Size::new(300.0, 100.0)));
        assert_eq!(
            editor.document.node(first).unwrap().size,
            Size::new(300.0, 100.0)
        );
    }
}
