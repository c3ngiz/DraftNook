# Milestone 1: the interface shell

**Status:** done, merged on 2026-12-22  
**Branch:** `m01-interface-shell`  
**Based on:** [MVP.md](../../MVP.md), section 9, M1  
**Features:** S-2, S-13  
**Needs:** M0 merged

## Goal

The app shows its real layout: rail, left panel, canvas area, inspector and toolbar. A widget gallery shows every basic control in every state. This is the first design system you will study.

**Not in this milestone:** panels with real content (they stay empty until their feature exists), menus and dialogs (M8), color picker (M6), tree rows (M4), sliders and toasts (added with the first feature that needs them).

**Try at the end:** open the gallery and use every widget with mouse and keyboard.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `ui: add color and size tokens` | The app has DraftNook's colors |
| 2 | `ui: add the Inter font and Lucide icons` | Text and icons look like DraftNook |
| 3 | `app: add the widget gallery` | `cargo run -- --gallery` opens an empty gallery |
| 4 | `ui: add buttons and tooltips` | First real widgets |
| 5 | `ui: add the text field` | Text can be entered |
| 6 | `ui: add math for number fields` | `390/2` becomes 195 |
| 7 | `ui: add the number field` | The most used control of the inspector |
| 8 | `ui: add dropdown and segmented control` | Choose one of several values |
| 9 | `ui: add checkbox, toggle and tabs` | The basic set is complete |
| 10 | `app: add the editor layout` | The window looks like the editor |

### Commit 1: `ui: add color and size tokens`

Result: The app has DraftNook's colors

**Build**

- `draftnook-ui/src/tokens.rs`: private primitive colors, and a public `Theme` with one field per semantic token from MVP.md section 5.1. Constants for spacing, radius and control height.
- `draftnook-ui/src/lib.rs`: `apply(ctx: &egui::Context, theme: &Theme)` copies the tokens into egui's style.
- `draftnook-app`: depends on `draftnook-ui` and calls `apply` at start.

```rust
mod primitive {
    use egui::Color32;
    pub const GRAPHITE_900: Color32 = Color32::from_rgb(0x1B, 0x1A, 0x18);
    pub const AMBER_400: Color32 = Color32::from_rgb(0xF2, 0xA3, 0x3A);
    // ... one constant per raw value
}

/// Colors by purpose. Widgets use these, never a raw color.
pub struct Theme {
    pub surface_app: Color32,
    pub accent: Color32,
    // ... one field per semantic token
}

pub const DARK: Theme = Theme {
    surface_app: primitive::GRAPHITE_900,
    accent: primitive::AMBER_400,
    // ...
};
```

**Choices:** the primitive module is private, so the compiler stops widgets from using raw colors. There is no theme switch until a second theme exists.

**Learn:** modules and `pub` decide what other code may see. `const` values are fixed when compiling.

**Test:** a contrast test calculates the ratios listed in MVP.md section 5.1 and fails if text drops below 4.5:1.

**Try:** `cargo run`. The empty window is now warm dark gray.

### Commit 2: `ui: add the Inter font and Lucide icons`

Result: Text and icons look like DraftNook

**Build**

- `draftnook-ui/assets/InterVariable.ttf` and its license, from the official Inter 4.1 release.
- Dependency `lucide-icons`, which contains the icon font.
- `fonts.rs`: registers both fonts, with text styles for the sizes 11, 12, 13 and 16.
- `icon(icon: Icon, size: f32) -> RichText`.

**Choices:** icons as a font need no image files and stay sharp at every scale. The font is built into the program, so nothing can be missing.

**Learn:** `include_bytes!` puts a file into the program while compiling.

**Try:** `cargo run` shows a sample line with text and three icons. It is removed in the next commit.

### Commit 3: `app: add the widget gallery`

Result: `cargo run -- --gallery` opens an empty gallery

**Build**

- `draftnook-app/src/gallery.rs`: a second small app with a scrollable list of titled sections.
- `main.rs`: looks for `--gallery` in `std::env::args()`.

**Choices:** one flag does not justify an argument parsing crate.

**Learn:** programs with different `App` types can share one binary.

**Try:** start the app with and without the flag.

### Commit 4: `ui: add buttons and tooltips`

Result: First real widgets

**Build**

- `button.rs`: `button(ui, theme, label, ButtonKind) -> Response` with the kinds primary, secondary and danger.
- `icon_button(ui, theme, icon, name, shortcut, selected) -> Response`. Name and shortcut form the tooltip, and the name is given to screen readers.
- A gallery section with all states.

**Choices:** plain functions, not a widget trait. `name` is required, so an icon button without a name cannot be written.

**Learn:** a `Response` tells the caller what happened: clicked, hovered or focused. Enums make invalid kinds impossible.

**Try:** walk through the gallery with Tab and press buttons with Space and Enter.

### Commit 5: `ui: add the text field`

Result: Text can be entered

**Build:** `text_field(ui, theme, &mut String, error: Option<&str>) -> FieldResult`, where `FieldResult` is `Unchanged`, `Committed` or `Cancelled`. Enter or leaving the field commits, Esc restores.

