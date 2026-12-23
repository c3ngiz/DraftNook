# Milestone 14: variables and styles

**Status:** done, merged on 2026-12-23  
**Branch:** `m14-variables-and-styles`  
**Based on:** [MVP.md](../../MVP.md), section 9, M14  
**Features:** VAR-1, VAR-2, VAR-3, VAR-4, VAR-5, VAR-6, VAR-8, S-3  
**Needs:** M13 merged

## Result

Built as planned, in 9 commits. What differs from the plan or is worth knowing:

- Variables, bindings, styles and modes are resolved together with the instances, in `Document::resolved`. Layout and drawing do not know them.
- A style is shown to the inspector as if it were a selected layer (`Editor::layers_of_style`). So the controls for fills, fonts and effects exist only once.
- Changing a value by hand ends the connection to its variable or style. Deleting writes the current values into layers, other variables and styles, for each mode.
- Color styles are for fills only. Strokes use variables.
- The Marlow file is drawn by a program, `crates/draftnook-app/examples/marlow.rs`, with our own texts, colors and icons.

Limits:

- A text inside of an instance gets the font size of its component when a deleted variable had another size in the mode of the instance.
- Layers pasted into another file lose their variables, modes and styles, but keep their look (M29).
- The time for changing a variable was not measured with the example file.

Not tried in the real editor, only covered by tests: binding padding, gap, text and visibility from the inspector, and deleting a variable that is in use.

## Goal

Colors, sizes and texts come from named values. A complete screen changes from light to dark by switching one mode. After this milestone, DraftNook is usable for real work.

**Not in this milestone:** import and export of tokens (M29), variables in prototypes (M26).

**Try at the end:** switch a complete screen from light to dark.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add variables and collections` | Named values exist |
| 2 | `editor: bind colors to variables` | The first use |
| 3 | `editor: bind numbers, text and visibility` | Spacing and radii too |
| 4 | `app: add the variables screen` | S-3 |
| 5 | `scene: switch modes per frame` | Light and dark |
| 6 | `editor: add color styles` | Named fills |
| 7 | `editor: add text and effect styles` | Typography and shadows |
| 8 | `editor: delete variables and styles safely` | VAR-8 |
| 9 | `app: add the Marlow example` | Proof and test file |

### Commit 1: `doc: add variables and collections`

Result: Named values exist

**Build**

```rust
pub struct Collection { id, name, modes: Vec<Mode>, variables: Vec<VariableId> }
pub struct Variable { id, name, values: BTreeMap<ModeId, VariableValue> }
pub enum VariableValue {
    Color(Color), Number(f64), Text(String), Boolean(bool),
    Alias(VariableId),
}
```

- Operations for creating, changing, reordering and deleting.
- `resolve(variable, modes) -> Result<Value, ResolveError>` follows aliases. A loop is refused when it is created.

**Choices:** this is the same structure as in our own interface: primitives such as `violet/600`, and semantic names such as `surface/card` that point to them.

**Learn:** compare it with `tokens.rs` from M1. There, the compiler checks the names. Here, it happens while the program runs.

**Test:** alias over three levels, a loop, an alias to another type.

### Commit 2: `editor: bind colors to variables`

Result: The first use

**Build:** `Node.bindings: BTreeMap<BindTarget, VariableId>`. The resolve step replaces the values. The color picker gets a tab "Variables", and a bound color is shown as a chip with its name. Changing the color by hand removes the binding.

**Test:** the change of a variable shows in all bound layers.

### Commit 3: `editor: bind numbers, text and visibility`

Result: Spacing and radii too

**Build:** a small variable icon in number fields, text and visibility for width, height, gap, padding, radius, stroke width, opacity, font size, content and visible. Only variables of a suitable type are offered.

**Test:** each target once, in a table.

### Commit 4: `app: add the variables screen`

Result: S-3

**Build:** a table with one column per mode, groups from names with `/`, adding, renaming, dragging to reorder, and searching. Aliases are chips.

**Choices:** the screen replaces the canvas and is not a window, so undo and shortcuts continue to work.

**Test:** two variables with the same name in one group are refused.

### Commit 5: `scene: switch modes per frame`

Result: Light and dark

**Build:** `Node.modes: BTreeMap<CollectionId, ModeId>` for pages and frames. Children inherit it. The Appearance section offers "Auto" and all modes, as in the reference picture.

**Learn:** inheritance along the tree: the nearest setting upward wins.

**Test:** a dark frame inside a light one, and an instance inside a dark frame.

### Commit 6: `editor: add color styles`

Result: Named fills

**Build:** a style contains a complete list of fills, including gradients. Create, apply, edit, detach, with a list in the inspector when nothing is selected.

**Choices:** variables are single values, styles are combinations. A style can contain variables.

**Test:** changing a style that uses a variable.

### Commit 7: `editor: add text and effect styles`

Result: Typography and shadows

**Build:** a text style contains family, weight, size, line height, spacing. An effect style contains the list of effects.

**Test:** the text itself and its color do not belong to the text style.

### Commit 8: `editor: delete variables and styles safely`

Result: VAR-8

**Build:** before deleting, a list shows the uses with "Select layers". After confirming, the current values are written into the layers, and everything is one undo step. Unused styles appear in the Tools panel.

**Test:** deleting an alias target: the pointing variable receives the value for each mode.

### Commit 9: `app: add the Marlow example`

Result: Proof and test file

**Build:** a file with the four screens from the reference picture, built in DraftNook with components, auto layout and variables. It becomes a test file for loading and rendering.

**Choices:** it is drawn by us and not copied from Desigma's files.

**Try:** switch Home to dark.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. The model is our own code and uses the resolve step from M13.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| A change of one variable renders everything again | Expected. Measure with the example file |
| Too many concepts at once: variables, modes, styles | The order of the commits introduces one after the other, each usable alone |

## Done when

- [x] All 9 commits exist, and the app runs at each one
- [x] One switch changes a complete screen from light to dark
- [x] The Marlow example opens and looks like the reference
- [ ] **Checkpoint:** you have designed one of your own apps in DraftNook. Your list of problems is in `docs/checkpoint.md`, and the order of the milestones from M15 on has been reviewed
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m14-variables-and-styles` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. When do you use a variable and when a style?
2. Why does `surface/card` point to a primitive and not directly contain a color?
