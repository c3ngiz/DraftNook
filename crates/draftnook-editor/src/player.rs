//! Plays a prototype.
//!
//! The player is a state machine: events and time go in, and a list of layers to draw comes
//! out. It knows nothing about windows, so tests can play a prototype, too. It works on a copy
//! of the document and cannot change the design.

use std::mem;
use std::sync::Arc;

use draftnook_doc::kurbo::{Point, Rect, Size};
use draftnook_doc::{
    Action, Document, Interaction, NodeId, Overlay, OverlayPlace, PageId, Trigger,
};
use draftnook_scene::{Scene, SceneItem, build_layers};
use draftnook_text::Fonts;

pub struct Player {
    document: Document,
    page: PageId,
    fonts: Arc<Fonts>,
    /// `None` makes the stage as large as the screen.
    device: Option<Size>,
    state: State,
    /// The layers under the pointer when the button was pressed, as long as it is down.
    pressed: Option<(Point, Vec<NodeId>)>,
}

/// Everything that an action changes.
#[derive(Debug, Clone)]
struct State {
    screen: Sheet,
    /// From back to front.
    overlays: Vec<Opened>,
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

/// An overlay that is open.
#[derive(Debug, Clone)]
struct Opened {
    sheet: Sheet,
    overlay: Overlay,
    /// Where its top left corner is on the stage.
    at: Point,
}

/// Something to draw on the stage.
#[derive(Debug, Clone)]
pub struct Shown {
    pub scene: Arc<Scene>,
    /// The part of the scene to draw.
    pub area: Rect,
    /// Where the top left corner of that part is on the stage.
    pub at: Point,
    /// Everything behind it is darker.
    pub dims: bool,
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
                overlays: vec![],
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
        let shown = |(sheet, at, dims): (&Sheet, Point, bool)| Shown {
            scene: Arc::clone(&sheet.scene),
            area: sheet.area,
            at,
            dims,
        };
        self.sheets().into_iter().map(shown).collect()
    }

    /// The screen and the overlays from back to front, with their places on the stage and
    /// whether they make everything behind them darker.
    fn sheets(&self) -> Vec<(&Sheet, Point, bool)> {
        let screen = &self.state.screen;
        // A screen that is narrower than the device is in the middle of it.
        let left = (self.stage().width - screen.area.width()) / 2.0;
        let mut sheets = vec![(screen, Point::new(left, 0.0), false)];
        let overlays = self.state.overlays.iter();
        sheets.extend(overlays.map(|open| (&open.sheet, open.at, open.overlay.dims)));
        sheets
    }

    pub fn handle(&mut self, event: PlayerEvent) -> Reaction {
        match event {
            PlayerEvent::Press(at) => {
                self.pressed = Some((at, self.path(at)));
                Reaction::None
            }
            PlayerEvent::Release(at) => {
                let Some((from, pressed)) = self.pressed.take() else {
                    return Reaction::None;
                };
                if let Some(top) = self.state.overlays.last()
                    && top.overlay.closes_outside
                    && ![from, at].iter().any(|at| top.area().contains(*at))
                {
                    self.state.overlays.pop();
                    return Reaction::None;
                }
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
        let mut found = vec![];
        for (sheet, at, dims) in self.sheets() {
            if dims {
                // What is behind it cannot be clicked.
                found.clear();
            }
            let items = sheet.scene.items.iter();
            let hotspots = items.filter(|item| !self.interactions(item.node).is_empty());
            found.extend(hotspots.map(|item| on_stage(item, sheet, at)));
        }
        found
    }

    /// The layers at this point of the stage, from the outermost to the deepest.
    fn path(&self, at: Point) -> Vec<NodeId> {
        for (sheet, place, dims) in self.sheets().into_iter().rev() {
            if sheet.area.size().to_rect().contains(at - place.to_vec2()) {
                let page = sheet.area.origin() + (at - place);
                return sheet.scene.hit_path(page, 0.0, &[]);
            }
            if dims {
                break;
            }
        }
        vec![]
    }

    /// Where a layer is on the stage.
    fn area_of(&self, layer: NodeId) -> Option<Rect> {
        let sheets = self.sheets().into_iter().rev();
        let mut found = sheets.filter_map(|(sheet, at, _)| {
            let item = sheet.scene.item(layer)?;
            Some(on_stage(item, sheet, at))
        });
        found.next()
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
            let wanted = interactions.find(|interaction| is_wanted(&interaction.trigger))?;
            Some((*layer, wanted.actions.clone()))
        });
        let Some((layer, actions)) = found else {
            return false;
        };
        // The first action can already remove the layer.
        let from = self.area_of(layer).unwrap_or_default();
        for action in actions {
            self.run(&action, from);
        }
        true
    }

