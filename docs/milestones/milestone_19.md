# Milestone 19: pen

**Status:** done, merged on 2026-12-23  
**Branch:** `m19-pen`  
**Based on:** [MVP.md](../../MVP.md), section 9, M19  
**Features:** VEC-1, VEC-2, VEC-3  
**Needs:** M18 merged

## Result

Built as planned, with these differences:

- The type of a point is not stored. It follows from the two handles, so both can never
  disagree. Handles that differ by less than half a degree count as smooth, because imported
  icons are rounded.
- A click on the line adds a point, and dragging the line bends it.
- While a path is edited, the pen adds another line to the same layer.
- The smoothness of the pencil has three levels: the result may miss the line by 0.5, 2 or 6
  pixels on the screen.
- The pencil stays chosen after a line, because a drawing has many. The pen does not.

Measured: a circle of 500 trembling points becomes fewer than 20 curves, less than 1 px off.

Checked in the app: a dropped heart icon was edited, and a closed curve was drawn over a
picture. Not checked: a whole logo, and the pencil with a real hand.

## Goal

Icons and logos can be drawn and corrected directly in DraftNook.

**Not in this milestone:** boolean operations and outline stroke (M20).

**Try at the end:** trace a simple logo.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `editor: enter path editing` | Points become visible |
| 2 | `editor: draw corners with the pen` | `P` |
| 3 | `editor: draw curves with the pen` | Drag for handles |
| 4 | `editor: edit handles` | Shape curves |
| 5 | `editor: add, delete and convert points` | Fewer or more points |
| 6 | `editor: join and continue paths` | `Ctrl+J` |
| 7 | `editor: add the pencil` | `Shift+P` |

### Commit 1: `editor: enter path editing`

Result: Points become visible

**Build:** a double-click or Enter on a path opens the mode. `PathEdit { node, selected_points }` works with an editable form: a list of anchors with position, two handles and type (corner, smooth, symmetric). Points can be selected and moved, Esc leaves the mode.

**Choices:** `BezPath` remains the saved form. The editable form is created when opening and written back.

**Learn:** two forms of the same data for two purposes, with a conversion that loses nothing.

**Test:** converting back and forth for 50 Lucide icons gives the same path.

### Commit 2: `editor: draw corners with the pen`

Result: `P`

**Build:** each click adds an anchor, a preview line follows the pointer, a click on the start closes the path, Enter or Esc ends it open. Shift allows only steps of 45 degrees.

**Choices:** the entire path is one undo step after finishing. While drawing, `Ctrl+Z` removes the last point.

**Test:** open, closed and abandoned after one point.

### Commit 3: `editor: draw curves with the pen`

Result: Drag for handles

**Build:** dragging while clicking creates symmetric handles. Alt breaks them apart. Snapping to points and guides.

**Test:** the curve between two points with known handles.

### Commit 4: `editor: edit handles`

Result: Shape curves

**Build:** handles of selected points can be dragged, with rules by point type. The curve itself can be dragged too. Double-click switches between corner and smooth.

**Test:** moving a symmetric handle moves the other one in the opposite direction.

### Commit 5: `editor: add, delete and convert points`

Result: Fewer or more points

**Build:** a click on the path adds a point without changing its shape. Delete removes a point and connects its neighbors. The inspector shows position and type.

**Learn:** splitting a bezier curve exactly, following de Casteljau.

**Test:** the shape before and after adding a point is equal.

### Commit 6: `editor: join and continue paths`

Result: `Ctrl+J`

**Build:** the pen continues at an open end. Two ends can be joined. Several outlines in one layer.

**Test:** joining ends with different directions.

### Commit 7: `editor: add the pencil`

Result: `Shift+P`

**Build:** freehand drawing. When you release, kurbo's `simplify_bezpath` turns the points into few curves, with a setting for smoothness.

**Test:** 500 points of a circle become fewer than 20 curves that differ by less than 1 px.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- kurbo 0.13 contains `simplify_bezpath` and `fit_to_bezpath`.

Not tested: the quality of the smoothing with real mouse movements.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Too many modes confuse the input logic | Path editing is its own `Gesture` group with its own file and its own tests |

## Done when

- [x] All 7 commits exist, and the app runs at each one
- [x] A simple logo can be traced over an image
- [x] Imported SVG icons can be edited
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m19-pen` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. What does adding a point change, and what does it not change?
