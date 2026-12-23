# Milestone 27: boards

**Status:** done, merged on 2026-12-23  
**Branch:** `m27-boards`  
**Based on:** [MVP.md](../../MVP.md), section 9, M27  
**Features:** BRD-1, BRD-2, BRD-3, BRD-4, BRD-5, S-6  
**Needs:** M26 merged

## Result

All 10 planned commits exist, and two more: one keeps the Tab key inside a text on the canvas, and one tests a flow of ten shapes.

**Different from the plan**

- All layers for boards are one `NodeKind::Board(BoardLayer)`, so shared code needs only one case for them.
- A stamp is an ordinary path with the outline of an icon. It needs no kind of its own.
- All columns of a table have the same width.
- Code uses Consolas, which every Windows has.

**Checked in the app:** notes with Tab, long text in notes, shapes with text, connectors with labels that follow their shapes, marker, highlighter, eraser, stamps, tables and code with another language and another color.

**Not checked in the app:** the colors of a section, the switches for arrows, the menu "More tools", the export of a stamp, and creating a board from the library with a real file.

**Limits**

- A stamp can only be selected by its lines, not by the hole inside it.
- The label of a connector can lie on other lines, and other shapes are not avoided, as planned.
- Moving a connector with both ends on shapes changes nothing.
- Code is colored by simple rules. For example, `${…}` inside a JavaScript text has the color of the text, and regular expressions have no color.
- Bold, italic and size apply to all cells of a table.

## Goal

Ideas and user flows can be sketched on a whiteboard, in the same app and with the same file format.

**Not in this milestone:** timer, voting and working together (live collaboration is not planned).

**Try at the end:** sketch a user flow.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add board files` | S-6 |
| 2 | `editor: add sticky notes` | `S` |
| 3 | `editor: add shapes with text` | Diagram shapes |
| 4 | `editor: use sections on boards` | Order |
| 5 | `editor: add straight connectors` | Connect shapes |
| 6 | `editor: route connectors around shapes` | Right angles |
| 7 | `editor: add marker, highlighter and eraser` | Draw freely |
| 8 | `editor: add stamps` | Small signs |
| 9 | `editor: add tables` | Rows and columns |
| 10 | `editor: add code blocks` | Code with colors |

### Commit 1: `doc: add board files`

Result: S-6

**Build:** `DocumentKind::Board`, "New board" in the library, a dotted background, and its own toolbar and side panel. The available tools follow from the kind of document.

**Test:** a board cannot contain components or prototypes, and a design cannot contain stickies.

### Commit 2: `editor: add sticky notes`

Result: `S`

**Build:** `NodeKind::Sticky { color, text }`, square or wide. Text becomes smaller until it fits, and the note grows when the smallest size is reached. Tab creates the next one beside it.

**Test:** short, long and very long texts.

### Commit 3: `editor: add shapes with text`

Result: Diagram shapes

**Build:** rectangle, rounded rectangle, ellipse, diamond and triangle with centered text. Double-click writes.

**Test:** text stays inside the diamond.

### Commit 4: `editor: use sections on boards`

Result: Order

**Build:** the sections from M18 with colors. They take along notes that are inside them.

**Test:** dragging in and out.

### Commit 5: `editor: add straight connectors`

Result: Connect shapes

**Build:** `NodeKind::Connector { from: Anchor, to: Anchor, label, caps }`. An anchor is a node with a side, or a free point. Magnetic dots appear when you approach a shape. Connectors follow when shapes move.

**Choices:** the line is calculated in the scene, and only the anchors are saved.

**Test:** moving, deleting a shape (the end becomes a free point), copying two connected shapes.

### Commit 6: `editor: route connectors around shapes`

Result: Right angles

**Build:** a route with right angles that starts at the correct side and avoids both connected shapes. Rounded corners.

**Choices:** other shapes in between are not avoided. This keeps the calculation simple and predictable.

**Test:** all 16 combinations of sides, close together and overlapping.

### Commit 7: `editor: add marker, highlighter and eraser`

Result: Draw freely

**Build:** uses the pencil from M19 with its own widths. The highlighter multiplies its color. The eraser removes complete lines.

**Test:** one undo step per line.

### Commit 8: `editor: add stamps`

Result: Small signs

**Build:** a selection of Lucide icons as stamps with a color, placed by clicking.

**Test:** copying and exporting.

### Commit 9: `editor: add tables`

Result: Rows and columns

**Build:** `NodeKind::Table { columns, rows, cells }`, Tab to the next cell, adding, removing and moving rows and columns.

**Test:** the height of a row follows its longest text.

### Commit 10: `editor: add code blocks`

Result: Code with colors

**Build:** monospaced text with a choice of language. Keywords, strings, comments and numbers are recognized for a few languages by a simple scanner of our own.

**Choices:** a complete highlighting crate would be large for one small feature.

**Test:** unfinished strings and comments.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Boards make the core more complicated | Their node types are in their own files, with no special cases in shared code |
| You may not need boards | Decide after the checkpoint in M14. No other milestone depends on this one, except the pencil widths |

## Done when

- [x] All 10 commits exist, and the app runs at each one
- [x] A user flow with ten connected shapes stays connected when it is rearranged
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m27-boards` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does a connector save anchors and not its line?
