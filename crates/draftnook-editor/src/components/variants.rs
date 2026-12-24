//! Sets of components, and choosing between their variants.

use draftnook_doc::kurbo::{Size, Vec2};
use draftnook_doc::{
    Color, Component, NodeId, NodeKind, Op, Parent, Prop, Stroke, Variant, combined_names,
    variant_name,
};

use crate::Editor;
use crate::components::instances::show;
use crate::components::properties::set_default;
use crate::editor::{common, free_name};

/// The free space around the variants of a set.
const MARGIN: f64 = 20.0;

/// A property of the set that the selected instances belong to.
#[derive(Debug, PartialEq)]
pub struct VariantChoice {
    pub name: String,
    pub values: Vec<String>,
    /// `None` if the instances have different ones.
    pub current: Option<String>,
}

pub enum VariantEdit {
    /// The selected instances show the variant with this value.
    Choose(String, String),
    /// Gives a variant another value.
    SetValue(NodeId, String, String),
    AddProperty,
    RenameProperty(String, String),
    RemoveProperty(String),
    AddVariant,
}

impl Editor {
    pub(crate) fn can_combine_variants(&self) -> bool {
        let is_single = |id: &NodeId| {
            let is_component = self
                .document
                .node(*id)
                .is_some_and(|node| node.component.is_some());
            is_component && self.document.set_of(*id).is_none()
        };
        self.selection.len() > 1 && self.selection.iter().all(is_single)
    }

    /// The selected components become variants of one set.
    pub(crate) fn combine_variants(&mut self) {
        let nodes = self.ordered_selection();
        let nodes: Vec<_> = nodes
            .into_iter()
            .filter_map(|id| Some((id, self.document.node(id)?.name.clone())))
            .collect();
        if nodes.is_empty() {
            return;
        }
        let names: Vec<_> = nodes.iter().map(|(_, name)| name.as_str()).collect();
        let (name, names) = combined_names(&names);
        let ids = nodes.iter().map(|(id, _)| *id);
        if let Some(set) = self.combine_as(name, ids.zip(names).collect()) {
            self.select_new(vec![set]);
        }
    }

    /// The same for an agent, which names the set and the values. The selection stays.
    /// `None` if it was not possible. Then nothing has changed.
    pub fn combine_for_agent(
        &mut self,
        name: &str,
        variants: &[(NodeId, Variant)],
    ) -> Option<NodeId> {
        self.finish_typing();
        let variants = variants
            .iter()
            .map(|(id, values)| (*id, variant_name(values)));
        // The dev mode only stops the user.
        let dev_mode = std::mem::take(&mut self.dev_mode);
        let set = self.combine_as(name.to_owned(), variants.collect());
        self.dev_mode = dev_mode;
        if set.is_some() {
            self.agent_steps.insert(self.position());
        }
        set
    }

    /// Puts components with their new names into a new set.
    fn combine_as(&mut self, name: String, nodes: Vec<(NodeId, String)>) -> Option<NodeId> {
        let ids: Vec<_> = nodes.iter().map(|(id, _)| *id).collect();
        let (properties, merging) = self.merged_properties(&ids);
        let all = ids
            .iter()
            .filter_map(|id| self.source.node(*id)?.component.as_ref());
        let described = all
            .into_iter()
            .find(|component| !component.description.is_empty());
        let component = Component {
            properties,
            ..described.cloned().unwrap_or_default()
        };
        let first = *ids.first()?;
        let set = self.wrap_layers(ids, NodeKind::Frame { clip: false }, None)?;
        let frame = self.source.node(set).cloned()?;
        let mut transform = frame.transform;
        transform.position -= Vec2::new(MARGIN, MARGIN);
        let props = [
            Prop::Name(name),
            Prop::ComponentSet(Some(component)),
            Prop::Transform(transform),
            Prop::Size(frame.size + Size::new(2.0 * MARGIN, 2.0 * MARGIN)),
            Prop::Fills(vec![]),
            Prop::Strokes(vec![Stroke::solid(Color::hex(0x6D28D9), 1.0)]),
        ];
        let mut ops: Vec<_> = props
            .into_iter()
            .map(|prop| Op::Set { node: set, prop })
            .collect();
        for (node, name) in nodes {
            let Some(mut transform) = self.source.node(node).map(|node| node.transform) else {
                continue;
            };
            transform.position += Vec2::new(MARGIN, MARGIN);
            ops.extend(
                [Prop::Name(name), Prop::Transform(transform)].map(|prop| Op::Set { node, prop }),
            );
        }
        // The layers find their properties in the set, so it needs them first.
        ops.extend(merging);
        self.change(ops, true);
        // With its margin, the set can be too large. The frame alone is no use.
        if self.source.set_of(first).is_none() {
            self.history.revert(&mut self.source);
            self.refresh();
            return None;
        }
        // Merged properties can have had another default.
        let properties = self.source.properties(set).iter();
        let ops = properties
            .flat_map(|merged| set_default(&self.source, set, merged.id, &merged.default));
        self.change(ops.collect(), true);
        Some(set)
    }

