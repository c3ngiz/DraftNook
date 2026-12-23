# Milestone 26: smart prototypes

**Status:** done, merged on 2026-12-23  
**Branch:** `m26-smart-prototypes`  
**Based on:** [MVP.md](../../MVP.md), section 9, M26  
**Features:** PRO-6, PRO-8, PRO-9  
**Needs:** M25 merged

## Result

All 6 commits exist, plus one for the example. Played in the app with Marlow: the switch, a counter that stops at five, and a dark mode for all other screens.

Different from the plan:

- Expressions came before variables, because setting a variable already needs them. They live in `draftnook-doc`, next to the variables.
- A saved formula contains the numbers of its variables, so that renaming a variable does not break it.
- The panel shows an error with its position when a field is left, and not after each key.
- An instance keeps its own interactions apart from those of its component, and both count.
- Smart Animate always draws the whole screen. In a debug build, that took 5 to 16 ms for a Marlow screen in its real size, so unchanged parts are not drawn separately.

Known limits:

- Actions of a list cannot be reordered, only added and removed.
- Setting a variable or a mode changes the screen at once, without a transition.
- A mode that a frame has chosen itself stays, also when the page gets another one.
- Pasting into another file removes actions that use variables, modes or conditions.
- In Smart Animate, a layer without a partner fades at its place and does not move with its frame.
- With the same variable name in two collections, a formula means the first one.

Not checked: Smart Animate between two screens in the app (seen as pictures of single steps), and hover states with a real mouse. Tests cover those.

## Goal

Prototypes react: toggles, counters, theme switches and flowing transitions.

**Not in this milestone:** a timeline with keyframes (not planned).

**Try at the end:** a working toggle and a counter.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `editor: change variants while playing` | A working toggle |
| 2 | `editor: add interactive components` | Hover and press states |
| 3 | `editor: set variables while playing` | A theme switch |
| 4 | `editor: add expressions` | `count + 1` |
| 5 | `editor: add conditions` | If, else if, else |
| 6 | `editor: add Smart Animate` | Flowing transitions |

### Commit 1: `editor: change variants while playing`

Result: A working toggle

**Build:** `Action::ChangeTo { variant }`. The player keeps a list "instance shows variant" beside the document.

**Test:** two instances of the same component switch independently.

### Commit 2: `editor: add interactive components`

Result: Hover and press states

**Build:** interactions defined in a component set apply to every instance. Hover and press return automatically. Instances can have their own actions in addition.

**Test:** hover, press, release outside.

### Commit 3: `editor: set variables while playing`

Result: A theme switch

**Build:** `Action::SetVariable` and `Action::SetMode`. The player has its own values, starting from those of the file. The resolve step from M14 uses them.

**Choices:** the same resolve step for the editor and the player. There is no second system.

**Test:** restarting brings back the original values.

### Commit 4: `editor: add expressions`

Result: `count + 1`

**Build:** `expression.rs`: numbers, texts, booleans, variables, `+ - * /`, comparisons, `and`, `or`, `not`, brackets. Errors are shown while typing with their position.

**Choices:** a small language of our own without loops and function calls, so it always ends and cannot reach anything outside. The number parser from M1 stays where it is, because `draftnook-ui` may not depend on our other crates and needs only arithmetic.

**Learn:** from text to a tree to a value: the principle of every programming language.

**Test:** precedence, wrong types, division by zero, unknown variables, limit of nesting.

### Commit 5: `editor: add conditions`

Result: If, else if, else

**Build:** `Action::If { branches, otherwise }` with a list of actions for each branch, and an editor in the panel. Several actions per trigger run in order.

**Test:** exactly one branch runs. Values set by one action are visible to the next.

### Commit 6: `editor: add Smart Animate`

Result: Flowing transitions

**Build:** layers with the same name and the same place in the tree are paired. Position, size, rotation, radii, opacity and colors are calculated between both. Layers without a partner fade in or out.

**Choices:** interpolation happens in the scene, after layout. Auto layout is therefore not calculated for every step.

**Test:** the beginning and end are identical to the screens. Two layers with the same name are paired in order.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Smart Animate must draw each step and exceeds the budget | Draw unchanged parts once as a picture and only animate the rest |
| The expression language keeps growing | Only what PRO-9 needs. Anything else requires a change of MVP.md first |

## Done when

- [x] All 6 commits exist, and the app runs at each one
- [x] A toggle, a counter with a limit, and a light and dark switch work in one prototype
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m26-smart-prototypes` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does our small language have no loops?
