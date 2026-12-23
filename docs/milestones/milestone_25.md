# Milestone 25: prototypes

**Status:** done, merged on 2026-12-23  
**Branch:** `m25-prototypes`  
**Based on:** [MVP.md](../../MVP.md), section 9, M25  
**Features:** PRO-1, PRO-2, PRO-3, PRO-4, PRO-5, PRO-7, PRO-10, S-4  
**Needs:** M24 merged

## Result

All 9 commits exist, in the planned order, plus one for the example. Seen in the app: the prototype tab, dragging, moving and deleting connections, and playing Marlow with a push, scrolling and a sheet that covers a darker screen. A real second window opens, draws and closes.

Different from the plan:

- An interaction has a list of actions, because milestone 26 needs several of them for one trigger.
- `Http` links are now allowed everywhere, also for notes and components. Before, only `https` was.
- Screens are drawn while the window waits, and not on a second thread. A finished picture is kept, so only new screens and scrolling cost time.
- A link is asked for in a bar at the bottom of the window and not in a dialog.

Known limits:

- "Fixed" and "sticky" work for layers directly inside of the frame that scrolls.
- A screen that scrolls by the wheel cannot be scrolled by dragging.
- A frame that was turned is shown turned in the player.
- Duplicating a page keeps connections between the screens on it, but not to screens inside a section.
- Pasting into another file cuts connections that lead to layers which were not copied.

Not checked: how smooth it is at 60 frames per second, an own easing curve in the app, opening a link in the browser, and hover, press, key and delay with a real mouse. Tests cover those triggers.

## Goal

Screens can be connected and played like a real app.

**Not in this milestone:** Smart Animate, variables, conditions and interactive components (M26).

**Try at the end:** click through your app like a user.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add interactions` | The model |
| 2 | `app: add the prototype tab` | Set up connections |
| 3 | `editor: draw connections` | Drag from layer to screen |
| 4 | `editor: play prototypes` | The player without a window |
| 5 | `app: add the present window` | S-4 |
| 6 | `editor: add overlays` | Menus and dialogs |
| 7 | `editor: add the other triggers and links` | Hover, press, key, delay |
| 8 | `editor: add transitions and easing` | Movement |
| 9 | `editor: scroll in prototypes` | Fixed and sticky layers |

### Commit 1: `doc: add interactions`

Result: The model

**Build**

```rust
pub struct Interaction { trigger: Trigger, action: Action }
pub enum Trigger { Click, Drag, Hover, Press, MouseEnter, MouseLeave, Key(KeyCombo), Delay(Millis) }
pub enum Action {
    Navigate { target: NodeId, transition: Transition },
    Back,
    ScrollTo { target: NodeId, transition: Transition },
    OpenLink { url: String },
    OpenOverlay { target: NodeId, overlay: Overlay, transition: Transition },
    SwapOverlay { target: NodeId, transition: Transition },
    CloseOverlay,
}
```

- `Page.flows` contains names and starting frames.

**Test:** deleting a target makes the action invalid, and it is shown as such. Undo makes it valid again.

### Commit 2: `app: add the prototype tab`

Result: Set up connections

**Build:** the tab in the inspector with flows, interactions and the choice of device. All settings are possible here without drawing a line.

**Test:** only frames on the same page can be chosen as targets.

### Commit 3: `editor: draw connections`

Result: Drag from layer to screen

**Build:** a handle on the selected layer, a curved line to the target, arrows for all connections of the selection. Dragging into empty space deletes a connection.

**Test:** the side at which a line starts and ends.

### Commit 4: `editor: play prototypes`

Result: The player without a window

**Build:** `player.rs` with `Player { screen, history, overlays, scroll, clock }`, `handle(event)` and `tick(dt)`. It returns what is to be drawn.

**Choices:** the player is a plain state machine. It reads a copy of the document and cannot change it.

**Learn:** if time comes in as a parameter, animations can be tested without waiting.

**Test:** click, navigate, back at the first screen.

### Commit 5: `app: add the present window`

Result: S-4

**Build:** its own window through an egui viewport, with device frame, fit options, restart, and hotspots that light up after a click beside them. `Ctrl+Alt+Enter` starts it.

**Test:** changes in the editor appear after a restart of the prototype.

### Commit 6: `editor: add overlays`

Result: Menus and dialogs

**Build:** position, dimmed background, closing by clicking outside, swapping, several on top of each other.

**Test:** "Back" closes overlays first.

### Commit 7: `editor: add the other triggers and links`

Result: Hover, press, key, delay

**Build:** all triggers of PRO-3. "Open link" shows the address and asks before opening the browser.

**Test:** a delay is cancelled when the screen changes. Only `http` and `https` links.

### Commit 8: `editor: add transitions and easing`

Result: Movement

**Build:** `Transition { kind, direction, easing, duration }` with instant, dissolve, move, push and slide. Easing as a curve or spring, with a small preview.

**Choices:** both screens are rendered once as pictures and moved. This is much faster than drawing them again for each step.

**Test:** the start and the end are exact. A spring always comes to rest.

### Commit 9: `editor: scroll in prototypes`

Result: Fixed and sticky layers

**Build:** scroll direction per frame, "fixed" and "sticky" per layer, scrolling to a layer.

**Test:** a header stays at the top, and scrolling stops at the end.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- egui 0.38 has `show_viewport_deferred` for additional windows.

Not tested: smooth playback at 60 frames per second in a second window.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Long pages as one picture need much memory | Render only the visible part plus a margin |

## Done when

- [x] All 9 commits exist, and the app runs at each one
- [x] A flow of four Marlow screens can be played, with a menu as an overlay
- [x] The design file is unchanged after playing
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m25-prototypes` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does the player receive the time instead of asking the clock?