    /// The set that is selected itself, or through its variants.
    pub fn selected_set(&self) -> Option<NodeId> {
        common(self.selection.iter().map(|id| {
            let is_set = self.document.node(*id)?.component_set.is_some();
            is_set.then_some(*id).or_else(|| self.document.set_of(*id))
        }))
    }

    /// Empty if the instances show different sets, or none.
    pub fn variant_choices(&self) -> Vec<VariantChoice> {
        let shown = self.selection.iter().map(|id| {
            let component = self.document.instance(*id)?.component;
            Some((self.source.set_of(component)?, component))
        });
        let Some(shown) = shown.collect::<Option<Vec<_>>>() else {
            return vec![];
        };
        let Some(&(set, _)) = shown.first() else {
            return vec![];
        };
        if shown.iter().any(|(other, _)| *other != set) {
            return vec![];
        }
        let variants = self.source.variants(set);
        let value = |component: NodeId, name: &str| {
            let (_, pairs) = variants.iter().find(|(id, _)| *id == component)?;
            let pair = pairs.iter().find(|(other, _)| other == name);
            pair.map(|(_, value)| value.clone())
        };
        let options = self.source.variant_options(set).into_iter();
        let choices = options.map(|(name, values)| {
            let mut all = shown.iter().map(|(_, component)| value(*component, &name));
            let first = all.next().flatten();
            let current = first.filter(|first| all.all(|other| other.as_ref() == Some(first)));
            VariantChoice {
                name,
                values,
                current,
            }
        });
        choices.collect()
    }

    pub fn edit_variants(&mut self, edit: VariantEdit) {
        match edit {
            VariantEdit::Choose(name, value) => self.choose_variant(&name, &value),
            VariantEdit::SetValue(id, name, value) => self.rename_variants(|other, pairs| {
                let value = clean(&value);
                match pairs.iter_mut().find(|(other, _)| *other == name) {
                    _ if other != id || value.is_empty() => {}
                    Some((_, old)) => *old = value,
                    None => pairs.push((name.clone(), value)),
                }
            }),
            VariantEdit::AddProperty => {
                let names = self
                    .selected_set()
                    .map(|set| self.source.variant_options(set));
                let names = names.unwrap_or_default();
                let is_free = |name: &String| names.iter().all(|(other, _)| other != name);
                let name = (names.len() + 1..).map(|number| format!("Property {number}"));
                let name = name.into_iter().find(is_free).unwrap_or_default();
                self.rename_variants(|_, pairs| pairs.push((name.clone(), "Default".to_owned())));
            }
            VariantEdit::RenameProperty(old, new) => {
                let new = clean(&new);
                self.rename_variants(|_, pairs| {
                    let is_taken = new.is_empty() || pairs.iter().any(|(name, _)| *name == new);
                    if let Some((name, _)) = pairs.iter_mut().find(|(name, _)| *name == old)
                        && !is_taken
                    {
                        name.clone_from(&new);
                    }
                });
            }
            VariantEdit::RemoveProperty(name) => {
                self.rename_variants(|_, pairs| pairs.retain(|(other, _)| *other != name));
            }
            VariantEdit::AddVariant => self.add_variant(),
        }
    }

