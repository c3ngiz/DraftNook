//! Plays a prototype.
//!
//! The player is a state machine: events and time go in, and a list of layers to draw comes
//! out. It knows nothing about windows, so tests can play a prototype, too. It works on a copy
//! of the document and cannot change the design.

mod changes;
mod scrolling;
mod transition;

use std::collections::BTreeMap;
use std::mem;
use std::sync::Arc;

use draftnook_doc::kurbo::{Point, Rect, Size, Vec2};
use draftnook_doc::{
    Action, Branch, Document, NodeId, Overlay, OverlayPlace, PageId, Parent, Transition,
    TransitionKind, Trigger, web_link,
};
use draftnook_scene::{Scene, SceneItem, build_layers, laid_out};
use draftnook_text::Fonts;

use changes::Changes;
use scrolling::{Scrolling, raise_fixed};
use transition::Moving;

pub struct Player {
    /// As it is in the file.
    design: Document,
    changes: Changes,
    /// The design with the changes, laid out.
    document: Document,
    page: PageId,
    fonts: Arc<Fonts>,
    /// `None` makes the stage as large as the screen.
    device: Option<Size>,
    state: State,
    moving: Option<Moving>,
    scrolling: Option<Scrolling>,
    /// The layers under the pointer.
    under: Vec<NodeId>,
    /// What ends when the pointer leaves or lets go.
    held: Vec<Held>,
    /// The layers under the pointer when the button was pressed, as long as it is down.
    pressed: Option<(Point, Vec<NodeId>)>,
}

/// Everything that an action changes.
#[derive(Debug, Clone)]
struct State {
    screen: Sheet,
    /// From back to front.
    overlays: Vec<Opened>,
    /// The screens before, the last one at the end, and how each of them was left.
    history: Vec<(Sheet, Transition)>,
}

/// A screen that is being shown.
#[derive(Debug, Clone)]
struct Sheet {
    node: NodeId,
    scene: Arc<Scene>,
    /// The scene before anything was scrolled.
    base: Arc<Scene>,
    /// How far each frame is scrolled.
    scrolled: BTreeMap<NodeId, Vec2>,
    /// The visible part of the scene.
    area: Rect,
    /// Milliseconds since it appeared.
    clock: f64,
    /// What the clock said when an instance changed. Its delays start again.
    changed: BTreeMap<NodeId, f64>,
}

/// An overlay that is open.
#[derive(Debug, Clone)]
struct Opened {
    sheet: Sheet,
    overlay: Overlay,
    /// Where its top left corner is on the stage.
    at: Point,
    /// How it appeared.
    transition: Transition,
}

/// An action that lasts only as long as the pointer stays, or as the button is down.
struct Held {
    by_press: bool,
    /// Where the layer is that started it.
    area: Rect,
    /// How it was before, if it led to another screen or overlay.
    state: Option<State>,
    /// Before and after it.
    changes: [Changes; 2],
    /// How the changes appeared, and disappear again.
    transition: Transition,
}

/// Something to draw on the stage.
#[derive(Debug, Clone)]
pub struct Shown {
    /// The screen or overlay.
    pub node: NodeId,
    pub scene: Arc<Scene>,
    /// The part of the scene to draw.
    pub area: Rect,
    /// Where the top left corner of that part is on the stage.
    pub at: Point,
    /// Like the next one, from 0 to 1.
    pub opacity: f64,
    /// How much darker everything behind it is.
    pub dim: f64,
}

/// A shorter movement is still a click, on the stage.
const DRAG_DISTANCE: f64 = 4.0;

/// All points count from the top left corner of the stage.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// Can also be outside of the stage.
    Move(Point),
    Press(Point),
    Release(Point),
    /// The wheel was turned. Positive numbers show what is further right or down.
    Scroll {
        at: Point,
        by: Vec2,
    },
    /// Written like in `Trigger::Key`.
    Key(String),
}

