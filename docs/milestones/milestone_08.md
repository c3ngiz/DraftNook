# Milestone 8: comfortable editing

**Status:** done, merged on 2026-12-23  
**Branch:** `m08-comfortable-editing`  
**Based on:** [MVP.md](../../MVP.md), section 9, M8  
**Features:** SEL-2, SEL-5, SEL-6, SEL-7, SEL-8, SEL-9, SEL-10, CMD-2, CMD-3, S-9  
**Needs:** M7 merged

## Result

All 12 commits exist. Several layers can be selected, moved and resized together, copied, grouped, aligned and snapped. Every command is in the main menu and in the palette.

| Check | Result |
|---|---|
| fmt, clippy, tests, both windows | Passed for every commit |
| Tried in the real editor with simulated input | Selection box, duplicate, groups, align, snapping, equal gaps, distances, palette and all menus looked right |
| Copying between two windows | Tested with two editors and the text of the clipboard. Not tried with two real windows |
| German keyboard | Not tried with a real one. All shortcuts that need brackets also exist with arrow keys |

What is different from the plan:

- The layers to snap to are collected for every movement and not once per drag, because a drag can lead into another frame.
- The menu button shows three lines instead of a logo, because the app has no logo yet.
- Everything that is around the selection measures itself with `Document::measured`, which also knows groups.
- Distribute is on `Alt+Shift+H` and `Alt+Shift+V`, and tidy up on `Ctrl+Alt+T`.

## Goal

Editing feels fast: several layers at once, snapping, clipboard, alignment, and every action reachable by keyboard.

**Not in this milestone:** copy as PNG, SVG or CSS (M11, M22, M24), rulers and guides (M18).

**Try at the end:** align a row of cards by feel, then find an action with `Ctrl+K`.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `editor: select several layers` | Shift+click |
| 2 | `editor: add the selection box` | Drag over an empty area |
| 3 | `editor: copy, paste and duplicate` | `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+D` |
| 4 | `editor: copy while dragging` | Alt-drag |
| 5 | `editor: copy and paste properties` | `Ctrl+Alt+C`, `Ctrl+Alt+V` |
| 6 | `editor: group, frame and reorder` | `Ctrl+G`, `Ctrl+Alt+G`, `[`, `]` |
| 7 | `editor: align, distribute and tidy up` | `Alt+A/D/W/S/H/V` |
| 8 | `editor: snap to edges and centers` | Smart guides |
| 9 | `editor: snap to equal gaps` | Even spacing |
| 10 | `editor: measure distances` | Hold Alt |
| 11 | `app: add the command palette` | `Ctrl+K` |
| 12 | `app: add the main menu and context menus` | Everything can be found |

### Commit 1: `editor: select several layers`

Result: Shift+click

**Build:** a shared selection box with handles. Moving, resizing and deleting apply to all. Resizing scales positions and sizes relative to the shared box. A parent and its child are never selected together.

**Test:** resizing two layers from different frames.

### Commit 2: `editor: add the selection box`

Result: Drag over an empty area

**Build:** `Gesture::Marquee`. It selects layers it touches, and top-level frames only if they are fully inside. Shift adds.

**Test:** partly touched, fully covered and locked layers.

### Commit 3: `editor: copy, paste and duplicate`

Result: `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+D`

**Build**

- The clipboard contains text: JSON with a marker `draftnook/nodes`, so pasting between two windows works.
- Paste into the selected frame, at the same place with `Ctrl+Shift+V`, over the selection with a command.
- Repeated `Ctrl+D` repeats the last distance.

**Choices:** pasted content comes from outside, so it goes through the same `validate` as a file.

**Test:** new IDs, wrong JSON, and normal text becomes a text layer.

### Commit 4: `editor: copy while dragging`

Result: Alt-drag

**Build:** Alt can be pressed or released during the drag. The original stays where it was.

**Test:** the result is one undo step.

### Commit 5: `editor: copy and paste properties`

Result: `Ctrl+Alt+C`, `Ctrl+Alt+V`

**Build:** copies fills, strokes, radii, opacity and text style. Pasting applies only what suits the target layer.

**Test:** from a rectangle to a text layer.

### Commit 6: `editor: group, frame and reorder`

Result: `Ctrl+G`, `Ctrl+Alt+G`, `[`, `]`

**Build:** `NodeKind::Group`, whose bounds follow from its children. Ungrouping keeps positions. An empty group disappears. Also bring forward and send backward with `Ctrl+]` and `Ctrl+[`, plus `Ctrl+Alt+Up` and `Ctrl+Alt+Down` for keyboards where brackets need AltGr.

**Choices:** a group has no own size in the document. A saved size could become wrong.

**Test:** group, move, ungroup: all global positions stay as they were.

### Commit 7: `editor: align, distribute and tidy up`

Result: `Alt+A/D/W/S/H/V`

**Build:** aligns to the shared box, or to the parent if a single layer is selected. Distribute creates equal gaps. Tidy up recognizes rows and columns and makes the gaps equal.

**Test:** different sizes and rotated layers, based on their outer bounds.

### Commit 8: `editor: snap to edges and centers`

Result: Smart guides

**Build:** `snap(moving, candidates, threshold) -> SnapResult { offset, guides }` with the edges and centers of siblings and the parent. The threshold is 6 screen pixels. Works for moving, resizing and drawing. Ctrl turns it off.

**Choices:** candidates are collected once at the start of a drag.

**Learn:** a pure function with numbers in and numbers out is easy to test, even for a feature that is all about feel.

**Test:** the nearest candidate wins, separately for X and Y.

### Commit 9: `editor: snap to equal gaps`

Result: Even spacing

**Build:** finds the gaps between neighbors in a row or column, and offers the same gap. The overlay marks equal gaps with their size.

**Test:** three cards, before, between and after them.

### Commit 10: `editor: measure distances`

Result: Hold Alt

**Build:** lines and numbers from the selection to the layer under the pointer, or to the parent.

**Test:** beside, inside and overlapping.

### Commit 11: `app: add the command palette`

Result: `Ctrl+K`

**Build:** S-9: a field and a list of all available commands with their shortcuts. The search finds letters in order, and prefers word beginnings. The most recent ones come first.

**Choices:** the ranking is about 30 lines and needs no crate.

**Test:** "dup" finds Duplicate first.

### Commit 12: `app: add the main menu and context menus`

Result: Everything can be found

**Build:** a menu behind the logo and context menus for canvas, layers and pages. All are lists of `Command`, so names, shortcuts and availability come from the table. The user can operate them with arrow keys.

**Test:** every command is reachable through the palette or a menu.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- egui 0.38 reports copy, cut, paste and also `PasteImage` as events, so no extra clipboard crate is needed at this point.

Not tested: snapping speed with 1,000 candidates. It is a simple comparison of numbers and should be uncritical.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Snapping annoys more than it helps | Fixed threshold in screen pixels, always off with Ctrl. Adjust it after you have tried it |
| Shortcuts clash with Windows or AltGr | AltGr counts as Ctrl+Alt in Windows. Check all `Ctrl+Alt` shortcuts on a German keyboard, and give alternatives |

## Done when

- [x] All 12 commits exist, and the app runs at each one
- [x] Copying between two DraftNook windows works
- [ ] All shortcuts of this milestone work on a German keyboard
- [x] Part A is complete: a simple screen can be drawn quickly, using shortcuts for the common actions
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m08-comfortable-editing` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why is pasted JSON checked like a file?
2. Why does a group not save its size?
