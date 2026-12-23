//! What somebody changed while playing. It lies beside the document, so the design stays as
//! it is, and starting again only means to forget this.

use std::collections::BTreeMap;

use draftnook_doc::{Document, NodeId, NodeKind, Op, Prop};

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Changes {
    /// Which component an instance shows. The key is the instance in the document, and then
    /// the way to the one inside of it, like in `Override::path`. An outer instance comes
    /// before those inside of it, because the way starts in its new component.
    variants: BTreeMap<Vec<NodeId>, NodeId>,
}

impl Changes {
    /// Shows this variant in the innermost instance around the layer that can show it.
    /// `document` is the one that is played. Returns the instance if there is one.
    pub(super) fn change_to(
        &mut self,
        document: &Document,
        layer: NodeId,
        variant: NodeId,
    ) -> Option<NodeId> {
        let wanted = document.set_of(variant)?;
        let mut around = document.sets_around(layer).into_iter();
        let (instance, _) =
            around.find(|(id, set)| *set == wanted && document.instance(*id).is_some())?;
        if document.instance(instance)?.component == variant {
            return None;
        }
        let origin = document.origin(instance)?;
        let mut key = vec![origin.instance];
        key.extend(&origin.path);
        self.variants.insert(key, variant);
        Some(instance)
    }

    /// Forgets what was changed between these two moments. What somebody changed again
    /// afterwards stays.
    pub(super) fn take_back(&mut self, [before, after]: &[Self; 2]) {
        take_back(&mut self.variants, &before.variants, &after.variants);
    }

    /// The design with all changes.
    pub(super) fn apply(&self, design: &Document) -> Document {
        let mut document = design.clone();
        for (key, variant) in &self.variants {
            let Some(op) = show(&document, key, *variant) else {
                // The instance belongs to a variant that is not shown at the moment.
                continue;
            };
            // It was possible in the design, so an error would only be an old picture.
            let _ = document.apply(op);
        }
        document
    }
}

fn take_back<K: Ord + Clone, V: PartialEq + Clone>(
    now: &mut BTreeMap<K, V>,
    before: &BTreeMap<K, V>,
    after: &BTreeMap<K, V>,
) {
    for (key, value) in after {
        let old = before.get(key);
        if old == Some(value) || now.get(key) != Some(value) {
            continue;
        }
        match old {
            Some(old) => now.insert(key.clone(), old.clone()),
            None => now.remove(key),
        };
    }
}