    /// `from` is the area of the layer that the action belongs to.
    fn run(&mut self, action: &Action, from: Rect) {
        if !self.document.is_possible(self.page, action) {
            return;
        }
        let target = action.target().flatten();
        // Links, scrolling and what closes something have no new screen.
        let new = target.and_then(|id| sheet(&self.document, id, self.device, &self.fonts));
        match (action, new) {
            (Action::Navigate { .. }, Some(new)) => {
                self.state.overlays.clear();
                if new.node != self.state.screen.node {
                    let old = mem::replace(&mut self.state.screen, new);
                    self.state.history.push(old);
                }
            }
            (Action::Back, _) => {
                if self.state.overlays.pop().is_none()
                    && let Some(last) = self.state.history.pop()
                {
                    self.state.screen = last;
                }
            }
            (Action::OpenOverlay { overlay, .. }, Some(sheet)) => {
                let at = place(overlay.place, sheet.area.size(), self.stage(), from);
                let overlay = *overlay;
                self.state.overlays.push(Opened { sheet, overlay, at });
            }
            (Action::SwapOverlay { .. }, Some(sheet)) => {
                let stage = self.stage();
                if let Some(top) = self.state.overlays.last_mut() {
                    // Where the layer was that opened the first one.
                    let from = Rect::from_points(top.at, top.at);
                    top.at = place(top.overlay.place, sheet.area.size(), stage, from);
                    top.sheet = sheet;
                }
            }
            (Action::CloseOverlay, _) => _ = self.state.overlays.pop(),
            _ => {}
        }
    }
}

impl Opened {
    /// On the stage.
    fn area(&self) -> Rect {
        Rect::from_origin_size(self.at, self.sheet.area.size())
    }
}

fn on_stage(item: &SceneItem, sheet: &Sheet, at: Point) -> Rect {
    let area = item.transform.transform_rect_bbox(item.size.to_rect());
    area + (at - sheet.area.origin())
}

/// Where the top left corner of an overlay is. `from` is the area of the layer that opened it.
fn place(place: OverlayPlace, size: Size, stage: Size, from: Rect) -> Point {
    let end = stage - size;
    let middle = end / 2.0;
    let (x, y) = match place {
        OverlayPlace::Center => (middle.width, middle.height),
        OverlayPlace::Top => (middle.width, 0.0),
        OverlayPlace::Bottom => (middle.width, end.height),
        OverlayPlace::Left => (0.0, middle.height),
        OverlayPlace::Right => (end.width, middle.height),
        // As far as it fits on the stage.
        OverlayPlace::Below => (
            from.x0.min(end.width).max(0.0),
            from.y1.min(end.height).max(0.0),
        ),
    };
    Point::new(x, y)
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
    fn overlays_lie_on_the_screen_until_they_are_closed() {
        let (mut document, page, [first, second, button]) = example();
        let rect = Rect::new(900.0, 0.0, 940.0, 60.0);
        let menu = Node::frame(Parent::Page(page), "Menu", rect);
        let menu = document.add_node(menu).unwrap();
        let mut open = |overlay| {
            let action = Action::OpenOverlay {
                target: Some(menu),
                overlay,
                transition: Transition::default(),
            };
            let prop = Prop::Interactions(vec![on(Trigger::Click, action)]);
            let set = Op::Set { node: button, prop };
            document.apply(set).unwrap();
            let mut player = play(&document, page, first);
            click(&mut player, (20.0, 20.0));
            player
        };
        let mut player = open(Overlay::default());
        assert_eq!(player.view()[1].at, Point::new(30.0, 70.0));
        assert!(player.view()[1].dims && player.hotspots().is_empty());
        click(&mut player, (50.0, 100.0));
        assert_eq!(player.view().len(), 2);
        click(&mut player, (5.0, 5.0));
        assert_eq!(player.view().len(), 1);

        // Like a menu: below the button, and the button can be clicked again.
        let mut player = open(Overlay {
            place: OverlayPlace::Below,
            dims: false,
            closes_outside: false,
        });
        assert_eq!(player.view()[1].at, Point::new(10.0, 30.0));
        click(&mut player, (20.0, 20.0));
        assert_eq!(player.view().len(), 3);

        // Back closes overlays before it leaves the screen.
        let from = Rect::ZERO;
        let transition = Transition::default();
        let target = Some(second);
        let swap = Action::SwapOverlay { target, transition };
        player.run(&swap, from);
        assert_eq!(player.view()[2].area.width(), 100.0);
        player.run(&Action::Back, from);
        player.run(&Action::Back, from);
        assert_eq!((player.view().len(), player.screen()), (1, first));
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
