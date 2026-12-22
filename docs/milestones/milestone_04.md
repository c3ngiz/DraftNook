# Milestone 4: structure

**Status:** done, merged on 2026-12-23  
**Branch:** `m04-structure`  
**Based on:** [MVP.md](../../MVP.md), section 9, M4  
**Features:** CAN-3, CAN-6, SEL-1, LAY-1, LAY-3, LAY-4, LAY-5, LAY-8, LAY-9  
**Needs:** M3 merged

## Result

All checks passed before every commit. I tried the tools, the tree and the page list with simulated input and looked at the pictures.

**Speed** with 1,000 layers in a release build: 0.29 ms to build the scene (0.09 ms before this milestone) and 7.9 ms to draw it (7.7 ms before). Frames cost extra time only if something sticks out of them.

| Change from the plan | Reason |
|---|---|
| Clicking the background of a screen with content selects nothing | As in Figma: a selection box will start there. The name above the frame selects it |
| Extra commit `doc: add strokes, and opacity for fills` | Lines need strokes. Fills got their opacity now, before the file format exists |
| Pages are two commits: operations, then the list | Easier to read |
| The page color has an operation but no control yet | The color picker comes in M6 |
| A layer changes its parent only if the pointer moves into another frame | Moving a layer that sticks out of its frame must not take it out |

Known limit: undoing a change on another page does not switch to that page.

## Goal

Pages contain frames, frames contain layers. The layer tree and the canvas always show the same thing. All basic shapes exist.

**Not in this milestone:** groups (M8), auto layout (M12), constraints when resizing a frame (M17), sections (M18).

**Try at the end:** build nested frames and rearrange them in the layer tree.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `scene: draw frames and clip their content` | Nesting works |
| 2 | `editor: add the frame tool` | `F` draws a frame |
| 3 | `app: show frame names on the canvas` | Names above frames |
| 4 | `editor: select nested layers` | Click, double-click, Ctrl+click |
| 5 | `editor: move layers between frames` | Drag into and out of frames |
| 6 | `doc: add ellipses` | `O` |
| 7 | `doc: add lines and arrows` | `L` |
| 8 | `doc: add polygons and stars` | Shape menu in the toolbar |
| 9 | `app: add the layer tree` | Structure becomes visible |
| 10 | `app: reorder layers in the tree` | Drag and drop |
| 11 | `editor: rename, hide and lock layers` | `Ctrl+R`, `Ctrl+Shift+H`, `Ctrl+Shift+L` |
| 12 | `doc: add pages` | Page list |

### Commit 1: `scene: draw frames and clip their content`

Result: Nesting works

**Build:** `NodeKind::Frame { clip: bool }`. `build` walks through children and combines transforms. Items can carry a clip. The renderer uses a direct rectangle clip if possible and a tiny-skia `Mask` otherwise.

**Learn:** recursion through a tree. Each level multiplies its transform with that of its parent.

**Test:** reference images: rounded clipping, nested clipping, rotated frame.

### Commit 2: `editor: add the frame tool`

Result: `F` draws a frame

**Build:** `Tool::Frame`, and presets in the inspector while the tool is active: phone 390 x 844, tablet 768 x 1024, desktop 1440 x 1024. A click creates 100 x 100. New layers are created in the frame under the pointer.

**Test:** the parent of a layer drawn inside, outside and across a border.

### Commit 3: `app: show frame names on the canvas`

Result: Names above frames

**Build:** an overlay for top-level frames. Click selects, double-click renames. Long names are shortened to the frame's width.

**Choices:** names keep their size at every zoom level, so they are an overlay and not part of the scene.

### Commit 4: `editor: select nested layers`

Result: Click, double-click, Ctrl+click

**Build:** `pick(point, mode, current) -> Option<NodeId>`, following SEL-1. A click selects a layer directly inside a top-level frame. Enter selects the children, Shift+Enter the parent.

**Choices:** the rules are one pure function with a table of examples as the test. This behavior is easy to break and hard to notice.

**Test:** three levels of nesting with every mode.

### Commit 5: `editor: move layers between frames`

Result: Drag into and out of frames

**Build:** after a drag, the deepest visible frame under the pointer becomes the parent. The layer keeps its position on the screen, so its local transform is recalculated. The target frame is highlighted during the drag.

**Learn:** the inverse of a transform. New local transform = inverse of the new parent times the global transform.

**Test:** moving into a rotated frame does not change the global position. Undo restores the parent and the order.

### Commit 6: `doc: add ellipses`

Result: `O`

**Build:** `NodeKind::Ellipse { start, sweep, inner_radius }` with tool, hit testing and reference images. The arc values are editable in M6.

### Commit 7: `doc: add lines and arrows`

Result: `L`

**Build:** `NodeKind::Line { start_cap, end_cap }`. A line has a width and a height of 0, and is selectable within 4 screen pixels. Shift draws in steps of 45 degrees. Layers get a list `strokes`, with one centered stroke for now.

**Test:** selecting at different zoom levels.

### Commit 8: `doc: add polygons and stars`

Result: Shape menu in the toolbar

**Build:** `Polygon { points }` and `Star { points, inner_ratio }`, and a menu next to the rectangle tool.

**Test:** at least 3 points. Reference images.

### Commit 9: `app: add the layer tree`

Result: Structure becomes visible

**Build:** a tree with icons, collapsing, and selection in both directions. Selecting on the canvas opens the parents and scrolls to the row. Only visible rows are drawn. A field above filters by name.

**Choices:** collapsed state belongs to the interface, not to the document.

**Learn:** drawing only visible rows keeps long lists fast.

**Try:** 1,000 layers, scroll quickly.

### Commit 10: `app: reorder layers in the tree`

Result: Drag and drop

**Build:** dropping between rows or onto a frame, with a line or highlight as a marker. It creates `Op::Move`. Dropping onto its own child is refused.

**Test:** the calculation of parent and index from row and pointer height.

### Commit 11: `editor: rename, hide and lock layers`

Result: `Ctrl+R`, `Ctrl+Shift+H`, `Ctrl+Shift+L`

**Build:** `Node.visible` and `Node.locked` with icons in the tree. Hidden layers are left out of the scene. Locked layers are ignored on the canvas and stay selectable in the tree.

**Test:** hidden and locked also apply to children.

### Commit 12: `doc: add pages`

Result: Page list

**Build:** operations for inserting, removing, moving, renaming, duplicating and coloring a page. The last page cannot be deleted. View and selection are remembered per page while the app runs.

**Learn:** duplicating a tree needs a map from old to new IDs. The clipboard (M8) and components (M13) use the same function.

**Test:** the duplicate shares no ID with the original.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- Filling the full screen through a tiny-skia mask took about 18 ms instead of 11 ms in the advance test. Large masks are expensive, so plain rectangular clips avoid them.

Not tested: egui drag and drop inside a long tree.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Selection rules feel different from Figma | The table of examples in commit 4 is short. Compare it with your habits when you try it |
| Many rounded frames make rendering slow | Limit masks to the frame's area. Repeat the benchmark at the end of this milestone |

## Done when

- [x] All 12 commits exist, and the app runs at each one
- [x] A layer never jumps when it changes its parent
- [x] The tree and the canvas always show the same selection
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m04-structure` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why are names above frames not part of the scene?
2. What goes wrong if a duplicated page keeps the old node IDs?
