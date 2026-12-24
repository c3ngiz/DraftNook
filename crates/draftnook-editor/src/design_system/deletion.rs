//! Deleting variables and styles. Whatever uses them keeps its look.

use std::collections::BTreeSet;

use draftnook_doc::{
    BindTarget, Collection, CollectionId, Color, ModeId, Modes, Node, NodeId, Op, PageId, PageProp,
    Prop, Style, StyleId, StyleKind, VariableId, VariableValue,
};

use crate::Editor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deletion {
    Variable(VariableId),
    /// Frames that choose this mode then use that of their parent.
    Mode(CollectionId, ModeId),
    Collection(CollectionId),
    Style(StyleId),
}

/// Where something is used.
#[derive(Debug, Default)]
pub struct Uses {
    pub layers: Vec<(PageId, NodeId)>,
    /// The names of styles, variables and pages.
    pub others: Vec<String>,
}

impl Uses {
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.others.is_empty()
    }
}

impl Editor {
    pub fn name_of(&self, deletion: Deletion) -> String {
        let collection = |id| self.document.collections().iter().find(|all| all.id == id);
        let name = match deletion {
            Deletion::Variable(id) => self.document.variable(id).map(|all| &all.name),
            Deletion::Collection(id) => collection(id).map(|all| &all.name),
            Deletion::Style(id) => self.document.style(id).map(|all| &all.name),
            Deletion::Mode(id, mode) => collection(id).and_then(|all| {
                let mode = all.modes.iter().find(|other| other.id == mode);
                mode.map(|mode| &mode.name)
            }),
        };
        name.cloned().unwrap_or_default()
    }

    /// Layers of an instance only count if the instance itself decides to use it.
    pub fn uses(&self, deletion: Deletion) -> Uses {
        let dead = self.dead_variables(deletion);
        let mut uses = Uses::default();
        for page in self.document.pages() {
            let modes = &page.modes;
            if is_dead(page.background, &dead)
                || matches!(deletion, Deletion::Mode(id, mode) if modes.get(&id) == Some(&mode))
            {
                uses.others.push(page.name.clone());
            }
            let ids = page.children.iter();
            for id in ids.flat_map(|id| self.document.with_descendants(*id)) {
                let refers = |id| {
                    let node = self.document.node(id);
                    node.is_some_and(|node| refers(node, deletion, &dead))
                };
                let origin = self.document.origin(id);
                let original = origin.and_then(|origin| {
                    let component = origin.shows.as_ref().map(|shown| shown.component);
                    origin.path.last().copied().or(component)
                });
                if refers(id) && !original.is_some_and(refers) {
                    uses.layers.push((page.id, id));
                }
            }
        }
        for style in self.document.styles() {
            let sample = self.document.sample_of(style.id);
            if sample.is_some_and(|node| refers(&node, deletion, &dead)) {
                uses.others.push(style.name.clone());
            }
        }
        let variables = self.document.collections().iter();
        for variable in variables.flat_map(|all| &all.variables) {
            let mut values = variable.values.values();
            let is_alias = |value: &VariableValue| matches!(value, VariableValue::Alias(id) if dead.contains(id));
            if !dead.contains(&variable.id) && values.any(is_alias) {
                uses.others.push(variable.name.clone());
            }
        }
        uses
    }

    /// Saving removes those of libraries by itself.
    pub fn unused_styles(&self) -> Vec<StyleId> {
        let ids = self.document.styles().iter().map(|style| style.id);
        let ids = ids.filter(|id| !id.is_shared());
        ids.filter(|id| self.uses(Deletion::Style(*id)).is_empty())
            .collect()
    }

    /// Selects as many of these layers as one page shows.
    pub fn select_uses(&mut self, uses: &Uses) {
        let on_this_page = uses.layers.iter().any(|(page, _)| *page == self.page);
        let Some((first, _)) = uses.layers.first() else {
            return;
        };
        if !on_this_page {
            self.show_page(*first);
        }
        self.finish_typing();
        self.selection.clear();
        let page = self.page;
        for (_, id) in uses.layers.iter().filter(|(other, _)| *other == page) {
            self.add_to_selection(*id);
        }
        self.zoom_to_selection();
    }

    /// Everything that used it gets the current values, in one undo step.
    pub fn delete_all(&mut self, deletions: &[Deletion]) {
        for (index, deletion) in deletions.iter().enumerate() {
            self.change(self.deletion(*deletion), index > 0);
        }
    }

    /// The same for an agent.
    pub fn delete_for_agent(&mut self, deletions: &[Deletion]) {
        self.as_agent(&[], |editor| editor.delete_all(deletions));
    }

