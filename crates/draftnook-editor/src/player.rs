//! Plays a prototype.
//!
//! The player is a state machine: events and time go in, and a list of layers to draw comes
//! out. It knows nothing about windows, so tests can play a prototype, too. It works on a copy
//! of the document and cannot change the design.

use std::sync::Arc;

use draftnook_doc::kurbo::{Point, Rect, Size};
use draftnook_doc::{Action, Document, Interaction, NodeId, PageId, Trigger};
use draftnook_scene::{Scene, build_layers};
use draftnook_text::Fonts;

pub struct Player {
    document: Document,
    page: PageId,
    fonts: Arc<Fonts>,
    /// `None` makes the stage as large as the screen.
    device: Option<Size>,
    state: State,
    /// The layers under the pointer when the button was pressed, as long as it is down.
    pressed: Option<Vec<NodeId>>,
}

/// Everything that an action changes.
#[derive(Debug, Clone)]
struct State {
    screen: Sheet,
    /// The screens before, the last one at the end.
    history: Vec<Sheet>,
}

/// A screen that is being shown.
#[derive(Debug, Clone)]
struct Sheet {
    node: NodeId,
    scene: Arc<Scene>,
    /// The visible part of the scene.
    area: Rect,
}

/// Something to draw on the stage.
#[derive(Debug, Clone)]
pub struct Shown {
    pub scene: Arc<Scene>,
    /// The part of the scene to draw.
    pub area: Rect,
    /// Where the top left corner of that part is on the stage.
    pub at: Point,
}

/// All points count from the top left corner of the stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerEvent {
    Press(Point),
    Release(Point),
}

/// What the window has to do after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reaction {
    None,
    /// The click was beside everything that can be clicked.
    Missed,
}

impl Player {
    /// `document` has to be laid out. `None` if there is no such screen.
    pub fn new(document: Document, page: PageId, start: NodeId, fonts: Arc<Fonts>) -> Option<Self> {
        if !document.screens(page).contains(&start) {
            return None;
        }
        let device = document.page(page)?.device.size();
        let screen = sheet(&document, start, device, &fonts)?;
        Some(Self {
            document,
            page,
            fonts,
            device,
            state: State {
                screen,
                history: vec![],
            },
            pressed: None,
        })
    }

    pub fn screen(&self) -> NodeId {
        self.state.screen.node
    }

    /// The size of the area that shows the prototype.
    pub fn stage(&self) -> Size {
        self.device.unwrap_or(self.state.screen.area.size())
    }

    /// From back to front.
    pub fn view(&self) -> Vec<Shown> {
        let screen = &self.state.screen;
        vec![Shown {
            scene: Arc::clone(&screen.scene),
            area: screen.area,
            at: self.place(screen),
        }]
    }

    pub fn handle(&mut self, event: PlayerEvent) -> Reaction {
        match event {
            PlayerEvent::Press(at) => {
                self.pressed = Some(self.path(at));
                Reaction::None
            }
            PlayerEvent::Release(at) => {
                let Some(pressed) = self.pressed.take() else {
                    return Reaction::None;
                };
                let mut path = self.path(at);
                // What the pointer left meanwhile was not clicked.
                path.retain(|layer| pressed.contains(layer));
                match self.fire(&path, |trigger| *trigger == Trigger::Click) {
                    true => Reaction::None,
                    false => Reaction::Missed,
                }
            }
        }
    }

    /// The areas that react to the pointer, on the stage.
    pub fn hotspots(&self) -> Vec<Rect> {
        let sheet = &self.state.screen;
        let offset = self.place(sheet) - sheet.area.origin();
        let items = sheet.scene.items.iter();
        let hotspots = items.filter(|item| !self.interactions(item.node).is_empty());
        hotspots
            .map(|item| item.transform.transform_rect_bbox(item.size.to_rect()) + offset)
            .collect()
    }

    /// A screen that is narrower than the device is in the middle of it.
    fn place(&self, sheet: &Sheet) -> Point {
        Point::new((self.stage().width - sheet.area.width()) / 2.0, 0.0)
    }

    /// The layers at this point of the stage, from the outermost to the deepest.
    fn path(&self, at: Point) -> Vec<NodeId> {
        let sheet = &self.state.screen;
        let page = sheet.area.origin() + (at - self.place(sheet));
        sheet.scene.hit_path(page, 0.0, &[])
    }

    fn interactions(&self, layer: NodeId) -> &[Interaction] {
        let node = self.document.node(layer);
        node.map_or(&[], |node| &node.interactions)
    }

    /// Runs what the deepest of these layers does after such a trigger. Returns whether there
    /// was one.
    fn fire(&mut self, path: &[NodeId], is_wanted: impl Fn(&Trigger) -> bool) -> bool {
        let found = path.iter().rev().find_map(|layer| {
            let mut interactions = self.interactions(*layer).iter();
            interactions.find(|interaction| is_wanted(&interaction.trigger))
        });
        let Some(actions) = found.map(|interaction| interaction.actions.clone()) else {
            return false;
        };
        for action in actions {
            self.run(&action);
        }
        true
    }