**Choices:** the field reports a commit only once. Later this makes exactly one undo step.

**Learn:** `&mut String` lends the text to the field, and the caller keeps owning it.

**Test:** the rules for commit and cancel, separated from drawing.

**Try:** type, press Esc, and see the old value return.

### Commit 6: `ui: add math for number fields`

Result: `390/2` becomes 195

**Build:** `expression.rs` with `evaluate(input: &str) -> Result<f64, ExpressionError>` for `+ - * /`, brackets, decimal point and decimal comma.

**Choices:** about 80 lines of our own are smaller than a dependency, and a parser is a very good Rust exercise to read.

**Learn:** a recursive parser, `Result` and the `?` operator, `match` on characters.

**Test:** precedence, brackets, `1,5`, empty input, unknown characters, division by zero, very deep nesting.

**Try:** `cargo test -p draftnook-ui`.

### Commit 7: `ui: add the number field`

Result: The most used control of the inspector

**Build:** `number_field(ui, theme, label, &mut f64, range, unit) -> NumberResult`. Dragging the label changes the value, arrow keys step 1 and Shift+arrow 10. `NumberResult` separates `Changing` (during a drag) from `Committed`.

**Choices:** this distinction lets the canvas preview live while undo gets one step.

**Learn:** state that lives between frames is stored in egui memory under an `Id`.

**Test:** rounding, limits and step sizes.

**Try:** drag a label, type `100*1,5`, press Esc.

### Commit 8: `ui: add dropdown and segmented control`

Result: Choose one of several values

**Build:** both take `&mut T` where `T: PartialEq + Copy`, plus the options with their names. The gallery shows default, hover, focused, disabled and mixed.

**Learn:** generics with trait bounds. One dropdown works for every enum.

**Try:** open the dropdown and choose with the arrow keys and Enter.

### Commit 9: `ui: add checkbox, toggle and tabs`

Result: The basic set is complete

**Build:** one file per widget. Checkbox and toggle take `&mut bool` and can show "mixed". Tabs use the same generic pattern as the segmented control.

**Try:** operate the entire gallery with the keyboard only.

### Commit 10: `app: add the editor layout`

Result: The window looks like the editor

**Build**

- `draftnook-app/src/editor_view.rs` with egui panels: rail (56 wide), left panel (240, resizable), inspector (240, resizable), canvas in the center.
- The toolbar is a rounded frame floating at the bottom of the canvas, and it is empty.
- The canvas shows the empty state hint from S-2.

**Choices:** no buttons without a function, as principle 1 demands. The rail shows only "File".

**Learn:** in egui the order of the panels matters: the outer ones come first, the central one last.

**Try:** resize the panels, and make the window as small as allowed.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- egui 0.38 has `Panel::left(..).default_size(..).resizable(..).show(ui, ..)`. Older examples use `SidePanel`.
- A test window displayed Lucide icons from the crate's font.
- The Inter 4.1 release exists. Its download is 33 MB, of which we keep only the variable font.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Result

- All checks passed before every commit, and both windows opened and closed without an error. There are 24 tests, and they press keys and click without a window.
- Inter's weights 400 and 600 both work from the one variable font file.
- With the keyboard, 27 controls of the gallery can be reached, each with a visible focus ring.
- At the smallest window size, with both panels at their widest, the canvas is still 264 wide.
- The release build works. The program is 17 MB.

What differs from the plan:

| Change | Reason |
|---|---|
| Text field, number field and dropdown need a name | Screen readers would otherwise say only "text field" |
| Checkbox, toggle, dropdown and segmented control take an `Option` | `None` means mixed, so the type covers it. This became an extra commit |
| `border.strong` is `#7E7A73` and `accent.hover` is new | The old border was just below 3:1 on a field, and buttons need a hover color |
| "File" shows or hides the left panel | A button without a function is not allowed |
| An extra commit scrolls to the focused control | egui does not, so the focus could move out of view |
| Six commits have more than 200 lines of Rust | Each is one or two widgets with their tests. Splitting them would separate code from its test |

Not done: text and number fields cannot show "Mixed" yet. That comes with editing several layers in M6. No screen reader was tried, only the names and roles are set.

## Risks

| Risk | Response |
|---|---|
| egui widgets look slightly different from our tokens | Draw our own widgets with the painter where styling is not enough |
| The gallery is forgotten later | "New widgets appear in the gallery" is part of every definition of done |

## Done when

- [x] All 10 commits exist, plus two extra ones, and the app runs at each one
- [x] Every widget works with mouse and keyboard and has a visible focus ring
- [x] No file outside `tokens.rs` contains a raw color value
- [x] MVP.md section 11 is fulfilled as far as it applies: the gallery is complete and MVP.md matches the result. There are no files or commands yet
- [x] You have read the commits, tried the app and agreed to merge
- [x] `m01-interface-shell` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does `Theme` have a field `accent` and not `amber`?
2. What would be missing if a drag reported only `Committed`?