    fn choose_variant(&mut self, name: &str, value: &str) {
        self.change_instances(|document, node, origin| {
            let shown = origin.shows.as_ref();
            let new = shown.and_then(|shown| document.variant_with(shown.component, name, value));
            if let Some(new) = new {
                show(document, node, origin, new);
            }
        });
    }

    /// Changes the values of all variants in the selected set. They are in the names.
    fn rename_variants(&mut self, change: impl Fn(NodeId, &mut Variant)) {
        let Some(set) = self.selected_set() else {
            return;
        };
        let ops = self
            .source
            .variants(set)
            .into_iter()
            .filter_map(|(id, old)| {
                let mut new = old.clone();
                change(id, &mut new);
                // Without any value, it still needs a name.
                let name = match new.is_empty() {
                    true => "Variant".to_owned(),
                    false => variant_name(&new),
                };
                let prop = Prop::Name(name);
                (new != old).then_some(Op::Set { node: id, prop })
            });
        self.commit(ops.collect());
    }

    /// A copy of the selected or the last variant, below all others.
    fn add_variant(&mut self) {
        let Some(set) = self.selected_set() else {
            return;
        };
        let variants = self.source.variants(set);
        let selected = variants.iter().find(|(id, _)| self.selection.contains(id));
        let Some((model, pairs)) = selected.or(variants.last()) else {
            return;
        };
        let Some(copy) = self.source.collapsed(*model) else {
            return;
        };
        let (Ok(mut copy), Some(frame)) = (self.source.renumber(&copy), self.document.node(set))
        else {
            return;
        };
        let bottom = frame.children.iter().filter_map(|id| {
            let node = self.document.measured(*id)?;
            Some(node.transform.position.y + node.size.height)
        });
        let bottom = bottom.fold(0.0, f64::max);
        let id = copy.root;
        let Some(root) = copy.nodes.get_mut(&id) else {
            return;
        };
        root.transform.position.y = bottom + MARGIN;
        let mut pairs = pairs.clone();
        if let Some((name, value)) = pairs.first_mut() {
            *value = free_name(value, |new| {
                let mut all = variants.iter().flat_map(|(_, pairs)| pairs);
                !all.any(|(other, value)| other == name && value == new)
            });
        }
        root.name = variant_name(&pairs);
        let height = bottom
            + 2.0 * MARGIN
            + self
                .document
                .measured(*model)
                .map_or(0.0, |node| node.size.height);
        let size = Size::new(frame.size.width, frame.size.height.max(height));
        let index = frame.children.len();
        self.commit(vec![
            Op::Insert {
                subtree: copy,
                parent: Parent::Node(set),
                index,
            },
            Op::Set {
                node: set,
                prop: Prop::Size(size),
            },
        ]);
        self.select_new(vec![id]);
    }
}