fn show(document: &Document, key: &[NodeId], variant: NodeId) -> Option<Op> {
    let (instance, path) = key.split_first()?;
    let mut node = document.node(*instance)?.clone();
    let old = document.component_in(&node, path)?;
    document.swap_component(&mut node, path, old, variant);
    let prop = Prop::Kind(node.kind);
    let is_instance = matches!(prop, Prop::Kind(NodeKind::Instance(_)));
    is_instance.then_some(Op::Set {
        node: *instance,
        prop,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{Player, PlayerEvent};
    use super::*;
    use draftnook_doc::kurbo::{Point, Rect, Vec2};
    use draftnook_doc::{
        Action, Component, Instance, Interaction, Node, PageId, Parent, Transition, Trigger,
    };
    use std::sync::Arc;

    /// A screen with two switches, each 40 wide, beside each other. The switch is a set with
    /// the variants "State=Off" and "State=On", each 20 high and in another place.
    pub(in super::super) struct Example {
        pub document: Document,
        pub page: PageId,
        pub screen: NodeId,
        pub off: NodeId,
        pub on: NodeId,
        pub switches: [NodeId; 2],
    }

    pub(in super::super) fn example() -> Example {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut add = |node: Node| document.add_node(node).unwrap();
        let rect = Rect::new(0.0, 0.0, 40.0, 20.0);
        let away = rect + Vec2::new(500.0, 0.0);
        let mut set = Node::frame(Parent::Page(page), "Switch", away);
        set.component_set = Some(Component::default());
        let set = add(set);
        let [off, on] = ["State=Off", "State=On"].map(|name| {
            let mut variant = Node::frame(Parent::Node(set), name, rect);
            variant.component = Some(Component::default());
            add(variant)
        });
        let screen = Rect::new(0.0, 0.0, 100.0, 100.0);
        let screen = add(Node::frame(Parent::Page(page), "Screen", screen));
        let switches = [0.0, 50.0].map(|x| {
            let kind = NodeKind::Instance(Instance::new(off));
            let place = rect + Vec2::new(x, 0.0);
            add(Node::new(Parent::Node(screen), "Switch", place, kind))
        });
        Example {
            document,
            page,
            screen,
            off,
            on,
            switches,
        }
    }

    impl Example {
        pub fn react(&mut self, node: NodeId, interactions: &[(Trigger, Action)]) {
            let interactions = interactions.iter().cloned();
            let interactions = interactions.map(|(trigger, action)| Interaction {
                trigger,
                actions: vec![action],
            });
            let prop = Prop::Interactions(interactions.collect());
            self.document.apply(Op::Set { node, prop }).unwrap();
        }

        pub fn play(&self) -> Player {
            let document = self.document.clone();
            Player::new(document, self.page, self.screen, Arc::default()).unwrap()
        }

        /// What the two switches show.
        pub fn shown(&self, player: &Player) -> [NodeId; 2] {
            self.switches
                .map(|id| player.document.instance(id).unwrap().component)
        }
    }

    pub(in super::super) fn change_to(variant: NodeId) -> Action {
        Action::ChangeTo {
            target: Some(variant),
            transition: Transition::default(),
        }
    }

    pub(in super::super) fn click(player: &mut Player, x: f64) {
        let at = Point::new(x, 10.0);
        player.handle(PlayerEvent::Press(at));
        player.handle(PlayerEvent::Release(at));
    }

    #[test]
    fn two_switches_change_independently() {
        let mut example = example();
        let (off, on) = (example.off, example.on);
        example.react(off, &[(Trigger::Click, change_to(on))]);
        example.react(on, &[(Trigger::Click, change_to(off))]);
        let mut player = example.play();
        click(&mut player, 60.0);
        assert_eq!(example.shown(&player), [off, on]);
        click(&mut player, 10.0);
        assert_eq!(example.shown(&player), [on, on]);
        click(&mut player, 60.0);
        assert_eq!(example.shown(&player), [on, off]);
    }

    #[test]
    fn a_switch_inside_of_an_instance_changes_only_there() {
        let mut example = example();
        let (off, on) = (example.off, example.on);
        example.react(off, &[(Trigger::Click, change_to(on))]);
        // The first switch becomes part of a component, and the second one its instance.
        let row = Node::frame(
            Parent::Page(example.page),
            "Row",
            Rect::new(0.0, 0.0, 40.0, 20.0),
        );
        let row = example.document.add_node(row).unwrap();
        let [inner, outer] = example.switches;
        for op in [
            Op::Move {
                node: inner,
                parent: Parent::Node(row),
                index: 0,
            },
            Op::Set {
                node: row,
                prop: Prop::Component(Some(Component::default())),
            },
            Op::Set {
                node: outer,
                prop: Prop::Kind(NodeKind::Instance(Instance::new(row))),
            },
        ] {
            example.document.apply(op).unwrap();
        }
        let mut player = example.play();
        click(&mut player, 60.0);
        let shown = player.document.id_inside(outer, &[inner]);
        assert_eq!(player.document.instance(shown).unwrap().component, on);
        assert_eq!(player.document.instance(inner).unwrap().component, off);
    }

    #[test]
    fn a_delay_starts_when_its_variant_appears() {
        let mut example = example();
        let (off, on) = (example.off, example.on);
        example.react(off, &[(Trigger::Click, change_to(on))]);
        example.react(on, &[(Trigger::Delay(100.0), change_to(off))]);
        let mut player = example.play();
        player.tick(500.0);
        click(&mut player, 10.0);
        assert_eq!(player.next_change(), Some(100.0));
        player.tick(60.0);
        assert_eq!(example.shown(&player), [on, off]);
        player.tick(60.0);
        assert_eq!(example.shown(&player), [off, off]);
        assert_eq!(player.next_change(), None);
    }

    #[test]
    fn a_button_reacts_to_the_pointer_and_does_its_own_things() {
        let mut example = example();
        let (off, on) = (example.off, example.on);
        let document = &mut example.document;
        let mut pressed = document.node(on).unwrap().clone();
        pressed.name = "State=Pressed".to_owned();
        let pressed = document.add_node(pressed).unwrap();
        example.react(off, &[(Trigger::Hover, change_to(on))]);
        example.react(on, &[(Trigger::Press, change_to(pressed))]);
        // The second one opens the first one's screen again, which leaves this one as it is.
        let [_, second] = example.switches;
        let away = Rect::new(0.0, 500.0, 100.0, 600.0);
        let away = Node::frame(Parent::Page(example.page), "Away", away);
        let away = example.document.add_node(away).unwrap();
        let go = Action::Navigate {
            target: Some(away),
            transition: Transition::default(),
        };
        example.react(second, &[(Trigger::Click, go)]);
        example.react(away, &[(Trigger::Click, Action::Back)]);

        let mut player = example.play();
        let at = |x: f64| Point::new(x, 10.0);
        player.handle(PlayerEvent::Move(at(10.0)));
        assert_eq!(example.shown(&player), [on, off]);
        player.handle(PlayerEvent::Press(at(10.0)));
        assert_eq!(example.shown(&player), [pressed, off]);
        player.handle(PlayerEvent::Release(at(10.0)));
        assert_eq!(example.shown(&player), [on, off]);

        // Leaving while the button is down ends both, and letting go outside does nothing.
        player.handle(PlayerEvent::Press(at(10.0)));
        player.handle(PlayerEvent::Move(at(45.0)));
        assert_eq!(example.shown(&player), [off, off]);
        player.handle(PlayerEvent::Release(at(45.0)));
        assert_eq!(example.shown(&player), [off, off]);

        // What it does on its own comes on top. On another screen, hovering is over as well.
        player.handle(PlayerEvent::Move(at(60.0)));
        click(&mut player, 60.0);
        assert_eq!(player.screen(), away);
        player.handle(PlayerEvent::Move(at(95.0)));
        assert_eq!(player.screen(), away);
        click(&mut player, 95.0);
        assert_eq!(player.screen(), example.screen);
        assert_eq!(example.shown(&player), [off, off]);
    }

    #[test]
    fn a_click_while_hovering_is_not_taken_back() {
        let mut example = example();
        let (off, on) = (example.off, example.on);
        example.react(off, &[(Trigger::Hover, change_to(on))]);
        let mut hovered = example.document.node(on).unwrap().clone();
        hovered.name = "State=Done".to_owned();
        let done = example.document.add_node(hovered).unwrap();
        example.react(on, &[(Trigger::Click, change_to(done))]);
        let mut player = example.play();
        player.handle(PlayerEvent::Move(Point::new(10.0, 10.0)));
        click(&mut player, 10.0);
        player.handle(PlayerEvent::Move(Point::new(45.0, 10.0)));
        assert_eq!(example.shown(&player), [done, off]);
    }
}
