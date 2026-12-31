//! What happens in a prototype when somebody clicks a layer, and where it starts.

use draftnook_doc::{
    Action, Document, Easing, Flow, Interaction, Modes, NodeId, Op, Overlay, OverlayPlace, PageId,
    PageProp, Prop, Side, Transition, TransitionKind, Trigger, web_link,
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::commit::{check_instance, check_name, commit};
use crate::ids;
use crate::queue::Design;
use crate::read::{find, layers, outcome_ids, page, start};
use crate::variables::find_mode;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetInteractions {
    /// The layer, such as a button.
    id: String,
    /// Replaces all that the layer has. An empty list removes them.
    interactions: Vec<InteractionProps>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct InteractionProps {
    trigger: TriggerMode,
    /// Only for the trigger `key`: `Enter`, `Escape`, `Space`, `Left` or `Ctrl+Shift+K`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    /// Only for the trigger `delay`: milliseconds after the screen appeared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delay: Option<f64>,
    /// One after the other.
    actions: Vec<ActionProps>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum TriggerMode {
    Click,
    Drag,
    /// Only while the pointer is over the layer.
    Hover,
    /// Only while the button is held down.
    Press,
    MouseEnter,
    MouseLeave,
    Key,
    Delay,
}

/// A screen is a frame that lies directly on the same page, or in a section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(crate = "schemars")]
enum ActionProps {
    /// Shows another screen.
    Navigate {
        target: String,
        #[serde(default)]
        transition: TransitionProps,
    },
    Back,
    /// To a layer on the same screen.
    ScrollTo {
        target: String,
        #[serde(default)]
        transition: TransitionProps,
    },
    /// Shows a screen in front of the current one, like a dialog.
    OpenOverlay {
        target: String,
        #[serde(default)]
        place: PlaceMode,
        /// Everything behind it becomes darker.
        #[serde(default = "yes")]
        dims: bool,
        #[serde(default = "yes")]
        closes_outside: bool,
        #[serde(default)]
        transition: TransitionProps,
    },
    SwapOverlay {
        target: String,
        #[serde(default)]
        transition: TransitionProps,
    },
    CloseOverlay,
    /// Only web addresses.
    OpenLink {
        url: String,
    },
    /// The instance around the layer shows another variant, given by the ID of that component.
    ChangeTo {
        target: String,
        #[serde(default)]
        transition: TransitionProps,
    },
    /// Only while playing. The design keeps its own value.
    SetVariable {
        /// The ID of the variable.
        variable: String,
        /// A formula with the names of variables, such as `count + 1`, `not open`, `"Paid"`
        /// or `#FF0000`.
        to: String,
    },
    /// Shows the entire page in another mode, such as Dark. Only while playing.
    SetMode {
        /// The name of a collection.
        collection: String,
        mode: String,
    },
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum PlaceMode {
    #[default]
    Center,
    Top,
    Bottom,
    Left,
    Right,
    /// Right below the layer that opened it, like a menu.
    Below,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[schemars(crate = "schemars")]
struct TransitionProps {
    kind: TransitionMode,
    /// Where the new screen comes from, for `move`, `push` and `slide`.
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<SideMode>,
    easing: EasingProps,
    /// In milliseconds.
    duration: f64,
}

impl Default for TransitionProps {
    fn default() -> Self {
        Self::of(&Transition::default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum TransitionMode {
    Instant,
    Dissolve,
    /// The new screen moves over the old one.
    Move,
    /// The new screen pushes the old one away.
    Push,
    Slide,
    /// Layers with the same name move from their old to their new place.
    Smart,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum SideMode {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(crate = "schemars")]
enum EasingProps {
    Linear,
    In,
    Out,
    InOut,
    /// Like `cubic-bezier` in CSS.
    Curve([f64; 4]),
    /// How far it goes over its goal, from 0 to 1.
    Spring(f64),
}

/// The interactions, or else the names of what these words cannot say.
pub(crate) fn describe(
    document: &Document,
    interactions: &[Interaction],
) -> Result<Vec<InteractionProps>, Vec<&'static str>> {
    let mut missing = vec![];
    let mut found = vec![];
    for interaction in interactions {
        let (trigger, key, delay) = match &interaction.trigger {
            Trigger::Click => (TriggerMode::Click, None, None),
            Trigger::Drag => (TriggerMode::Drag, None, None),
            Trigger::Hover => (TriggerMode::Hover, None, None),
            Trigger::Press => (TriggerMode::Press, None, None),
            Trigger::MouseEnter => (TriggerMode::MouseEnter, None, None),
            Trigger::MouseLeave => (TriggerMode::MouseLeave, None, None),
            Trigger::Key(key) => (TriggerMode::Key, Some(key.clone()), None),
            Trigger::Delay(delay) => (TriggerMode::Delay, None, Some(*delay)),
        };
        let mut actions = vec![];
        for action in &interaction.actions {
            match ActionProps::of(document, action) {
                Ok(action) => actions.push(action),
                Err(what) if missing.contains(&what) => {}
                Err(what) => missing.push(what),
            }
        }
        found.push(InteractionProps {
            trigger,
            key,
            delay,
            actions,
        });
    }
    match missing.is_empty() {
        true => Ok(found),
        false => Err(missing),
    }
}

impl ActionProps {
    fn of(document: &Document, action: &Action) -> Result<Self, &'static str> {
        const MISSING: &str = "an action without a target";
        let id = |target: &Option<NodeId>| target.map(ids::layer).ok_or(MISSING);
        Ok(match action {
            Action::Navigate { target, transition } => Self::Navigate {
                target: id(target)?,
                transition: TransitionProps::of(transition),
            },
            Action::Back => Self::Back,
            Action::ScrollTo { target, transition } => Self::ScrollTo {
                target: id(target)?,
                transition: TransitionProps::of(transition),
            },
            Action::OpenLink { url } => Self::OpenLink { url: url.clone() },
            Action::OpenOverlay {
                target,
                overlay,
                transition,
            } => Self::OpenOverlay {
                target: id(target)?,
                place: match overlay.place {
                    OverlayPlace::Center => PlaceMode::Center,
                    OverlayPlace::Top => PlaceMode::Top,
                    OverlayPlace::Bottom => PlaceMode::Bottom,
                    OverlayPlace::Left => PlaceMode::Left,
                    OverlayPlace::Right => PlaceMode::Right,
                    OverlayPlace::Below => PlaceMode::Below,
                },
                dims: overlay.dims,
                closes_outside: overlay.closes_outside,
                transition: TransitionProps::of(transition),
            },
            Action::SwapOverlay { target, transition } => Self::SwapOverlay {
                target: id(target)?,
                transition: TransitionProps::of(transition),
            },
            Action::CloseOverlay => Self::CloseOverlay,
            Action::ChangeTo { target, transition } => Self::ChangeTo {
                target: id(target)?,
                transition: TransitionProps::of(transition),
            },
            Action::SetVariable { variable, to } => {
                let variable = variable.filter(|id| document.variable(*id).is_some());
                Self::SetVariable {
                    variable: variable.map(ids::variable).ok_or(MISSING)?,
                    to: document.typed_formula(to),
                }
            }
            Action::SetMode { mode } => {
                let (collection, mode) = mode.ok_or(MISSING)?;
                let mut all = document.collections().iter();
                let collection = all.find(|all| all.id == collection).ok_or(MISSING)?;
                let mut modes = collection.modes.iter();
                let mode = modes.find(|other| other.id == mode).ok_or(MISSING)?;
                Self::SetMode {
                    collection: collection.name.clone(),
                    mode: mode.name.clone(),
                }
            }
            Action::If { .. } => return Err("a condition"),
        })
    }

    fn read(&self, design: &Design) -> Result<Action, String> {
        let target = |id: &str| {
            let found = find(design, id);
            found.map(Some).map_err(|error| format!("target: {error}"))
        };
        Ok(match self {
            Self::Navigate {
                target: id,
                transition,
            } => Action::Navigate {
                target: target(id)?,
                transition: transition.read(),
            },
            Self::Back => Action::Back,
            Self::ScrollTo {
                target: id,
                transition,
            } => Action::ScrollTo {
                target: target(id)?,
                transition: transition.read(),
            },
            Self::OpenOverlay {
                target: id,
                place,
                dims,
                closes_outside,
                transition,
            } => Action::OpenOverlay {
                target: target(id)?,
                overlay: Overlay {
                    place: match place {
                        PlaceMode::Center => OverlayPlace::Center,
                        PlaceMode::Top => OverlayPlace::Top,
                        PlaceMode::Bottom => OverlayPlace::Bottom,
                        PlaceMode::Left => OverlayPlace::Left,
                        PlaceMode::Right => OverlayPlace::Right,
                        PlaceMode::Below => OverlayPlace::Below,
                    },
                    dims: *dims,
                    closes_outside: *closes_outside,
                },
                transition: transition.read(),
            },
            Self::SwapOverlay {
                target: id,
                transition,
            } => Action::SwapOverlay {
                target: target(id)?,
                transition: transition.read(),
            },
            Self::CloseOverlay => Action::CloseOverlay,
            Self::OpenLink { url } => {
                let url = web_link(url).ok_or("url: must start with https:// or http://")?;
                Action::OpenLink {
                    url: url.to_owned(),
                }
            }
            Self::ChangeTo {
                target: id,
                transition,
            } => Action::ChangeTo {
                target: target(id)?,
                transition: transition.read(),
            },
            Self::SetVariable { variable, to } => {
                let document = design.editor.document();
                let id = ids::read_variable(variable).filter(|id| document.variable(*id).is_some());
                let id = id.ok_or("variable: does not exist. Use list_variables.")?;
                let to = document.stored_formula(to);
                let result = document.new_value(id, &to, &Modes::new());
                result.map_err(|error| format!("to: {error}"))?;
                Action::SetVariable {
                    variable: Some(id),
                    to,
                }
            }
            Self::SetMode { collection, mode } => {
                let document = design.editor.document();
                Action::SetMode {
                    mode: Some(find_mode(document, collection, mode)?),
                }
            }
        })
    }
}

impl TransitionProps {
    fn of(transition: &Transition) -> Self {
        Self {
            kind: match transition.kind {
                TransitionKind::Instant => TransitionMode::Instant,
                TransitionKind::Dissolve => TransitionMode::Dissolve,
                TransitionKind::Move => TransitionMode::Move,
                TransitionKind::Push => TransitionMode::Push,
                TransitionKind::Slide => TransitionMode::Slide,
                TransitionKind::Smart => TransitionMode::Smart,
            },
            from: transition.kind.has_side().then_some(match transition.from {
                Side::Left => SideMode::Left,
                Side::Right => SideMode::Right,
                Side::Top => SideMode::Top,
                Side::Bottom => SideMode::Bottom,
            }),
            easing: match transition.easing {
                Easing::Linear => EasingProps::Linear,
                Easing::In => EasingProps::In,
                Easing::Out => EasingProps::Out,
                Easing::InOut => EasingProps::InOut,
                Easing::Curve(handles) => EasingProps::Curve(handles),
                Easing::Spring(bounce) => EasingProps::Spring(bounce),
            },
            duration: transition.duration,
        }
    }

    fn read(&self) -> Transition {
        Transition {
            kind: match self.kind {
                TransitionMode::Instant => TransitionKind::Instant,
                TransitionMode::Dissolve => TransitionKind::Dissolve,
                TransitionMode::Move => TransitionKind::Move,
                TransitionMode::Push => TransitionKind::Push,
                TransitionMode::Slide => TransitionKind::Slide,
                TransitionMode::Smart => TransitionKind::Smart,
            },
            from: match self.from {
                None => Transition::default().from,
                Some(SideMode::Left) => Side::Left,
                Some(SideMode::Right) => Side::Right,
                Some(SideMode::Top) => Side::Top,
                Some(SideMode::Bottom) => Side::Bottom,
            },
            easing: match self.easing {
                EasingProps::Linear => Easing::Linear,
                EasingProps::In => Easing::In,
                EasingProps::Out => Easing::Out,
                EasingProps::InOut => Easing::InOut,
                EasingProps::Curve(handles) => Easing::Curve(handles),
                EasingProps::Spring(bounce) => Easing::Spring(bounce),
            },
            duration: self.duration,
        }
    }
}

pub(crate) fn set_interactions(
    design: &mut Design,
    new: &SetInteractions,
    ids_only: bool,
) -> Result<Value, String> {
    let id = find(design, &new.id)?;
    let document = design.editor.document();
    let old = document.node(id).map_or(&[][..], |node| &node.interactions);
    if let Err(missing) = describe(document, old)
        && !new.interactions.is_empty()
    {
        return Err(format!(
            "interactions: this layer also has {}, and a new list would remove that. If you \
             want this, send an empty list first.",
            missing.join(", ")
        ));
    }
    let own_page = page_of_screen(document, id).ok_or("id: this layer is not on a screen")?;
    let mut interactions = vec![];
    for (number, props) in new.interactions.iter().enumerate() {
        let read = read(design, own_page, props);
        interactions.push(read.map_err(|error| format!("Interaction {}: {error}", number + 1))?);
    }
    let prop = Prop::Interactions(interactions);
    let wrong = |error| format!("duration, delay or easing: {error}");
    prop.check().map_err(wrong)?;
    check_instance(design, id, "interactions", &prop)?;
    let ops = vec![Op::Set { node: id, prop }];
    commit(design, ops, "Changed a prototype".to_owned(), &[id])?;
    if ids_only {
        return Ok(outcome_ids(design, &[id], 0));
    }
    layers(design, Some(&new.id), 0, 0, false)
}

fn read(design: &Design, page: PageId, props: &InteractionProps) -> Result<Interaction, String> {
    let trigger = match (props.trigger, &props.key, props.delay) {
        (TriggerMode::Key, Some(key), None) if is_key(key) => Trigger::Key(key.clone()),
        (TriggerMode::Key, _, None) => {
            return Err("key: needs a name such as Enter, Left, K or Ctrl+Shift+K".to_owned());
        }
        (TriggerMode::Delay, None, Some(delay)) => Trigger::Delay(delay),
        (TriggerMode::Delay, None, None) => return Err("delay: is missing".to_owned()),
        (_, Some(_), _) => return Err("key: is only for the trigger \"key\"".to_owned()),
        (_, _, Some(_)) => return Err("delay: is only for the trigger \"delay\"".to_owned()),
        (TriggerMode::Click, ..) => Trigger::Click,
        (TriggerMode::Drag, ..) => Trigger::Drag,
        (TriggerMode::Hover, ..) => Trigger::Hover,
        (TriggerMode::Press, ..) => Trigger::Press,
        (TriggerMode::MouseEnter, ..) => Trigger::MouseEnter,
        (TriggerMode::MouseLeave, ..) => Trigger::MouseLeave,
    };
    if props.actions.is_empty() {
        return Err("actions: needs at least one".to_owned());
    }
    let mut actions = vec![];
    for props in &props.actions {
        let action = props.read(design)?;
        if !design.editor.document().is_possible(page, &action) {
            let wanted = match action {
                Action::ScrollTo { .. } => "a layer on the same page",
                Action::ChangeTo { .. } => "a variant of a component",
                _ => "a screen, which is a frame directly on the same page",
            };
            return Err(format!("target: must be {wanted}"));
        }
        actions.push(action);
    }
    Ok(Interaction { trigger, actions })
}

/// The names that the app compares with. A wrong one would never do anything.
fn is_key(text: &str) -> bool {
    let mut key = text;
    for modifier in ["Ctrl+", "Shift+", "Alt+"] {
        key = key.strip_prefix(modifier).unwrap_or(key);
    }
    let names = [
        "Enter",
        "Escape",
        "Space",
        "Tab",
        "Backspace",
        "Delete",
        "Left",
        "Right",
        "Up",
        "Down",
        "Home",
        "End",
        "PageUp",
        "PageDown",
    ];
    let is_letter = |key: &str| {
        let is_plain = |letter: u8| letter.is_ascii_uppercase() || letter.is_ascii_digit();
        matches!(key.as_bytes(), [letter] if is_plain(*letter))
    };
    names.contains(&key) || is_letter(key)
}

/// The page whose screen contains this layer.
fn page_of_screen(document: &Document, id: NodeId) -> Option<PageId> {
    let screen = document.screen_of(id)?;
    let mut pages = document.pages().iter().map(|page| page.id);
    pages.find(|page| document.screens(*page).contains(&screen))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "schemars")]
pub(crate) struct SetFlow {
    /// The first screen: a frame that lies directly on a page.
    screen: String,
    /// Such as "Sign up". Without it, the prototype no longer starts here.
    name: Option<String>,
}

pub(crate) fn set_flow(design: &mut Design, new: &SetFlow) -> Result<Value, String> {
    let screen = find(design, &new.screen)?;
    let document = design.editor.document();
    let id =
        page_of_screen(document, screen).filter(|_| document.screen_of(screen) == Some(screen));
    let id = id.ok_or("screen: must be a frame that lies directly on a page")?;
    let mut flows = document.page(id).map_or(vec![], |page| page.flows.clone());
    let old = flows.iter().position(|flow| flow.start == screen);
    if let Some(name) = &new.name {
        check_name(name)?;
    }
    match (&new.name, old) {
        (Some(name), Some(old)) => flows[old].name = name.clone(),
        (Some(name), None) => flows.push(Flow {
            name: name.clone(),
            start: screen,
        }),
        (None, Some(old)) => _ = flows.remove(old),
        (None, None) => return Err(format!("screen: {} is no start", start(&new.screen))),
    }
    let prop = PageProp::Flows(flows);
    let text = "Changed where a prototype starts".to_owned();
    commit(
        design,
        vec![Op::SetPage { page: id, prop }],
        text,
        &[screen],
    )?;
    Ok(page(design, id))
}
