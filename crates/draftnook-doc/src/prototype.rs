//! What happens in a prototype: when somebody does this, show that.

use serde::{Deserialize, Serialize};

use kurbo::{CubicBez, ParamCurve, Size};

use crate::{CollectionId, Document, ModeId, NodeId, NodeKind, PageId, Parent, VariableId};

/// How many conditions can lie in each other.
pub const MAX_CONDITIONS: usize = 4;

/// The longest delay or transition, in milliseconds.
const MAX_TIME: f64 = 60_000.0;

/// Where a prototype can start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    pub name: String,
    pub start: NodeId,
}

/// The screen of the device around a prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Device {
    /// As large as each screen.
    #[default]
    None,
    Phone,
    Tablet,
    Laptop,
}

impl Device {
    pub fn size(self) -> Option<Size> {
        match self {
            Self::None => None,
            Self::Phone => Some(Size::new(390.0, 844.0)),
            Self::Tablet => Some(Size::new(820.0, 1180.0)),
            Self::Laptop => Some(Size::new(1440.0, 900.0)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Interaction {
    pub trigger: Trigger,
    /// One after the other.
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Trigger {
    Click,
    Drag,
    /// Only while the pointer is over the layer. Then everything is like before.
    Hover,
    /// Only while the button is held down.
    Press,
    MouseEnter,
    MouseLeave,
    /// Like "Ctrl+Enter". Works wherever the pointer is.
    Key(String),
    /// Milliseconds after the screen appeared.
    Delay(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// Something that is not decided yet does nothing.
    Navigate {
        target: Option<NodeId>,
        transition: Transition,
    },
    Back,
    ScrollTo {
        target: Option<NodeId>,
        transition: Transition,
    },
    /// As it was typed. Only `web_link` says whether to open it.
    OpenLink {
        url: String,
    },
    OpenOverlay {
        target: Option<NodeId>,
        overlay: Overlay,
        transition: Transition,
    },
    /// Another overlay at the same place.
    SwapOverlay {
        target: Option<NodeId>,
        transition: Transition,
    },
    CloseOverlay,
    /// The instance around the layer shows another variant.
    ChangeTo {
        target: Option<NodeId>,
        transition: Transition,
    },
    /// Only while playing. The file keeps its own values.
    SetVariable {
        variable: Option<VariableId>,
        /// A formula, as `Document::stored_formula` returns it.
        to: String,
    },
    /// Like Dark, for the entire page.
    SetMode {
        mode: Option<(CollectionId, ModeId)>,
    },
    /// Runs the first branch whose condition is true, or else the last list.
    If {
        branches: Vec<Branch>,
        otherwise: Vec<Action>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    /// A formula, as `Document::stored_formula` returns it.
    pub condition: String,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub place: OverlayPlace,
    /// Everything behind it becomes darker.
    pub dims: bool,
    pub closes_outside: bool,
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            place: OverlayPlace::Center,
            dims: true,
            closes_outside: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OverlayPlace {
    #[default]
    Center,
    Top,
    Bottom,
    Left,
    Right,
    /// Right below the layer that opened it, like a menu.
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    /// Where the new screen comes from. Only for those that move.
    pub from: Side,
    pub easing: Easing,
    /// In milliseconds.
    pub duration: f64,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Instant,
            from: Side::Right,
            easing: Easing::InOut,
            duration: 300.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    Instant,
    Dissolve,
    /// The new screen moves over the old one.
    Move,
    /// The new screen pushes the old one away.
    Push,
    /// The old screen moves a little, too, and fades.
    Slide,
    /// Layers with the same name move from their old to their new place.
    Smart,
}

impl TransitionKind {
    pub fn has_side(self) -> bool {
        matches!(self, Self::Move | Self::Push | Self::Slide)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// How a movement gets faster and slower.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Easing {
    Linear,
    In,
    Out,
    InOut,
    /// The two handles of a curve from (0, 0) to (1, 1), like in CSS.
    Curve([f64; 4]),
    /// Moves too far and comes back. From 0 for not at all to 1 for a lot.
    Spring(f64),
}

impl Easing {
    /// How much of the way is done. Both numbers are from 0 to 1, but a spring can be over
    /// its goal for a while. The start and the end are always exact.
    pub fn at(self, time: f64) -> f64 {
        if time <= 0.0 {
            return 0.0;
        }
        if time >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => time,
            Self::In => curve([0.42, 0.0, 1.0, 1.0], time),
            Self::Out => curve([0.0, 0.0, 0.58, 1.0], time),
            Self::InOut => curve([0.42, 0.0, 0.58, 1.0], time),
            Self::Curve(handles) => curve(handles, time),
            Self::Spring(bounce) => {
                // A weight on a spring. The friction brings it to rest within the time, so
                // that only a thousandth is left at the end.
                let friction = 7.0;
                let speed = friction * (1.0 + 4.0 * bounce.clamp(0.0, 1.0)) - friction;
                let (sin, cos) = (speed * time).sin_cos();
                let swing = match speed {
                    0.0 => 1.0 + friction * time,
                    _ => cos + friction / speed * sin,
                };
                1.0 - (-friction * time).exp() * swing
            }
        }
    }

    fn is_valid(self) -> bool {
        match self {
            // A handle outside would go back in time.
            Self::Curve([x1, y1, x2, y2]) => {
                [x1, x2].iter().all(|x| (0.0..=1.0).contains(x))
                    && [y1, y2].iter().all(|y| (-10.0..=10.0).contains(y))
            }
            Self::Spring(bounce) => (0.0..=1.0).contains(&bounce),
            _ => true,
        }
    }
}

/// The y of the curve where its x is `time`.
fn curve([x1, y1, x2, y2]: [f64; 4], time: f64) -> f64 {
    let curve = CubicBez::new((0.0, 0.0), (x1, y1), (x2, y2), (1.0, 1.0));
    let (mut low, mut high) = (0.0, 1.0);
    // Each step halves the error, and nobody sees a millionth.
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        match curve.eval(middle).x < time {
            true => low = middle,
            false => high = middle,
        }
    }
    curve.eval((low + high) / 2.0).y
}

/// The directions in which the content of a frame can be scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Scroll {
    #[default]
    None,
    Vertical,
    Horizontal,
    Both,
}

impl Scroll {
    pub fn is_none(&self) -> bool {
        *self == Self::None
    }

    /// Horizontally and vertically.
    pub fn axes(self) -> [bool; 2] {
        [
            matches!(self, Self::Horizontal | Self::Both),
            matches!(self, Self::Vertical | Self::Both),
        ]
    }
}

/// What a layer does when the frame around it is scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WhenScrolled {
    #[default]
    Moves,
    /// Stays where it is.
    Fixed,
    /// Moves until it touches the top, and stays there.
    Sticks,
}

impl WhenScrolled {
    pub fn moves(&self) -> bool {
        *self == Self::Moves
    }
}

impl Interaction {
    pub(crate) fn is_valid(&self) -> bool {
        let is_time = |time: f64| (0.0..=MAX_TIME).contains(&time);
        let has_time = match self.trigger {
            Trigger::Delay(time) => is_time(time),
            _ => true,
        };
        let is_shallow = self
            .actions
            .iter()
            .all(|action| action.depth() <= MAX_CONDITIONS);
        if !is_shallow {
            return false;
        }
        let actions = self.all_actions().into_iter();
        let actions = actions.filter_map(Action::transition);
        let mut transitions =
            actions.map(|transition| is_time(transition.duration) && transition.easing.is_valid());
        has_time && transitions.all(|is_valid| is_valid)
    }
}

impl Interaction {
    /// Also the actions inside of conditions, each after the one it lies in.
    pub fn all_actions(&self) -> Vec<&Action> {
        let mut open: Vec<_> = self.actions.iter().rev().collect();
        let mut found = vec![];
        while let Some(action) = open.pop() {
            found.push(action);
            open.extend(action.inside().into_iter().flatten().rev());
        }
        found
    }

    /// `index` is the position in `all_actions`.
    pub fn action_mut(&mut self, index: usize) -> Option<&mut Action> {
        let (list, position) = find(&mut self.actions, index)?;
        list.get_mut(position)
    }

    /// `index` is the position in `all_actions`.
    pub fn remove_action(&mut self, index: usize) {
        if let Some((list, position)) = find(&mut self.actions, index) {
            list.remove(position);
        }
    }
}

/// The list that contains the action, and its position there.
fn find(list: &mut Vec<Action>, mut index: usize) -> Option<(&mut Vec<Action>, usize)> {
    let mut position = 0;
    loop {
        let size = list.get(position)?.size();
        if index < size {
            break;
        }
        index -= size;
        position += 1;
    }
    if index == 0 {
        return Some((list, position));
    }
    // The first one is the condition itself.
    index -= 1;
    for inner in list[position].inside_mut() {
        let size = inner.iter().map(Action::size).sum();
        if index < size {
            return find(inner, index);
        }
        index -= size;
    }
    None
}

impl Action {
    /// The lists of actions in a condition.
    fn inside(&self) -> Vec<&[Action]> {
        let Self::If {
            branches,
            otherwise,
        } = self
        else {
            return vec![];
        };
        let branches = branches.iter().map(|branch| &branch.actions[..]);
        branches.chain([&otherwise[..]]).collect()
    }

    fn inside_mut(&mut self) -> Vec<&mut Vec<Action>> {
        let Self::If {
            branches,
            otherwise,
        } = self
        else {
            return vec![];
        };
        let branches = branches.iter_mut().map(|branch| &mut branch.actions);
        branches.chain([otherwise]).collect()
    }

    /// Itself and everything inside.
    fn size(&self) -> usize {
        let inside = self.inside().into_iter().flatten();
        1 + inside.map(Self::size).sum::<usize>()
    }

    /// How many conditions lie in each other.
    pub fn depth(&self) -> usize {
        let inside = self.inside().into_iter().flatten();
        let deepest = inside.map(Self::depth).max().unwrap_or(0);
        deepest + usize::from(matches!(self, Self::If { .. }))
    }

    /// Changes this action and those inside of it.
    pub fn change_all(&mut self, change: &mut dyn FnMut(&mut Self)) {
        change(self);
        for inner in self.inside_mut().into_iter().flatten() {
            inner.change_all(change);
        }
    }

    /// Where it leads. `Some(None)` is not decided yet.
    pub fn target(&self) -> Option<Option<NodeId>> {
        match self {
            Self::Navigate { target, .. }
            | Self::ScrollTo { target, .. }
            | Self::OpenOverlay { target, .. }
            | Self::SwapOverlay { target, .. }
            | Self::ChangeTo { target, .. } => Some(*target),
            Self::Back
            | Self::OpenLink { .. }
            | Self::CloseOverlay
            | Self::SetVariable { .. }
            | Self::SetMode { .. }
            | Self::If { .. } => None,
        }
    }

    pub fn target_mut(&mut self) -> Option<&mut Option<NodeId>> {
        match self {
            Self::Navigate { target, .. }
            | Self::ScrollTo { target, .. }
            | Self::OpenOverlay { target, .. }
            | Self::SwapOverlay { target, .. }
            | Self::ChangeTo { target, .. } => Some(target),
            Self::Back
            | Self::OpenLink { .. }
            | Self::CloseOverlay
            | Self::SetVariable { .. }
            | Self::SetMode { .. }
            | Self::If { .. } => None,
        }
    }

    pub fn transition(&self) -> Option<&Transition> {
        match self {
            Self::Navigate { transition, .. }
            | Self::ScrollTo { transition, .. }
            | Self::OpenOverlay { transition, .. }
            | Self::SwapOverlay { transition, .. }
            | Self::ChangeTo { transition, .. } => Some(transition),
            Self::Back
            | Self::OpenLink { .. }
            | Self::CloseOverlay
            | Self::SetVariable { .. }
            | Self::SetMode { .. }
            | Self::If { .. } => None,
        }
    }

    pub fn transition_mut(&mut self) -> Option<&mut Transition> {
        match self {
            Self::Navigate { transition, .. }
            | Self::ScrollTo { transition, .. }
            | Self::OpenOverlay { transition, .. }
            | Self::SwapOverlay { transition, .. }
            | Self::ChangeTo { transition, .. } => Some(transition),
            Self::Back
            | Self::OpenLink { .. }
            | Self::CloseOverlay
            | Self::SetVariable { .. }
            | Self::SetMode { .. }
            | Self::If { .. } => None,
        }
    }
}

impl Document {
    /// The frames of a page that a prototype can show: those that are not inside of another
    /// one.
    pub fn screens(&self, page: PageId) -> Vec<NodeId> {
        let mut found = vec![];
        let mut open = self.page(page).map_or(vec![], |page| page.children.clone());
        open.reverse();
        while let Some(id) = open.pop() {
            match self.node(id) {
                Some(node) if node.kind == NodeKind::Section => {
                    open.extend(node.children.iter().rev());
                }
                Some(node) if matches!(node.kind, NodeKind::Frame { .. }) => found.push(id),
                Some(node) if matches!(node.kind, NodeKind::Instance(_)) => found.push(id),
                _ => {}
            }
        }
        found
    }

    /// The screen that a layer belongs to, or is.
    pub fn screen_of(&self, layer: NodeId) -> Option<NodeId> {
        let mut screen = layer;
        loop {
            match self.node(screen)?.parent {
                Parent::Node(parent)
                    if self
                        .node(parent)
                        .is_some_and(|node| node.kind != NodeKind::Section) =>
                {
                    screen = parent;
                }
                _ => return Some(screen),
            }
        }
    }

    /// What a layer does: for an instance, its own interactions and those of its component.
    pub fn interactions(&self, layer: NodeId) -> impl Iterator<Item = &Interaction> {
        let component = self.instance(layer).map(|shown| shown.component);
        let nodes = [Some(layer), component].into_iter().flatten();
        nodes.flat_map(|id| self.node(id).map_or(&[][..], |node| &node.interactions))
    }

    /// Whether the action leads somewhere. The target can be gone, or on another page.
    pub fn is_possible(&self, page: PageId, action: &Action) -> bool {
        let Some(target) = action.target() else {
            return true;
        };
        target.is_some_and(|target| match action {
            Action::ScrollTo { .. } => {
                let screen = self.screen_of(target);
                screen.is_some_and(|screen| self.screens(page).contains(&screen))
            }
            Action::ChangeTo { .. } => self.set_of(target).is_some(),
            _ => self.screens(page).contains(&target),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{History, Node, Op, Prop};
    use kurbo::Rect;

    #[test]
    fn actions_in_conditions_have_a_position() {
        let link = |url: &str| Action::OpenLink {
            url: url.to_owned(),
        };
        let branch = |actions| Branch {
            condition: String::new(),
            actions,
        };
        let inner = Action::If {
            branches: vec![branch(vec![link("3")])],
            otherwise: vec![],
        };
        let outer = Action::If {
            branches: vec![branch(vec![]), branch(vec![inner, link("4")])],
            otherwise: vec![link("5")],
        };
        let mut interaction = Interaction {
            trigger: Trigger::Click,
            actions: vec![link("0"), outer, link("6")],
        };
        let urls = |interaction: &Interaction| {
            let actions = interaction.all_actions().into_iter();
            let urls = actions.map(|action| match action {
                Action::OpenLink { url } => url.clone(),
                _ => "If".to_owned(),
            });
            urls.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(urls(&interaction), "0 If If 3 4 5 6");
        for index in 0..7 {
            let expected = interaction.all_actions()[index].clone();
            assert_eq!(interaction.action_mut(index), Some(&mut expected.clone()));
        }
        assert_eq!(interaction.action_mut(7), None);
        interaction.remove_action(3);
        interaction.remove_action(4);
        assert_eq!(urls(&interaction), "0 If If 4 6");

        // A file from somewhere else cannot use up the stack.
        assert!(interaction.is_valid());
        for _ in 0..MAX_CONDITIONS {
            let actions = std::mem::take(&mut interaction.actions);
            interaction.actions = vec![Action::If {
                branches: vec![branch(actions)],
                otherwise: vec![],
            }];
        }
        assert!(!interaction.is_valid());
    }

    #[test]
    fn every_easing_starts_and_ends_exactly() {
        for easing in [
            Easing::Linear,
            Easing::In,
            Easing::Out,
            Easing::InOut,
            Easing::Curve([0.2, -0.5, 0.1, 1.5]),
            Easing::Spring(0.0),
            Easing::Spring(1.0),
        ] {
            assert!(easing.is_valid());
            assert_eq!((easing.at(0.0), easing.at(1.0)), (0.0, 1.0));
            assert!(easing.at(0.001).abs() < 0.02, "{easing:?}");
            assert!((easing.at(0.999) - 1.0).abs() < 0.02, "{easing:?}");
        }
        assert!((Easing::InOut.at(0.5) - 0.5).abs() < 1e-5);
        assert!(Easing::In.at(0.3) < 0.3 && Easing::Out.at(0.3) > 0.3);
        let most = |easing: Easing| {
            (0..100)
                .map(|i| easing.at(f64::from(i) / 100.0))
                .fold(0.0, f64::max)
        };
        assert!(most(Easing::Spring(0.0)) <= 1.0);
        assert!(most(Easing::Spring(1.0)) > 1.2);
        assert!(!Easing::Curve([1.5, 0.0, 0.0, 0.0]).is_valid());
    }

    #[test]
    fn an_action_is_impossible_while_its_target_is_gone() {
        let mut document = Document::new();
        let page = document.add_page("Page 1");
        let other = document.add_page("Page 2");
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let mut add = |parent, name| {
            let node = Node::frame(parent, name, rect);
            document.add_node(node).unwrap()
        };
        let first = add(Parent::Page(page), "First");
        let second = add(Parent::Page(page), "Second");
        let inside = add(Parent::Node(second), "Inside");
        let far = add(Parent::Page(other), "Far");
        let go = |target| Action::Navigate {
            target,
            transition: Transition::default(),
        };
        let mut history = History::default();
        let interaction = Interaction {
            trigger: Trigger::Click,
            actions: vec![go(Some(second))],
        };
        let op = Op::Set {
            node: first,
            prop: Prop::Interactions(vec![interaction]),
        };
        history.commit(&mut document, vec![op]).unwrap();

        assert!(document.is_possible(page, &go(Some(second))));
        for target in [None, Some(inside), Some(far)] {
            assert!(!document.is_possible(page, &go(target)));
        }
        let scroll = Action::ScrollTo {
            target: Some(inside),
            transition: Transition::default(),
        };
        assert!(document.is_possible(page, &scroll));
        assert!(document.is_possible(page, &Action::Back));

        let saved = document.clone();
        history
            .commit(&mut document, vec![Op::Remove { node: second }])
            .unwrap();
        let action = document.node(first).unwrap().interactions[0].actions[0].clone();
        assert!(!document.is_possible(page, &action));
        history.undo(&mut document);
        assert_eq!(document, saved);
        assert!(document.is_possible(page, &action));
    }
}
