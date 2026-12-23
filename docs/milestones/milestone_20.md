# Milestone 20: shape operations

**Status:** done, merged on 2026-12-23  
**Branch:** `m20-shape-operations`  
**Based on:** [MVP.md](../../MVP.md), section 9, M20  
**Features:** VEC-4, VEC-5, VEC-6, APP-11, TXT-7  
**Needs:** M19 merged

## Result

Built as planned, with one more commit: SVG files bring their masks and clip paths with them, which milestone 9 had left for later.

- The paint bucket works on one path with several outlines. A line between two areas belongs to both of them, so it is drawn twice, which is only visible if it is transparent. A line that crosses itself counts as one area.
- "Convert text to paths" gives emoji one path per color.
- A mask that has nothing in front of it stays a normal layer.

Known limits: the box of a boolean group and of a mask group surrounds all of their layers, also what is cut away. Strokes of the parts do not count for a boolean group. Dashes on a curve may end a little differently after "Outline strokes".

## Goal

Shapes can be combined, cut out, flattened and used as masks.

**Not in this milestone:** branching vector networks (not planned).

**Try at the end:** build an icon from circles and rectangles.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `vector: choose the boolean crate` | A decision with evidence |
| 2 | `doc: add boolean groups` | Union, subtract, intersect, exclude |
| 3 | `editor: flatten layers` | `Ctrl+E` |
| 4 | `editor: simplify paths` | Fewer points |
| 5 | `editor: outline strokes` | `Ctrl+Alt+O` |
| 6 | `editor: convert text to paths` | Text as a shape |
| 7 | `editor: add the paint bucket` | Fill closed areas |
| 8 | `scene: add masks` | Show only a part |

### Commit 1: `vector: choose the boolean crate`

Result: A decision with evidence

**Build:** an example `boolean_compare.rs` tests `linesweeper` with 60 pairs of real icon shapes: correct area, number of curves, time, errors. Cases: touching edges, equal shapes, self-overlapping paths. The result goes into this file.

**Choices:** `linesweeper` is the favorite, because it keeps curves. `i_overlay` works with straight lines only and is the fallback. Only the chosen crate becomes a dependency.

**Test:** the area of the result is compared with counted pixels of the rendered shapes.

**Measured** with `cargo run --release -p draftnook-vector --example boolean_compare`: 60 pairs of
Lucide icons and 12 special cases, such as touching edges, equal shapes and a star that crosses
itself, each with all four operations. For each result, 22,500 points were checked to be on the
right side. The curves were cut into lines with 0.01 px accuracy for `i_overlay`.

| | `linesweeper` 0.5 | `i_overlay` 9.4 |
|---|---|---|
| Failed of 288 results | 0 | 0 |
| Points on the wrong side, at most | 0% | 0.32% |
| Curves or lines per icon, on average | 153 | 280 |
| Time per pair of icons, on average | 0.84 ms | 0.13 ms |
| Longest time | 1.51 ms | 0.29 ms |

**Decision:** `linesweeper`. It is slower, but fast enough, because a result is only calculated
again when a part changes. Its curves stay curves, so they can be edited afterwards.

### Commit 2: `doc: add boolean groups`

Result: Union, subtract, intersect, exclude

**Build:** `NodeKind::Boolean { operation }` with normal children. The scene calculates the result and keeps it until a child changes. Children remain movable. Commands and a menu in the toolbar.

**Choices:** open paths are closed for the calculation, and text is used as paths. If a calculation fails, the parts are shown unchanged with a warning.

**Test:** the four operations as reference images, nested groups.

### Commit 3: `editor: flatten layers`

Result: `Ctrl+E`

**Build:** turns a boolean group, a shape or several shapes into one path.

**Test:** the picture before and after is the same.

### Commit 4: `editor: simplify paths`

Result: Fewer points

**Build:** a command with a tolerance and a preview of the number of points, based on kurbo.

**Test:** the difference stays below the tolerance.

### Commit 5: `editor: outline strokes`

Result: `Ctrl+Alt+O`

**Build:** kurbo's `stroke` turns a line into an area, including dashes, caps, joins and the position of the stroke.

**Test:** the picture before and after differs only at the anti-aliased edges.

### Commit 6: `editor: convert text to paths`

Result: Text as a shape

**Build:** the outlines from M7 become one path per letter in a group.

**Test:** "Größe" has holes in the right places.

### Commit 7: `editor: add the paint bucket`

Result: Fill closed areas

**Build:** inside a path with several outlines, a click fills or clears one enclosed area. Areas are calculated by the chosen boolean crate.

**Choices:** the result becomes separate outlines with their own fills in a group. This is simpler than Figma's networks and covers icon work.

**Test:** two overlapping circles have three areas.

### Commit 8: `scene: add masks`

Result: Show only a part

**Build:** `Node.mask: Option<MaskMode>` with alpha, outline and brightness. A mask applies to the following siblings in the same parent. The layer tree shows the relation. Outline masks use a clip, the others a rendered picture.

**Test:** reference images for all three, a mask inside a mask.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- `linesweeper` 0.5 combined two circles in all four operations in at most 0.22 ms. The areas differed by less than 0.01% from the exact values, and the results had 4 to 14 curves.
- `i_overlay` 9.4 returned 96 straight points for the union of the same circles.

`linesweeper` calls itself an early beta. This is why commit 1 tests difficult cases.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| The boolean crate fails with special shapes | Show the parts, keep the document, collect the case as a test |
| The paint bucket requires more than expected | No other feature depends on it, so it can move to a later milestone |

## Done when

- [x] All 8 commits exist, and the app runs at each one
- [x] An icon made of circles and rectangles stays editable and exports as one shape
- [x] The comparison of the crates is written into this file
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m20-shape-operations` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why is the result of a boolean group not saved?