    fn deletion(&self, deletion: Deletion) -> Vec<Op> {
        let dead = self.dead_variables(deletion);
        let mut ops = vec![Op::SetCollections(
            self.collections_without(deletion, &dead),
        )];
        let mut styles = self.document.styles().to_vec();
        styles.retain(|style| deletion != Deletion::Style(style.id));
        for style in &mut styles {
            if let Some(mut sample) = self.document.sample_of(style.id)
                && cut_links(&mut sample, &dead)
                && let Some(value) = style.value.kind().value(&sample)
            {
                style.value = value;
            }
        }
        ops.push(Op::SetStyles(styles.clone()));
        for page in self.document.pages() {
            let mut set = |prop| {
                ops.push(Op::SetPage {
                    page: page.id,
                    prop,
                })
            };
            if is_dead(page.background, &dead) {
                set(PageProp::Background(page.background.plain()));
            }
            for collection in dead_modes(&page.modes, deletion) {
                set(PageProp::Mode(collection, None));
            }
        }
        // First what others are compared with: components, then instances, and then
        // instances inside of instances.
        let mut nodes: Vec<_> = self.document.nodes().collect();
        nodes.sort_by_key(|(id, _)| {
            let origin = self.document.origin(*id);
            origin.map_or(0, |origin| origin.path.len() + 1)
        });
        for (node, old) in nodes {
            let props = changes(old, deletion, &dead, &styles);
            ops.extend(props.into_iter().map(|prop| Op::Set { node, prop }));
        }
        ops
    }

    fn dead_variables(&self, deletion: Deletion) -> BTreeSet<VariableId> {
        match deletion {
            Deletion::Variable(id) => [id].into(),
            Deletion::Collection(id) => {
                let mut all = self.document.collections().iter();
                let variables = all.find(|all| all.id == id).map(|all| &all.variables);
                let variables = variables.into_iter().flatten();
                variables.map(|variable| variable.id).collect()
            }
            Deletion::Mode(..) | Deletion::Style(_) => BTreeSet::new(),
        }
    }

    fn collections_without(
        &self,
        deletion: Deletion,
        dead: &BTreeSet<VariableId>,
    ) -> Vec<Collection> {
        let mut collections = self.document.collections().to_vec();
        collections.retain(|all| deletion != Deletion::Collection(all.id));
        for collection in &mut collections {
            collection.variables.retain(|all| !dead.contains(&all.id));
            for variable in &mut collection.variables {
                for (mode, value) in &mut variable.values {
                    let modes = Modes::from([(collection.id, *mode)]);
                    if matches!(value, VariableValue::Alias(target) if dead.contains(target))
                        && let Some(new) = self.document.variable_value(variable.id, &modes)
                    {
                        *value = new.clone();
                    }
                }
            }
            if let Deletion::Mode(id, dead) = deletion
                && id == collection.id
                && collection.modes.len() > 1
            {
                collection.modes.retain(|mode| mode.id != dead);
                for variable in &mut collection.variables {
                    variable.values.remove(&dead);
                }
            }
        }
        collections
    }
}

fn is_dead(color: Color, dead: &BTreeSet<VariableId>) -> bool {
    color.variable.is_some_and(|id| dead.contains(&id))
}

/// The choices of a mode that are gone, given by their collections.
fn dead_modes(modes: &Modes, deletion: Deletion) -> Vec<CollectionId> {
    let is_dead = |(id, mode): &(&CollectionId, &ModeId)| {
        deletion == Deletion::Mode(**id, **mode) || deletion == Deletion::Collection(**id)
    };
    let dead = modes.iter().filter(is_dead);
    dead.map(|(id, _)| *id).collect()
}

fn refers(node: &Node, deletion: Deletion, dead: &BTreeSet<VariableId>) -> bool {
    match deletion {
        Deletion::Style(id) => node.styles.values().any(|style| *style == id),
        Deletion::Mode(..) => !dead_modes(&node.modes, deletion).is_empty(),
        Deletion::Variable(_) | Deletion::Collection(_) => {
            node.bindings.values().any(|id| dead.contains(id)) || cut_links(&mut node.clone(), dead)
        }
    }
}

/// The colors stay. Returns whether there was a link.
fn cut_links(node: &mut Node, dead: &BTreeSet<VariableId>) -> bool {
    let mut found = false;
    for color in node.colors_mut().filter(|color| is_dead(**color, dead)) {
        *color = color.plain();
        found = true;
    }
    found
}