/// These characters separate the parts of a name.
fn clean(text: &str) -> String {
    text.replace([',', '='], " ").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use draftnook_doc::kurbo::{Point, Rect};
    use draftnook_doc::{Document, Fill, Node};

    /// Two buttons that became a set.
    fn example() -> (Editor, NodeId, [NodeId; 2]) {
        let mut document = Document::new();
        let page = Parent::Page(document.add_page("Page 1"));
        let ids = [("Button/Small", 0.0), ("Button/Large", 100.0)].map(|(name, x)| {
            let mut node = Node::frame(page, name, Rect::new(x, 0.0, x + 80.0, 30.0));
            node.component = Some(Component::default());
            document.add_node(node).unwrap()
        });
        let mut editor = Editor::new(document);
        editor.select(ids[0]);
        editor.toggle(ids[1]);
        editor.run(Command::CombineVariants);
        let set = editor.selection[0];
        (editor, set, ids)
    }

    fn label(document: &mut Document, parent: NodeId, x: f64) -> NodeId {
        let kind = NodeKind::Text(draftnook_doc::TextContent::new("Button"));
        let rect = Rect::new(x, 0.0, x + 40.0, 20.0);
        let node = Node::new(Parent::Node(parent), "Label", rect, kind);
        document.add_node(node).unwrap()
    }

    #[test]
    fn switching_keeps_the_changes_of_an_instance() {
        let (mut editor, set, ids) = example();
        // The labels are at different places in the two buttons.
        let labels = [5.0, 9.0].map(|x| x).into_iter().zip(ids);
        for (x, id) in labels {
            label(&mut editor.source, id, x);
        }
        editor.refresh();
        editor.select(set);
        editor.edit_variants(VariantEdit::RenameProperty(
            "Property 1".into(),
            "Size".into(),
        ));
        editor.select(ids[0]);
        editor.run(Command::Duplicate);
        let copy = editor.selection[0];
        let text = editor.document.node(copy).unwrap().children[0];
        let blue = Prop::Fills(vec![Fill::solid(Color::hex(0xFF))]);
        for prop in [Prop::Text("Send".to_owned()), blue] {
            editor.commit(vec![Op::Set { node: text, prop }]);
        }
        editor.select(copy);
        let choice = |current: &str| VariantChoice {
            name: "Size".to_owned(),
            values: vec!["Small".to_owned(), "Large".to_owned()],
            current: Some(current.to_owned()),
        };
        assert_eq!(editor.variant_choices(), [choice("Small")]);
        editor.edit_variants(VariantEdit::Choose("Size".into(), "Large".into()));
        assert_eq!(editor.variant_choices(), [choice("Large")]);
        let shown = editor.document.node(copy).unwrap();
        let text = editor.document.node(shown.children[0]).unwrap();
        assert_eq!(text.transform.position.x, 9.0);
        assert_eq!(text.fills, [Fill::solid(Color::hex(0xFF))]);
        assert!(matches!(&text.kind, NodeKind::Text(content) if content.text == "Send"));
        // The set is offered once, and is the one that is shown.
        assert_eq!(editor.swap_options(), [ids[1]]);
    }

    #[test]
    fn variants_are_edited_through_their_set() {
        let (mut editor, set, ids) = example();
        editor.select(set);
        editor.edit_variants(VariantEdit::AddProperty);
        let name = |editor: &Editor, id| editor.document.node(id).unwrap().name.clone();
        assert_eq!(
            name(&editor, ids[0]),
            "Property 1=Small, Property 2=Default"
        );
        let value = VariantEdit::SetValue(ids[0], "Property 2".into(), " a=b, ".into());
        editor.edit_variants(value);
        assert_eq!(name(&editor, ids[0]), "Property 1=Small, Property 2=a b");
        editor.edit_variants(VariantEdit::RemoveProperty("Property 2".into()));
        // The name is taken, so nothing happens.
        editor.edit_variants(VariantEdit::AddVariant);
        let new = editor.selection[0];
        assert_eq!(name(&editor, new), "Property 1=Large 2");
        assert_eq!(editor.document.set_of(new), Some(set));
        assert!(editor.document.variant_conflicts(set).is_empty());
        editor.run(Command::Undo);
        assert_eq!(editor.document.variants(set).len(), 2);
    }

    #[test]
    fn components_become_a_set_in_one_step() {
        let (mut editor, set, ids) = example();
        let node = editor.document.node(set).unwrap();
        assert_eq!(
            (node.name.as_str(), &node.children[..]),
            ("Button", &ids[..])
        );
        assert_eq!(node.size, Size::new(220.0, 70.0));
        assert_eq!(editor.document.set_of(ids[1]), Some(set));
        // On the page, nothing has moved.
        let place = editor.document.to_page(Parent::Node(ids[1]));
        assert_eq!(place * Point::ZERO, Point::new(100.0, 0.0));
        for command in [Command::CombineVariants, Command::CreateComponent] {
            assert!(!editor.is_enabled(command));
        }
        // A copy of a variant is an instance with the name of the set.
        editor.select(ids[1]);
        editor.run(Command::Duplicate);
        assert_eq!(
            editor.document.node(editor.selection[0]).unwrap().name,
            "Button"
        );
        editor.run(Command::Undo);
        editor.run(Command::Undo);
        assert!(editor.document.node(set).is_none());
        assert_eq!(editor.document.node(ids[0]).unwrap().name, "Button/Small");
    }
}