    fn run(&mut self, action: &Action) {
        if !self.document.is_possible(self.page, action) {
            return;
        }
        match action {
            Action::Navigate {
                target: Some(target),
                ..
            } => {
                let new = sheet(&self.document, *target, self.device, &self.fonts);
                if let Some(new) = new.filter(|new| new.node != self.state.screen.node) {
                    let old = std::mem::replace(&mut self.state.screen, new);
                    self.state.history.push(old);
                }
            }
            Action::Back => {
                if let Some(last) = self.state.history.pop() {
                    self.state.screen = last;
                }
            }
            _ => {}
        }
    }
}

fn sheet(document: &Document, node: NodeId, device: Option<Size>, fonts: &Fonts) -> Option<Sheet> {
    let mut scene = build_layers(document, &[node], fonts);
    // Locked layers cannot be selected, but they can be clicked in an app.
    scene.items.iter_mut().for_each(|item| item.locked = false);
    let item = scene.items.first()?;
    let mut area = item.transform.transform_rect_bbox(item.size.to_rect());
    if let Some(device) = device {
        area.x1 = area.x1.min(area.x0 + device.width);
        area.y1 = area.y1.min(area.y0 + device.height);
    }
    Some(Sheet {
        node,
        scene: Arc::new(scene),
        area,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::Vec2;
    use draftnook_doc::{Node, Op, PageProp, Parent, Prop, Transition};

    fn on(trigger: Trigger, action: Action) -> Interaction {
        Interaction {
            trigger,
            actions: vec![action],
        }
    }

    /// Two screens beside each other. A button in the top left corner of the first one leads
    /// to the second one, and a click anywhere there leads back.
    fn example() -> (Document, PageId, [NodeId; 3]) {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut add =
            |parent, name, rect| document.add_node(Node::frame(parent, name, rect)).unwrap();
        let rect = Rect::new(0.0, 0.0, 100.0, 200.0);
        let first = add(Parent::Page(page), "First", rect);
        let right = rect + Vec2::new(500.0, 50.0);
        let second = add(Parent::Page(page), "Second", right);
        let button = Rect::new(10.0, 10.0, 50.0, 30.0);
        let button = add(Parent::Node(first), "Button", button);
        let go = Action::Navigate {
            target: Some(second),
            transition: Transition::default(),
        };
        for (node, interaction) in [
            (button, on(Trigger::Click, go)),
            (second, on(Trigger::Click, Action::Back)),
        ] {
            let prop = Prop::Interactions(vec![interaction]);
            document.apply(Op::Set { node, prop }).unwrap();
        }
        (document, page, [first, second, button])
    }

    fn play(document: &Document, page: PageId, start: NodeId) -> Player {
        Player::new(document.clone(), page, start, Arc::default()).unwrap()
    }

    fn click(player: &mut Player, at: (f64, f64)) -> Reaction {
        player.handle(PlayerEvent::Press(at.into()));
        player.handle(PlayerEvent::Release(at.into()))
    }

    #[test]
    fn a_click_leads_to_the_next_screen_and_back() {
        let (document, page, [first, second, _]) = example();
        let mut player = play(&document, page, first);
        assert_eq!(player.hotspots(), [Rect::new(10.0, 10.0, 50.0, 30.0)]);
        assert_eq!(click(&mut player, (80.0, 80.0)), Reaction::Missed);
        assert_eq!(player.screen(), first);

        assert_eq!(click(&mut player, (20.0, 20.0)), Reaction::None);
        assert_eq!(player.screen(), second);
        assert_eq!(player.view()[0].area.origin(), Point::new(500.0, 50.0));
        click(&mut player, (20.0, 20.0));
        assert_eq!(player.screen(), first);

        // On the first screen, there is nothing to go back to.
        let mut player = play(&document, page, second);
        click(&mut player, (20.0, 20.0));
        assert_eq!(player.screen(), second);
    }

    #[test]
    fn a_click_that_ends_elsewhere_is_none() {
        let (document, page, [first, ..]) = example();
        let mut player = play(&document, page, first);
        player.handle(PlayerEvent::Press((20.0, 20.0).into()));
        player.handle(PlayerEvent::Release((80.0, 80.0).into()));
        assert_eq!(player.screen(), first);
    }

    #[test]
    fn a_device_cuts_large_screens_and_centers_narrow_ones() {
        let (mut document, page, [first, ..]) = example();
        let prop = PageProp::Device(draftnook_doc::Device::Phone);
        document.apply(Op::SetPage { page, prop }).unwrap();
        let player = play(&document, page, first);
        assert_eq!(player.stage(), Size::new(390.0, 844.0));
        assert_eq!(player.view()[0].at, Point::new(145.0, 0.0));
        assert_eq!(player.hotspots(), [Rect::new(155.0, 10.0, 195.0, 30.0)]);
    }
}