/// What a layer needs to look like `old` without the deleted things.
///
/// shortcut: a text inside of an instance gets the font size of its component, upgrade
/// when somebody uses font sizes that depend on the mode.
fn changes(
    old: &Node,
    deletion: Deletion,
    dead: &BTreeSet<VariableId>,
    styles: &[Style],
) -> Vec<Prop> {
    let mut props = vec![];
    for (target, _) in old.bindings.iter().filter(|(_, id)| dead.contains(id)) {
        let value = target.value(old);
        props.extend(match value {
            Some(VariableValue::Text(text)) if *target == BindTarget::Content => {
                Some(Prop::Text(text))
            }
            value => value.and_then(|value| target.prop(old, &value)),
        });
        props.push(Prop::Binding(*target, None));
    }
    let modes = dead_modes(&old.modes, deletion).into_iter();
    props.extend(modes.map(|id| Prop::Mode(id, None)));
    let mut new = old.clone();
    let has_links = cut_links(&mut new, dead);
    if new.strokes != old.strokes {
        props.push(Prop::Strokes(new.strokes.clone()));
    }
    for kind in StyleKind::ALL {
        let used = old.styles.get(&kind);
        let is_changed = kind.value(&new) != kind.value(old);
        let is_needed = match used {
            Some(id) if deletion == Deletion::Style(*id) => true,
            // In another mode, the style now has another value than this layer.
            Some(id) if has_links && is_changed => {
                let style = styles.iter().find(|style| style.id == *id);
                let styled = style.and_then(|style| style.value.prop(&new));
                styled.is_none_or(|prop| {
                    let mut styled = new.with(prop);
                    let mut own = new.clone();
                    hide_linked_colors(&mut styled);
                    hide_linked_colors(&mut own);
                    kind.value(&styled) != kind.value(&own)
                })
            }
            Some(_) => false,
            None => is_changed,
        };
        if is_needed {
            props.extend(kind.value(&new).and_then(|value| value.prop(&new)));
            props.extend(used.map(|_| Prop::Style(kind, None)));
        }
    }
    props
}

