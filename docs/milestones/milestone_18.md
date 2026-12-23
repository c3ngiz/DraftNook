# Milestone 18: transforms and precision

**Status:** done, merged on 2026-12-23  
**Branch:** `m18-transforms-and-precision`  
**Based on:** [MVP.md](../../MVP.md), section 9, M18  
**Features:** SEL-11, SEL-12, SEL-13, CAN-4, CAN-5, LAY-7, LAY-10  
**Needs:** M17 merged

## Result

**Built as planned:** turning by number and by hand, resizing turned layers, flipping, the scale tool, rulers with guides, the pixel grid, outline view, hidden interface, sections, selecting similar layers, and renaming several layers.

**Decisions along the way:**

- X and Y show the turned corner of a layer. Dragging turns in steps of 1°, with Shift 15°.
- A turned layer cannot fill its auto layout, because the size would depend on itself. It keeps its size.
- Scaling leaves the content of instances, variables and styles alone, and the panel names what kept its size.
- `Ctrl+.` also hides the interface, because the backslash needs AltGr on a German keyboard.
- A line from a ruler belongs to the frame directly on the page where it is dropped, or else to the page.
- A section never lies in a frame. A new one goes behind everything and takes in what it surrounds.

**Limits:** resizing a turned layer does not snap. Layers inside of an instance cannot be turned. Frames in a section have no ruler lines of their own.

**Benchmark** (`cargo run --release -p draftnook-render --example bench`), compared with `main` on the same day: the scene of 1,000 layers takes 0.66 ms (0.65 before), the picture 13.1 ms (13.4), 200 shadows 32.7 ms (32.9), the layout of 1,204 layers 6.7 ms (6.4).

## Goal

Layers can be rotated, flipped and scaled. Rulers, guides and the pixel grid allow exact work.

**Not in this milestone:** 3D transforms (not planned).

**Try at the end:** rotate a card inside a frame and resize it.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `editor: rotate by number` | Rotation field |
| 2 | `editor: rotate on the canvas` | Drag outside a corner |
| 3 | `editor: resize rotated layers` | The opposite corner stays fixed |
| 4 | `scene: rotate in groups and auto layout` | Nested rotation |
| 5 | `editor: flip layers` | `Shift+H`, `Shift+V` |
| 6 | `editor: add the scale tool` | `K` |
| 7 | `app: add rulers and guides` | `Shift+R` |
| 8 | `app: add the pixel grid and snapping to pixels` | From 800% |
| 9 | `app: add outline view and hide interface` | `Ctrl+Shift+3`, `Ctrl+\` |
| 10 | `doc: add sections` | `Shift+S` |
| 11 | `editor: select similar layers` | Same fill, stroke, style, component |
| 12 | `editor: rename several layers` | Patterns |

### Commit 1: `editor: rotate by number`

Result: Rotation field

**Build:** a field for the angle in the Position section. Rotation is around the center. X and Y show the corner of the rotated layer inside its parent. Checks hit testing, selection box, snapping and measuring with rotated layers.

**Learn:** the decision in M2 to store the rotation from the beginning pays off here.

**Test:** 0, 90, 45 and -30 degrees. Four times 90 degrees leads back to exactly the start.

### Commit 2: `editor: rotate on the canvas`

Result: Drag outside a corner

**Build:** the pointer changes just outside the corners. Shift steps by 15 degrees. The current angle is displayed. The selection box and the handles rotate with a single layer.

**Test:** the angle from start and pointer position, also across 180 degrees.

### Commit 3: `editor: resize rotated layers`

Result: The opposite corner stays fixed

**Build:** connects the calculation from M3 with rotated handles and mouse pointers. For several layers, the shared box stays straight.

**Test:** property test: for random angles and handles, the opposite corner moves by less than 0.001.

### Commit 4: `scene: rotate in groups and auto layout`

Result: Nested rotation

**Build:** rotating a group rotates all children around the common center. In auto layout, a rotated layer takes the space of its outer bounds.

**Test:** rotating a group and back changes nothing.

### Commit 5: `editor: flip layers`

Result: `Shift+H`, `Shift+V`

**Build:** flipping on both axes, for several layers around the common center. Text is mirrored, as in Figma.

**Test:** twice is the original, also together with rotation.

### Commit 6: `editor: add the scale tool`

Result: `K`

**Build:** scales size, positions, radii, strokes, effects, text sizes and gaps together. The inspector offers factors such as `0.5x`.

**Choices:** values bound to variables are not scaled, but listed.

**Test:** scaling by 2 and by 0.5 gives the start values.

### Commit 7: `app: add rulers and guides`

Result: `Shift+R`

**Build:** rulers at the top and on the left with the selected range. Dragging from a ruler creates a guide, saved per page or frame. Dragging it back removes it. Snapping uses guides.

**Test:** the distances between the ruler's numbers for all zoom levels.

### Commit 8: `app: add the pixel grid and snapping to pixels`

Result: From 800%

**Build:** a line grid at high zoom, and the option "Snap to pixel grid", which is on at the start.

**Test:** moving a layer from 10.4 leads to whole numbers.

### Commit 9: `app: add outline view and hide interface`

Result: `Ctrl+Shift+3`, `Ctrl+\`

**Build:** an outline view that draws only shapes, including hidden ones. The option to hide all panels, with an alternative shortcut for keyboards where `\` needs AltGr.

**Test:** the shortcut for the German keyboard.

### Commit 10: `doc: add sections`

Result: `Shift+S`

**Build:** `NodeKind::Section` with title and color, only directly on a page or in another section. It moves its content along.

**Test:** a section inside a frame is refused.

### Commit 11: `editor: select similar layers`

Result: Same fill, stroke, style, component

**Build:** commands in the menu that search the current page.

**Test:** layers inside instances are found too.

### Commit 12: `editor: rename several layers`

Result: Patterns

**Build:** a dialog with a preview: text, `{n}` for numbers, `{name}` for the old name, search and replace, start number and direction.

**Test:** ten layers in the order of the tree, one undo step.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. This is plain geometry with kurbo's `Affine`.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Small rounding errors add up after many rotations | Store angle and position, never a multiplied matrix. This has been so since M2 |

## Done when

- [x] All 12 commits exist, and the app runs at each one
- [x] Rotated layers can be selected, moved, resized, aligned and exported
- [x] The benchmark has not become slower by more than 10%
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m18-transforms-and-precision` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why do we save an angle and not the finished matrix?
