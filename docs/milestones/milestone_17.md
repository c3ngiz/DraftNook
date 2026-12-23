# Milestone 17: responsive layout

**Status:** done, merged on 2026-12-23  
**Branch:** `m17-responsive-layout`  
**Based on:** [MVP.md](../../MVP.md), section 9, M17  
**Features:** AUT-6, AUT-7, AUT-8  
**Needs:** M16 merged

## Result

Built as planned, in 5 commits and one for the example. What is different:

- `Node.constraints` is a pair of `Constraint`, one for each axis, instead of a struct.
- A group has no constraints of its own. Its layers follow the frame around it.
- Resizing a frame saves the new positions. Instances, filled frames and sizes from variables calculate them.
- Layers in a turned group do not follow, and a turned layer moves without changing its size.
- Guide columns with a fixed width start at the margin.
- Tracks can also be typed in the inspector, such as `120 1fr auto`.
- Dragging a layer inside a grid gives it a fixed cell. "Next free cell" removes it again. A copy always gets the next free cell.
- Dragging below the last row can leave an empty row.

Checked in the app: constraints, layout guides, dragging into a cell, the size of columns, and the welcome screen of the example at 765 px. Not checked in the app: layout guide styles, and the span handles of a layer that fills its cells (both have tests).

## Goal

Screens adapt to other sizes: constraints in normal frames, layout guides, and grid.

**Not in this milestone:** automatic breakpoints.

**Try at the end:** resize a phone screen to a tablet.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `scene: apply constraints` | Layers follow their frame |
| 2 | `editor: add layout guides` | Columns, rows, grid |
| 3 | `scene: lay out grids` | Rows and columns |
| 4 | `editor: place and span grid items` | Items over several cells |
| 5 | `editor: edit grid tracks on the canvas` | Change columns directly |

### Commit 1: `scene: apply constraints`

Result: Layers follow their frame

**Build:** `Constraints { horizontal, vertical }` with start, end, both, center and scale. Resizing a frame changes its children in the same operation. Instances with another size than the component calculate it in the resolve step. The inspector gets a small picture for choosing.

**Choices:** for normal frames the new positions are saved, as they are the user's design. For instances they are derived.

**Learn:** the difference between "the user decided this" and "this follows from something".

**Test:** all five values per axis, shrinking to 0 and enlarging again in one drag.

### Commit 2: `editor: add layout guides`

Result: Columns, rows, grid

**Build:** `Frame.guides` with number, width, margin and gap, or a grid size. Drawn as an overlay, `Shift+G` toggles them. Snapping uses their edges. Guides can be saved as a style.

**Test:** 4 columns on 390 px with a margin of 16 and a gap of 12 have the calculated width.

### Commit 3: `scene: lay out grids`

Result: Rows and columns

**Build:** `AutoLayout` gets the mode `Grid { columns, rows, column_gap, row_gap }` with fixed, flexible and content-based tracks. Children fill free cells in order. Calculated by taffy's grid.

**Test:** hand-calculated examples with fixed and flexible tracks.

### Commit 4: `editor: place and span grid items`

Result: Items over several cells

**Build:** `Node.grid: GridPlacement { column, row, column_span, row_span }`. Dragging on the canvas moves an item to another cell, handles change the span.

**Test:** overlapping, and a span beyond the edge adds rows but no columns.

### Commit 5: `editor: edit grid tracks on the canvas`

Result: Change columns directly

**Build:** handles at the edge for the size of tracks, buttons for adding and removing. Removing a column moves its items.

**Test:** undo after removing a column with items.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- taffy 0.17 contains grid with templates, automatic rows and spans in its `Style`.

Not tested: a grid inside a hugging frame.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Constraints and auto layout are confused | The inspector shows only the one that has an effect |

## Done when

- [x] All 5 commits exist, and the app runs at each one
- [x] A phone screen can be enlarged to a tablet without layers in wrong places
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m17-responsive-layout` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why are positions saved for frames and calculated for instances?