/// What the window has to do after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reaction {
    None,
    /// The click was beside everything that can be clicked.
    Missed,
    /// Somebody wants to open this web page.
    Open(String),
}

impl Reaction {
    /// Only a click can miss.
    fn or_nothing(self) -> Self {
        match self {
            Self::Missed => Self::None,
            other => other,
        }
    }
}

impl Player {
    /// `design` is what the file contains. `None` if there is no such screen.
    pub fn new(design: Document, page: PageId, start: NodeId, fonts: Arc<Fonts>) -> Option<Self> {
        let document = laid_out(&design, &fonts);
        if !document.screens(page).contains(&start) {
            return None;
        }
        let device = document.page(page)?.device.size();
        let screen = sheet(&document, start, device, &fonts)?;
        Some(Self {
            design,
            changes: Changes::default(),
            document,
            page,
            fonts,
            device,
            state: State {
                screen,
                overlays: vec![],
                history: vec![],
            },
            moving: None,
            scrolling: None,
            under: vec![],
            held: vec![],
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
        let now = self.resting();
        match &self.moving {
            Some(moving) => moving.view(&now, self.stage()),
            None => now,
        }
    }

    /// Like `view`, once every transition is over.
    fn resting(&self) -> Vec<Shown> {
        let shown = |(sheet, at, dims): (&Sheet, Point, bool)| Shown {
            node: sheet.node,
            scene: Arc::clone(&sheet.scene),
            area: sheet.area,
            at,
            opacity: 1.0,
            dim: if dims { 1.0 } else { 0.0 },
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
            PlayerEvent::Move(at) => self.move_to(at),
            PlayerEvent::Press(at) => {
                let path = self.path(at);
                self.pressed = Some((at, path.clone()));
                self.fire(&path, |trigger| *trigger == Trigger::Press)
                    .or_nothing()
            }
            PlayerEvent::Release(at) => self.release(at),
            PlayerEvent::Scroll { at, by } => {
                self.scroll(at, by);
                Reaction::None
            }
            PlayerEvent::Key(key) => {
                let mut layers = vec![];
                for (sheet, _, dims) in self.sheets() {
                    if dims {
                        layers.clear();
                    }
                    layers.extend(sheet.scene.items.iter().map(|item| item.node));
                }
                self.fire(
                    &layers,
                    |trigger| matches!(trigger, Trigger::Key(wanted) if *wanted == key),
                )
                .or_nothing()
            }
        }
    }

    /// Lets time pass, in milliseconds.
    pub fn tick(&mut self, time: f64) -> Reaction {
        if let Some(moving) = &mut self.moving {
            moving.clock += time;
        }
        self.moving.take_if(|moving| moving.is_over());
        self.tick_scrolling(time);
        let mut due = vec![];
        let overlays = self.state.overlays.iter_mut().map(|open| &mut open.sheet);
        for sheet in [&mut self.state.screen].into_iter().chain(overlays) {
            let before = sheet.clock;
            sheet.clock += time;
            for item in &sheet.scene.items {
                let start = sheet.start(&self.document, item.node);
                let is_due = |delay: &f64| (before - start..sheet.clock - start).contains(delay);
                for interaction in self.document.interactions(item.node) {
                    if let Trigger::Delay(delay) = interaction.trigger
                        && is_due(&delay)
                        && !due.contains(&(item.node, delay))
                    {
                        due.push((item.node, delay));
                    }
                }
            }
        }
        let mut reaction = Reaction::None;
        for (layer, delay) in due {
            // One of the actions before can have left the screen.
            if self.area_of(layer).is_some() {
                let result = self.fire(&[layer], |trigger| *trigger == Trigger::Delay(delay));
                if result != Reaction::Missed {
                    reaction = result;
                }
            }
        }
        reaction
    }

    /// How long until something changes without an event, in milliseconds.
    pub fn next_change(&self) -> Option<f64> {
        if self.moving.is_some() || self.scrolling.is_some() {
            return Some(0.0);
        }
        let mut next: Option<f64> = None;
        for (sheet, ..) in self.sheets() {
            for item in &sheet.scene.items {
                let clock = sheet.clock - sheet.start(&self.document, item.node);
                for interaction in self.document.interactions(item.node) {
                    if let Trigger::Delay(delay) = interaction.trigger
                        && delay >= clock
                    {
                        let left = delay - clock;
                        next = Some(next.map_or(left, |next| next.min(left)));
                    }
                }
            }
        }
        next
    }

    fn move_to(&mut self, at: Point) -> Reaction {
        if let Some((from, path)) = &self.pressed
            && from.distance(at) > DRAG_DISTANCE
        {
            let path = path.clone();
            let reaction = self.fire(&path, |trigger| *trigger == Trigger::Drag);
            if reaction != Reaction::Missed {
                // It was a drag, so letting go is not a click anymore.
                self.pressed = None;
                self.under = self.path(at);
                return reaction;
            }
        }
        let is_left = |held: &Held| !held.by_press && !held.area.contains(at);
        self.end_held(is_left);
        let now = self.path(at);
        let before = mem::replace(&mut self.under, now.clone());
        let mut reaction = Reaction::None;
        let mut fire = |player: &mut Self, layer, is_wanted: fn(&Trigger) -> bool| {
            let result = player.fire(&[layer], is_wanted);
            if result != Reaction::Missed {
                reaction = result;
                // Another screen at the same place does not count as entered. Otherwise, two
                // screens could show each other forever.
                player.under = player.path(at);
            }
        };
        for layer in before.iter().filter(|layer| !now.contains(layer)) {
            fire(self, *layer, |trigger| *trigger == Trigger::MouseLeave);
        }
        for layer in now.iter().filter(|layer| !before.contains(layer)) {
            fire(self, *layer, |trigger| *trigger == Trigger::MouseEnter);
            fire(self, *layer, |trigger| *trigger == Trigger::Hover);
        }
        reaction
    }

    fn release(&mut self, at: Point) -> Reaction {
        self.end_held(|held| held.by_press);
        let Some((from, pressed)) = self.pressed.take() else {
            return Reaction::None;
        };
        if let Some(top) = self.state.overlays.last()
            && top.overlay.closes_outside
            && ![from, at].iter().any(|at| top.area().contains(*at))
        {
            self.close_overlay();
            return Reaction::None;
        }
        let mut path = self.path(at);
        // What the pointer left meanwhile was not clicked.
        path.retain(|layer| pressed.contains(layer));
        self.fire(&path, |trigger| *trigger == Trigger::Click)
    }

    /// Goes back to how it was before the first of these started.
    fn end_held(&mut self, is_over: impl Fn(&Held) -> bool) {
        let Some(first) = self.held.iter().position(is_over) else {
            return;
        };
        let ended = self.held.split_off(first);
        let mut transition = ended[0].transition;
        let old = self.changes.clone();
        for held in ended.iter().rev() {
            self.changes.take_back(&held.changes);
        }
        let state = ended.into_iter().find_map(|held| held.state);
        if state.is_none() && old == self.changes {
            return;
        }
        if let Some(state) = state {
            self.state = state;
            self.moving = None;
            self.scrolling = None;
            transition.kind = TransitionKind::Instant;
        }
        self.refresh(transition);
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
            let hotspots =
                items.filter(|item| self.document.interactions(item.node).next().is_some());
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

    /// Runs what the deepest of these layers does after such a trigger. An instance can do
    /// something on its own and because of its component. `Missed` means that there is
    /// nothing to do.
    fn fire(&mut self, path: &[NodeId], is_wanted: impl Fn(&Trigger) -> bool) -> Reaction {
        let found = path.iter().rev().find_map(|layer| {
            let interactions = self.document.interactions(*layer);
            let wanted = interactions.filter(|interaction| is_wanted(&interaction.trigger));
            let wanted: Vec<_> = wanted.cloned().collect();
            let trigger = wanted.first()?.trigger.clone();
            Some((*layer, trigger, wanted))
        });
        let Some((layer, trigger, interactions)) = found else {
            return Reaction::Missed;
        };
        // The first action can already remove the layer.
        let from = self.area_of(layer).unwrap_or_default();
        let before = (self.state.clone(), self.changes.clone());
        let mut transition = Transition::default();
        let mut reaction = Reaction::None;
        let actions = interactions.into_iter().flat_map(|entry| entry.actions);
        // The next one is at the end, so that a condition can put its actions there.
        let mut open: Vec<_> = actions.collect();
        open.reverse();
        while let Some(action) = open.pop() {
            if let Action::If {
                branches,
                otherwise,
            } = action
            {
                let modes = self.document.modes_at(layer);
                let is_true = |branch: &Branch| {
                    let result = self.document.is_fulfilled(&branch.condition, &modes);
                    result.unwrap_or(false)
                };
                let branch = branches.into_iter().find(is_true);
                let chosen = branch.map_or(otherwise, |branch| branch.actions);
                open.extend(chosen.into_iter().rev());
                continue;
            }
            if let Action::OpenLink { url } = &action
                && let Some(url) = web_link(url)
            {
                reaction = Reaction::Open(url.to_owned());
            }
            if let Action::ChangeTo {
                transition: how, ..
            } = &action
            {
                transition = *how;
            }
            self.run(&action, layer, from);
        }
        let is_moved = self.state.places() != before.0.places();
        if let Trigger::Hover | Trigger::Press = trigger {
            self.held.push(Held {
                by_press: trigger == Trigger::Press,
                area: from,
                state: is_moved.then_some(before.0),
                changes: [before.1, self.changes.clone()],
                transition,
            });
        } else if is_moved {
            // This stays, so nothing may take it back later.
            self.held.iter_mut().for_each(|held| held.state = None);
        }
        reaction
    }

    /// `from` is the area of the layer that the action belongs to.
    fn run(&mut self, action: &Action, layer: NodeId, from: Rect) {
        if !self.document.is_possible(self.page, action) {
            return;
        }
        let target = action.target().flatten();
        if let (Action::ChangeTo { transition, .. }, Some(variant)) = (action, target) {
            let changed = self.changes.change_to(&self.document, layer, variant);
            if let Some(instance) = changed {
                self.refresh(*transition);
                self.restart_delays(instance);
            }
            return;
        }
        match action {
            Action::SetVariable {
                variable: Some(variable),
                to,
            } => {
                let modes = self.document.modes_at(layer);
                // A formula that makes no sense changes nothing. The panel warns about it.
                if let Ok(value) = self.document.new_value(*variable, to, &modes) {
                    self.changes.variables.insert(*variable, value);
                    self.refresh(Transition::default());
                }
                return;
            }
            Action::SetMode {
                mode: Some((collection, mode)),
            } => {
                self.changes.modes.insert(*collection, *mode);
                self.refresh(Transition::default());
                return;
            }
            _ => {}
        }
        // Links, scrolling and what closes something have no new screen.
        let new = target.and_then(|id| sheet(&self.document, id, self.device, &self.fonts));
        let transition = action.transition().copied().unwrap_or_default();
        match (action, new) {
            (Action::Navigate { .. }, Some(new)) => self.change(transition, false, |state| {
                state.overlays.clear();
                if new.node != state.screen.node {
                    let old = mem::replace(&mut state.screen, new);
                    state.history.push((old, transition));
                }
            }),
            (Action::Back, _) if !self.state.overlays.is_empty() => self.close_overlay(),
            (Action::Back, _) => {
                if let Some((last, transition)) = self.state.history.pop() {
                    // It can have changed meanwhile.
                    let mut last = self.rebuilt(&last);
                    last.clock = 0.0;
                    last.changed.clear();
                    self.change(transition, true, |state| state.screen = last);
                }
            }
            (Action::OpenOverlay { overlay, .. }, Some(sheet)) => {
                let opened = Opened {
                    at: place(overlay.place, sheet.area.size(), self.stage(), from),
                    sheet,
                    overlay: *overlay,
                    transition,
                };
                self.change(transition, false, |state| state.overlays.push(opened));
            }
            (Action::SwapOverlay { .. }, Some(sheet)) => {
                let stage = self.stage();
                self.change(transition, false, |state| {
                    if let Some(top) = state.overlays.last_mut() {
                        // Where the layer was that opened the first one.
                        let from = Rect::from_points(top.at, top.at);
                        top.at = place(top.overlay.place, sheet.area.size(), stage, from);
                        top.sheet = sheet;
                        top.transition = transition;
                    }
                });
            }
            (Action::CloseOverlay, _) => self.close_overlay(),
            (
                Action::ScrollTo {
                    target: Some(target),
                    ..
                },
                _,
            ) => {
                let sheets = self.sheets().into_iter().enumerate();
                let mut ways = sheets.filter_map(|(index, (sheet, ..))| {
                    sheet.way_to(&self.document, *target, index, transition)
                });
                self.scrolling = ways.next();
                self.tick_scrolling(0.0);
            }
            _ => {}
        }
    }

    /// The innermost frame at this point that can still move that way is scrolled.
    fn scroll(&mut self, at: Point, by: Vec2) {
        let path = self.path(at);
        self.scrolling = None;
        for index in (0..self.sheets().len()).rev() {
            let document = &self.document;
            let sheet = match index.checked_sub(1) {
                None => &mut self.state.screen,
                Some(index) => &mut self.state.overlays[index].sheet,
            };
            for layer in path.iter().rev() {
                if sheet.base.item(*layer).is_none() {
                    continue;
                }
                let old = sheet.scrolled.get(layer).copied().unwrap_or_default();
                if sheet.scroll(document, *layer, old + by) {
                    // The pointer did not move, so it does not enter anything.
                    self.under = self.path(at);
                    return;
                }
            }
        }
    }

    fn tick_scrolling(&mut self, time: f64) {
        let Some(scrolling) = &mut self.scrolling else {
            return;
        };
        let to = scrolling.tick(time);
        let sheet = match scrolling.sheet.checked_sub(1) {
            None => Some(&mut self.state.screen),
            Some(index) => self
                .state
                .overlays
                .get_mut(index)
                .map(|open| &mut open.sheet),
        };
        if let Some(sheet) = sheet {
            sheet.scroll(&self.document, scrolling.frame, to);
        }
        self.scrolling.take_if(|scrolling| scrolling.is_over());
    }

    fn close_overlay(&mut self) {
        if let Some(top) = self.state.overlays.last() {
            self.change(top.transition, true, |state| _ = state.overlays.pop());
        }
    }

    /// Everything reacts to the new state at once, and only the view needs more time.
    fn change(&mut self, transition: Transition, backwards: bool, change: impl FnOnce(&mut State)) {
        let before = self.resting();
        self.scrolling = None;
        change(&mut self.state);
        self.animate(before, transition, backwards);
    }

    /// Shows everything again after `changes` got something new.
    fn refresh(&mut self, transition: Transition) {
        let before = self.resting();
        self.document = laid_out(&self.changes.apply(&self.design, self.page), &self.fonts);
        self.state.screen = self.rebuilt(&self.state.screen);
        for index in 0..self.state.overlays.len() {
            self.state.overlays[index].sheet = self.rebuilt(&self.state.overlays[index].sheet);
        }
        self.animate(before, transition, false);
    }

    /// The same screen as the document shows it now.
    fn rebuilt(&self, old: &Sheet) -> Sheet {
        let new = sheet(&self.document, old.node, self.device, &self.fonts);
        let Some(mut new) = new else {
            return old.clone();
        };
        new.clock = old.clock;
        new.changed = old.changed.clone();
        for (frame, to) in &old.scrolled {
            new.scroll(&self.document, *frame, *to);
        }
        new
    }

    fn restart_delays(&mut self, instance: NodeId) {
        let overlays = self.state.overlays.iter_mut().map(|open| &mut open.sheet);
        for sheet in [&mut self.state.screen].into_iter().chain(overlays) {
            if sheet.scene.item(instance).is_some() {
                sheet.changed.insert(instance, sheet.clock);
            }
        }
    }

    fn animate(&mut self, before: Vec<Shown>, transition: Transition, backwards: bool) {
        let is_instant = transition.kind == TransitionKind::Instant || transition.duration <= 0.0;
        self.moving = (!is_instant).then_some(Moving {
            transition,
            before,
            backwards,
            clock: 0.0,
        });
    }
}

impl State {
    /// The screen and the overlays, and how far each of them is scrolled.
    fn places(&self) -> Vec<(NodeId, &BTreeMap<NodeId, Vec2>)> {
        let overlays = self.overlays.iter().map(|open| &open.sheet);
        let sheets = [&self.screen].into_iter().chain(overlays);
        sheets.map(|sheet| (sheet.node, &sheet.scrolled)).collect()
    }
}

impl Sheet {
    /// What the clock said when the layer appeared.
    fn start(&self, document: &Document, layer: NodeId) -> f64 {
        let mut start: f64 = 0.0;
        let mut next = Some(layer);
        while let Some(id) = next.filter(|_| !self.changed.is_empty()) {
            start = start.max(self.changed.get(&id).copied().unwrap_or_default());
            next = document.node(id).and_then(|node| match node.parent {
                Parent::Node(parent) => Some(parent),
                Parent::Page(_) => None,
            });
        }
        start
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
    raise_fixed(&mut scene, document);
    let base = Arc::new(scene);
    let mut sheet = Sheet {
        node,
        scene: Arc::clone(&base),
        base,
        scrolled: BTreeMap::new(),
        area,
        clock: 0.0,
        changed: BTreeMap::new(),
    };
    // What belongs to the lower end of the device is there from the start.
    sheet.update(document);
    Some(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::{Interaction, Node, Op, PageProp, Prop, Scroll, WhenScrolled};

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
        assert!(player.view()[1].dim == 1.0 && player.hotspots().is_empty());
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
        player.run(&swap, button, from);
        assert_eq!(player.view()[2].area.width(), 100.0);
        player.run(&Action::Back, button, from);
        player.run(&Action::Back, button, from);
        assert_eq!((player.view().len(), player.screen()), (1, first));
    }

    #[test]
    fn hovering_and_pressing_end_again() {
        let (mut document, page, [first, second, button]) = example();
        let go = document.node(button).unwrap().interactions[0].actions[0].clone();
        let mut with = |trigger| {
            let prop = Prop::Interactions(vec![on(trigger, go.clone())]);
            let set = Op::Set { node: button, prop };
            document.apply(set).unwrap();
            play(&document, page, first)
        };
        let at = |x: f64| Point::new(x, 20.0);

        let mut player = with(Trigger::Hover);
        player.handle(PlayerEvent::Move(at(20.0)));
        assert_eq!(player.screen(), second);
        player.handle(PlayerEvent::Move(at(30.0)));
        assert_eq!(player.screen(), second);
        player.handle(PlayerEvent::Move(at(80.0)));
        assert_eq!(player.screen(), first);

        let mut player = with(Trigger::Press);
        player.handle(PlayerEvent::Press(at(20.0)));
        assert_eq!(player.screen(), second);
        player.handle(PlayerEvent::Release(at(20.0)));
        assert_eq!(player.screen(), first);

        let mut player = with(Trigger::MouseLeave);
        player.handle(PlayerEvent::Move(at(20.0)));
        assert_eq!(player.screen(), first);
        player.handle(PlayerEvent::Move(at(80.0)));
        assert_eq!(player.screen(), second);

        let mut player = with(Trigger::Drag);
        player.handle(PlayerEvent::Press(at(20.0)));
        player.handle(PlayerEvent::Move(at(22.0)));
        assert_eq!(player.screen(), first);
        player.handle(PlayerEvent::Move(at(40.0)));
        assert_eq!(player.screen(), second);

        let mut player = with(Trigger::Key("Ctrl+K".to_owned()));
        player.handle(PlayerEvent::Key("K".to_owned()));
        assert_eq!(player.screen(), first);
        player.handle(PlayerEvent::Key("Ctrl+K".to_owned()));
        assert_eq!(player.screen(), second);
    }

    #[test]
    fn a_delay_belongs_to_its_screen() {
        let (mut document, page, [first, second, button]) = example();
        let press = document.node(button).unwrap().interactions[0].clone();
        let delay = on(Trigger::Delay(100.0), press.actions[0].clone());
        let prop = Prop::Interactions(vec![press, delay]);
        document.apply(Op::Set { node: button, prop }).unwrap();

        let mut player = play(&document, page, first);
        player.tick(99.0);
        assert_eq!(player.next_change(), Some(1.0));
        assert_eq!(player.screen(), first);
        player.tick(2.0);
        assert_eq!(player.screen(), second);
        assert_eq!(player.next_change(), None);

        // Somebody was faster, and is back before the time would be over.
        let mut player = play(&document, page, first);
        player.tick(90.0);
        click(&mut player, (20.0, 20.0));
        player.tick(50.0);
        click(&mut player, (20.0, 20.0));
        player.tick(50.0);
        assert_eq!(player.screen(), first);
    }

    #[test]
    fn a_click_counts_while_a_screen_still_moves() {
        let (mut document, page, [first, second, button]) = example();
        let action = Action::Navigate {
            target: Some(second),
            transition: Transition {
                kind: TransitionKind::Push,
                easing: draftnook_doc::Easing::Linear,
                duration: 200.0,
                ..Transition::default()
            },
        };
        let prop = Prop::Interactions(vec![on(Trigger::Click, action)]);
        document.apply(Op::Set { node: button, prop }).unwrap();
        let mut player = play(&document, page, first);
        click(&mut player, (20.0, 20.0));
        player.tick(50.0);
        let places: Vec<_> = player.view().iter().map(|shown| shown.at.x).collect();
        assert_eq!(places, [-25.0, 75.0]);

        click(&mut player, (20.0, 20.0));
        assert_eq!(player.screen(), first);
        player.tick(200.0);
        assert_eq!((player.view().len(), player.next_change()), (1, None));
    }

    /// A screen as large as the stage with a header, a long list and a part of the list.
    fn long_screen(when_scrolled: WhenScrolled) -> (Document, PageId, [NodeId; 3]) {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let mut add = |parent, name, y0, y1| {
            let rect = Rect::new(0.0, y0, 100.0, y1);
            document.add_node(Node::frame(parent, name, rect)).unwrap()
        };
        let screen = add(Parent::Page(page), "Screen", 0.0, 200.0);
        let header = add(Parent::Node(screen), "Header", 20.0, 50.0);
        let list = add(Parent::Node(screen), "List", 50.0, 500.0);
        let part = add(Parent::Node(list), "Part", 150.0, 200.0);
        for (node, prop) in [
            (screen, Prop::Scroll(Scroll::Vertical)),
            (header, Prop::WhenScrolled(when_scrolled)),
        ] {
            document.apply(Op::Set { node, prop }).unwrap();
        }
        (document, page, [screen, header, part])
    }

    #[test]
    fn a_header_stays_and_scrolling_stops_at_the_end() {
        let at = Point::new(50.0, 150.0);
        let wheel = |player: &mut Player, y| {
            let by = Vec2::new(0.0, y);
            player.handle(PlayerEvent::Scroll { at, by });
        };
        for (when_scrolled, after_10, after_60, at_the_end) in [
            (WhenScrolled::Moves, 10.0, -40.0, -280.0),
            (WhenScrolled::Fixed, 20.0, 20.0, 20.0),
            (WhenScrolled::Sticks, 10.0, 0.0, 0.0),
        ] {
            let (document, page, [screen, header, part]) = long_screen(when_scrolled);
            let mut player = play(&document, page, screen);
            let top = |player: &Player, layer| player.area_of(layer).unwrap().y0;
            wheel(&mut player, 10.0);
            assert_eq!(top(&player, header), after_10);
            wheel(&mut player, 50.0);
            assert_eq!(top(&player, header), after_60);
            assert_eq!(top(&player, part), 140.0);
            wheel(&mut player, 9000.0);
            assert_eq!(top(&player, header), at_the_end);
            assert_eq!(top(&player, part), -100.0);
            // It covers the list, although it was behind it in the design.
            if when_scrolled != WhenScrolled::Moves {
                assert_eq!(player.path(Point::new(5.0, 25.0)).last(), Some(&header));
            }
            wheel(&mut player, -9000.0);
            assert_eq!(top(&player, header), 20.0);
        }
    }

    #[test]
    fn an_action_scrolls_to_a_layer() {
        let (document, page, [screen, _, part]) = long_screen(WhenScrolled::Moves);
        let mut player = play(&document, page, screen);
        let scroll = |kind| Action::ScrollTo {
            target: Some(part),
            transition: Transition {
                kind,
                easing: draftnook_doc::Easing::Linear,
                duration: 100.0,
                ..Transition::default()
            },
        };
        player.run(&scroll(TransitionKind::Move), screen, Rect::ZERO);
        player.tick(50.0);
        assert_eq!(player.area_of(part).unwrap().y0, 100.0);
        player.tick(60.0);
        assert_eq!(player.area_of(part).unwrap().y0, 0.0);
        assert_eq!(player.next_change(), None);

        let mut player = play(&document, page, screen);
        player.run(&scroll(TransitionKind::Instant), screen, Rect::ZERO);
        assert_eq!(player.area_of(part).unwrap().y0, 0.0);
    }

    #[test]
    fn a_screen_that_is_too_tall_can_be_scrolled() {
        let (mut document, page, [_, _, _]) = long_screen(WhenScrolled::Fixed);
        let rect = Rect::new(0.0, 0.0, 390.0, 2000.0);
        let tall = Node::frame(Parent::Page(page), "Tall", rect);
        let tall = document.add_node(tall).unwrap();
        let bar = Rect::new(0.0, 1950.0, 390.0, 2000.0);
        let mut bar = Node::frame(Parent::Node(tall), "Bar", bar);
        bar.when_scrolled = WhenScrolled::Fixed;
        bar.constraints[1] = draftnook_doc::Constraint::End;
        let bar = document.add_node(bar).unwrap();
        let prop = PageProp::Device(draftnook_doc::Device::Phone);
        document.apply(Op::SetPage { page, prop }).unwrap();
        let mut player = play(&document, page, tall);
        let bottom = |player: &Player, layer| player.area_of(layer).unwrap().y1;
        assert_eq!(bottom(&player, bar), 844.0);
        player.handle(PlayerEvent::Scroll {
            at: Point::new(5.0, 5.0),
            by: Vec2::new(0.0, 9000.0),
        });
        assert_eq!(
            (bottom(&player, bar), bottom(&player, tall)),
            (844.0, 844.0)
        );
    }

    #[test]
    fn only_web_pages_can_be_opened() {
        let (mut document, page, [first, _, button]) = example();
        for (address, expected) in [
            (
                "https://example.com",
                Reaction::Open("https://example.com".to_owned()),
            ),
            ("file:///C:/Windows/notepad.exe", Reaction::None),
        ] {
            let url = address.to_owned();
            let prop = Prop::Interactions(vec![on(Trigger::Click, Action::OpenLink { url })]);
            document.apply(Op::Set { node: button, prop }).unwrap();
            let mut player = play(&document, page, first);
            assert_eq!(click(&mut player, (20.0, 20.0)), expected);
        }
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
