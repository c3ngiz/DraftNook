# Milestone 12: auto layout

**Status:** done, merged on 2026-12-23  
**Branch:** `m12-auto-layout`  
**Based on:** [MVP.md](../../MVP.md), section 9, M12  
**Features:** AUT-1, AUT-2, AUT-3, AUT-4, AUT-5  
**Needs:** M11 merged

## Result

Built as planned, with 13 commits instead of 8. New and changed choices:

- `laid_out` returns a second document with the calculated positions instead of a table of rectangles. Everything that shows or measures layers uses it without changes. The editor saves the first one.
- A layer that leaves an auto layout keeps the place where it was shown. This is the only moment when a calculated position is written into the document.
- `Shift+A` guesses direction, gap, padding and alignment from the current places.
- Inside of an auto layout, a drag goes past the neighbors and never into them. To put a layer into a neighbor, drag it in the layer tree.
- The layer tree lists an auto layout from first to last.
- Not built: a baseline for columns, and wrapping columns. Figma has neither.

**Time for the layout:** 3.2 ms for 1,204 layers in 28 screens (release build, `cargo run --release -p draftnook-render --example bench`). Calculating everything on each change is fast enough.

**Known differences to Figma:**

| Case | DraftNook, like flexbox | Figma |
|---|---|---|
| A hugging frame has only filling children | It counts as fixed. Choosing "Fill" for the last one changes the frame | The same change |
| Automatic gap with one child | The child is at the start | The child follows the alignment |
| Minimum larger than maximum | The minimum wins | Cannot be entered |
| Baseline with layers that are no text | Their bottom edge stands on the line | The same, but frames use their first text |
| Strokes | Take no space | Can take space, as a setting |
| Turned layers with "Fill" | Get only roughly the right size | The turned box fills the space |

The Home screen in `crates/draftnook-render/tests/reference/home_screen.png` uses auto layout only.

## Goal

Frames arrange their content by themselves. A button grows with its label. This is the feature that makes UI design fast.

**Not in this milestone:** grid and constraints (M17).

**Try at the end:** change a button label and watch the button grow.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `scene: lay out rows and columns` | Gap and padding work |
| 2 | `scene: align items` | Nine positions and automatic gap |
| 3 | `scene: hug and fixed sizes` | Frames shrink to their content |
| 4 | `scene: fill the available space` | Fill, minimum, maximum |
| 5 | `scene: wrap text inside auto layout` | Text knows its space |
| 6 | `app: add the auto layout section` | `Shift+A` |
| 7 | `editor: reorder inside auto layout` | An insertion line |
| 8 | `scene: wrap items and ignore auto layout` | The special cases |

### Commit 1: `scene: lay out rows and columns`

Result: Gap and padding work

**Build**

- `draftnook-doc`: `Frame.layout: Option<AutoLayout>` with `direction`, `gap: Gap`, `padding: [f64; 4]`, `align_main`, `align_cross`, `wrap`.
- `draftnook-scene/src/layout.rs`: builds a taffy tree from the document, calculates it and returns `LayoutResult { rects: HashMap<NodeId, Rect> }`. `build` uses it for positions.

**Choices:** calculated positions are not written into the document, as principle 4 demands. Nested frames are calculated in one taffy tree.

**Learn:** taffy uses the flexbox rules of CSS. Knowledge from here helps you on the web and the other way round.

**Test:** hand-calculated examples for row, column and nesting.

### Commit 2: `scene: align items`

Result: Nine positions and automatic gap

**Build:** alignment on both axes, and `Gap::Auto` as `SpaceBetween`. Baseline alignment for rows of text.

**Test:** all 9 combinations in a table. A single item with an automatic gap stays at the start.

### Commit 3: `scene: hug and fixed sizes`

Result: Frames shrink to their content

**Build:** `Node.sizing: [Sizing; 2]` with `Fixed`, `Hug` and `Fill`. A hugging frame gets its size from the layout. Everything that asks for a size uses the calculated one: selection, inspector, export.

**Choices:** hug is allowed only for auto layout frames and text.

**Learn:** a single function `size_of(node)` prevents half the program from using an outdated size.

**Test:** the button grows from 4 to 10 letters.

### Commit 4: `scene: fill the available space`

Result: Fill, minimum, maximum

**Build:** `Fill` becomes `flex_grow: 1` with `flex_basis: 0` and `min_size: 0`. Minimum and maximum per axis. If a hugging parent contains only filling children, the parent becomes fixed, as in Figma.

**Test:** two filling items share evenly, also with one maximum.

### Commit 5: `scene: wrap text inside auto layout`

Result: Text knows its space

**Build:** taffy asks for the size of text through a measuring function that calls `draftnook-text`. Results are cached by content and width.

**Learn:** width decides height, and the layout asks several times. This is why measuring must be fast.

**Test:** a paragraph with `Fill` width in a frame with `Hug` height.

### Commit 6: `app: add the auto layout section`

Result: `Shift+A`

**Build:** direction, gap, padding (two fields that expand to four), a 3 x 3 field for alignment, sizing dropdowns. `Shift+A` puts a selection into a new auto layout frame, and guesses direction and gap from the current positions. Removing it keeps the current positions.

**Test:** guessing for a row, a column and overlapping layers.

### Commit 7: `editor: reorder inside auto layout`

Result: An insertion line

**Build:** dragging shows a line and changes the order on release. Arrow keys move an item by one place. Dragging into another auto layout frame works too.

**Test:** the insertion index for rows, columns and nested frames.

### Commit 8: `scene: wrap items and ignore auto layout`

Result: The special cases

**Build:** wrapping with a separate row gap. `Node.absolute: bool` takes a layer out of the flow and keeps its own position, for example for a badge on a button.

**Test:** items that do not fit in one row, an absolute layer in a hugging frame has no influence on its size.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- In a taffy 0.17 test, a button with 16 px padding grew from 64 to 112 px when its label grew from 4 to 10 characters. The filling neighbor shrank from 314 to 266 px, and the total of 390 px stayed exact.
- Measuring text through a function works. Laying out 300 labels with cosmic-text took under 3 ms.

Not tested: baseline alignment and the time for deeply nested frames.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Differences between flexbox and Figma confuse you | Write each known difference into a table in this file while building |
| Layout is calculated for the whole page on every change | First measure with 1,000 layers. If needed, calculate only the affected top-level frame |

## Done when

- [x] All 8 commits exist, and the app runs at each one
- [x] The Marlow Home screen can be rebuilt with auto layout only
- [x] The time for layout with 1,000 layers is written into this file
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m12-auto-layout` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why is a hugging width not saved in the file?
2. Why does taffy ask for the size of a text more than once?