/// For comparing layers: the stored color next to a link is only a rest from before.
pub(crate) fn hide_linked_colors(node: &mut Node) {
    for color in node.colors_mut().filter(|color| color.variable.is_some()) {
        *color = Color {
            variable: color.variable,
            ..Color::hex(0)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::Rect;
    use draftnook_doc::{Document, Fill, NodeKind, Parent, TextContent, VariableKind};

    const WHITE: Color = Color::hex(0xFFFFFF);
    const BLACK: Color = Color::hex(0);

    /// `base` is white and black, and `card` points to it. Both have two modes.
    struct Example {
        editor: Editor,
        base: VariableId,
        card: VariableId,
        colors: CollectionId,
        dark: ModeId,
        page: PageId,
    }

    fn example() -> Example {
        let mut editor = Editor::new(Document::new());
        let page = editor.page;
        let colors = editor.add_collection();
        editor.add_mode(colors);
        for _ in 0..2 {
            editor.add_variable(colors, VariableKind::Color);
        }
        let all = editor.document.collections()[0].clone();
        let [base, card] = [0, 1].map(|index| all.variables[index].id);
        let [light, dark] = [0, 1].map(|index| all.modes[index].id);
        for (id, mode, value) in [
            (base, light, VariableValue::Color(WHITE)),
            (base, dark, VariableValue::Color(BLACK)),
            (card, light, VariableValue::Alias(base)),
            (card, dark, VariableValue::Alias(base)),
        ] {
            editor.commit(editor.set_value(id, mode, value));
        }
        Example {
            editor,
            base,
            card,
            colors,
            dark,
            page,
        }
    }

    impl Example {
        fn frame(&mut self, parent: Parent, variable: VariableId) -> NodeId {
            let mut node = Node::frame(parent, "Frame", Rect::new(0.0, 0.0, 50.0, 50.0));
            let color = self.editor.variable_color(variable).unwrap();
            node.fills = vec![Fill::solid(color)];
            let id = self.editor.source.add_node(node).unwrap();
            self.editor.refresh();
            id
        }

        fn set(&mut self, node: NodeId, prop: Prop) {
            self.editor.commit(vec![Op::Set { node, prop }]);
        }

        fn color(&self, id: NodeId) -> Color {
            let node = self.editor.document.node(id).unwrap();
            node.fills[0].color().unwrap()
        }
    }

    #[test]
    fn an_alias_receives_the_value_of_each_mode() {
        let mut all = example();
        assert_eq!(
            all.editor.uses(Deletion::Variable(all.base)).others.len(),
            1
        );
        let before = all.editor.source.clone();
        all.editor.delete_all(&[Deletion::Variable(all.base)]);
        let rest = &all.editor.document.collections()[0].variables;
        let values: Vec<_> = rest[0].values.values().cloned().collect();
        assert_eq!(rest.len(), 1);
        assert_eq!(values, [WHITE, BLACK].map(VariableValue::Color));
        all.editor.run(Command::Undo);
        assert_eq!(all.editor.source.collections(), before.collections());
    }

    #[test]
    fn layers_and_instances_keep_the_colors_of_their_mode() {
        let mut all = example();
        let page = Parent::Page(all.page);
        let component = all.frame(page, all.card);
        let part = all.frame(Parent::Node(component), all.card);
        all.editor.select(component);
        all.editor.run(Command::CreateComponent);
        all.editor.run(Command::Duplicate);
        let light = all.editor.selection[0];
        all.editor.run(Command::Duplicate);
        let dark = all.editor.selection[0];
        all.set(dark, Prop::Mode(all.colors, Some(all.dark)));
        let inside = |all: &Example, id| all.editor.document.id_inside(id, &[part]);
        let [light_part, dark_part] = [light, dark].map(|id| inside(&all, id));
        let ids = [component, part, light, light_part, dark, dark_part];
        let before = ids.map(|id| all.color(id).plain());
        assert_eq!(before, [WHITE, WHITE, WHITE, WHITE, BLACK, BLACK]);

        // Only the component decides, the instances follow.
        let uses = all.editor.uses(Deletion::Variable(all.card));
        let layers: Vec<_> = uses.layers.iter().map(|(_, id)| *id).collect();
        assert_eq!(layers, [component, part]);
        let steps = all.editor.position();
        all.editor.delete_all(&[Deletion::Collection(all.colors)]);
        assert_eq!(ids.map(|id| all.color(id)), before);
        assert!(all.editor.document.node(dark).unwrap().modes.is_empty());
        // The light instance still follows its component completely.
        assert!(all.editor.changes(light).is_empty());
        assert_ne!(all.editor.position(), steps);
        all.editor.run(Command::Undo);
        assert!(all.color(part).variable.is_some());
    }

    #[test]
    fn a_style_keeps_its_layers_where_the_look_is_the_same() {
        let mut all = example();
        let page = Parent::Page(all.page);
        let ids = [(); 2].map(|()| all.frame(page, all.card));
        all.set(ids[1], Prop::Mode(all.colors, Some(all.dark)));
        all.editor.selection = vec![ids[0]];
        all.editor.create_style(StyleKind::Fills, "Card");
        let style = all.editor.document.styles()[0].id;
        all.editor.selection = vec![ids[1]];
        let ops = all.editor.use_style(StyleKind::Fills, Some(style));
        all.editor.commit(ops);
        assert_eq!(all.color(ids[1]).plain(), BLACK);
        all.editor.delete_all(&[Deletion::Variable(all.card)]);
        assert_eq!(ids.map(|id| all.color(id)), [WHITE, BLACK]);
        let styles = ids.map(|id| all.editor.document.node(id).unwrap().styles.len());
        assert_eq!(styles, [1, 0]);

        assert!(all.editor.unused_styles().is_empty());
        all.editor.delete_all(&[Deletion::Style(style)]);
        assert!(all.editor.document.styles().is_empty());
        assert_eq!(ids.map(|id| all.color(id)), [WHITE, BLACK]);
    }

    #[test]
    fn numbers_and_texts_stay_and_modes_fall_back() {
        let mut all = example();
        all.editor.add_variable(all.colors, VariableKind::Text);
        let words = all.editor.document.collections()[0].variables[2].id;
        let text = VariableValue::Text("Dunkel".to_owned());
        let ops = all.editor.set_value(words, all.dark, text);
        all.editor.commit(ops);
        let page = Parent::Page(all.page);
        let frame = all.frame(page, all.card);
        all.set(frame, Prop::Mode(all.colors, Some(all.dark)));
        let kind = NodeKind::Text(TextContent::new("Text"));
        let node = Node::new(Parent::Node(frame), "Text", Rect::ZERO, kind);
        let label = all.editor.source.add_node(node).unwrap();
        all.set(label, Prop::Binding(BindTarget::Content, Some(words)));
        assert_eq!(all.editor.text(label).unwrap().text, "Dunkel");
        all.editor.delete_all(&[Deletion::Variable(words)]);
        assert_eq!(all.editor.text(label).unwrap().text, "Dunkel");
        assert!(all.editor.document.node(label).unwrap().bindings.is_empty());

        let mode = Deletion::Mode(all.colors, all.dark);
        assert_eq!(all.editor.uses(mode).layers.len(), 1);
        all.editor.delete_all(&[mode]);
        assert_eq!(all.color(frame).plain(), WHITE);
        // The last one stays.
        let last = all.editor.document.collections()[0].modes[0].id;
        all.editor.delete_all(&[Deletion::Mode(all.colors, last)]);
        assert_eq!(all.editor.document.collections()[0].modes.len(), 1);
    }
}
