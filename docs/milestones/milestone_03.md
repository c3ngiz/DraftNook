# Milestone 3: draw, move, undo

**Status:** done, merged on 2026-12-23  
**Branch:** `m03-draw-move-undo`  
**Based on:** [MVP.md](../../MVP.md), section 9, M3  
**Features:** SEL-3, SEL-4, SEL-15, LAY-2, CMD-1  
**Needs:** M2 merged

## Result

All checks passed before every commit. I also drew, resized, nudged and dragged a rectangle in the real editor code and looked at the pictures.

**Speed:** one update while dragging takes 0.3 ms with 1,000 layers in a release build, at most 0.45 ms. That includes copying the document and building the scene, so the simple approach is fast enough.

| Change from the plan | Reason |
|---|---|
| `History::commit` has no name for the step | Nothing shows such a name yet |
| Shapes in the scene are general outlines (`BezPath`) | Drawing and clicking then work for every later shape without new code |
| Drawing, moving and resizing round to whole numbers | Edges between two pixels look blurred |
| Extra commit `docs: use the same line endings everywhere` | Git changed the line endings when switching branches |
| Letters go by what a key types, digits by its place | On a German keyboard, Z and Y have swapped places, and Shift+1 types "!" |

## Goal

You can draw rectangles, select, move, resize and delete them, and undo all of it. From here on, operations are the only way to change a document.

**Not in this milestone:** several selected layers (M8), snapping (M8), the inspector (M6), rotation (M18).

**Try at the end:** draw rectangles, move and resize them, undo everything.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: change documents through operations` | One door for all changes |
| 2 | `doc: add transactions and undo history` | Several changes, one step |
| 3 | `editor: add commands and shortcuts` | Undo works in the app |
| 4 | `editor: select by clicking` | A selected rectangle shows its outline |
| 5 | `editor: draw rectangles` | The first tool |
| 6 | `editor: move layers` | Drag and arrow keys |
| 7 | `editor: resize layers` | Eight handles |
| 8 | `editor: resize with Shift and Alt` | Keep proportions, resize from the center |
| 9 | `editor: delete layers` | Delete and Backspace |

### Commit 1: `doc: change documents through operations`

Result: One door for all changes

**Build** in `draftnook-doc/src/op.rs`:

```rust
pub enum Op {
    Insert { subtree: Subtree, parent: Parent, index: usize },
    Remove { node: NodeId },
    Move { node: NodeId, parent: Parent, index: usize },
    Set { node: NodeId, prop: Prop },
}

pub enum Prop {
    Name(String),
    Transform(Transform),
    Size(Size),
    Fills(Vec<Fill>),
    CornerRadii([f64; 4]),
}

impl Document {
    /// Applies the operation and returns the one that undoes it.
    pub fn apply(&mut self, op: Op) -> Result<Op, OpError>;
}
```

- Checks: the node and parent exist, the index is valid, no node moves into itself, and numbers are finite and sizes not negative.

**Choices:** `Set` replaces a whole property, for example all fills. That is simple, and the reverse is always the same operation with the old value.

**Learn:** enums with data are the heart of Rust design. `match` forces you to handle every case. `std::mem::replace` swaps a value and hands back the old one.

**Test:** for every operation, apply and reverse gives an equal document. Every invalid operation returns an error and leaves the document unchanged.

### Commit 2: `doc: add transactions and undo history`

Result: Several changes, one step

**Build:** `History` with `commit(document, name, ops)`, `undo` and `redo`. If an operation fails, the earlier ones are reversed. A new change clears redo.

**Learn:** two stacks are a complete undo system.

**Test:** 200 random operations, then undo all: the document equals the start. A fixed seed makes failures repeatable.

### Commit 3: `editor: add commands and shortcuts`

Result: Undo works in the app

**Build:** `command.rs` with `enum Command` and a table with name, shortcut and `is_enabled(&EditorState)`. `EditorState` holds document, history, view, tool and selection. The app reads the keys and calls `editor.run(command)`.

**Choices:** a table and one `match`, no plugin system for commands.

**Learn:** `EditorState` is the single owner of everything that is being edited.

**Test:** no shortcut is used twice.

### Commit 4: `editor: select by clicking`

Result: A selected rectangle shows its outline

**Build**

- `scene`: `hit_test(point) -> Option<NodeId>`, from front to back, with the exact shape and not just its bounding box.
- `editor`: `selection: Vec<NodeId>`, and it drops IDs that no longer exist.
- `app`: overlay with outline, 8 handles and size label in the selection color. `Shift+2` zooms to the selection.

**Choices:** the selection is a list from the start, although M3 selects only one layer.

**Learn:** to test a rotated shape, transform the point back instead of rotating the shape.

**Test:** overlapping, rotated and rounded shapes, and points just outside.

### Commit 5: `editor: draw rectangles`

Result: The first tool

**Build**

- `tool.rs`: `enum Tool { Move, Rectangle }` and the current `Gesture`: `None`, `Drawing { start }` and so on. Input arrives as `PointerDown`, `PointerMove`, `PointerUp` and `Cancel`.
- Shift draws a square, Alt draws from the center. A single click creates 100 x 100.
- Toolbar with Move and Rectangle, shortcuts `V` and `R`. After drawing, Move becomes active again.

**Choices:** the gesture is an enum, so impossible mixtures such as drawing while resizing cannot exist.

**Learn:** state machines with enums.

**Test:** draw in all four directions, cancel with Esc, one undo step.

### Commit 6: `editor: move layers`

Result: Drag and arrow keys

**Build:** a drag starts after 3 pixels, so a click does not move anything. Preview while dragging, one transaction on release, Esc restores. Shift locks the axis. Arrow keys move 1, with Shift 10.

**Choices:** the preview is a list of temporary operations applied to a copy for the scene. The real document changes only on release.

**Test:** the distance is right at 50% and 400% zoom.

**Try:** drag on the page with 1,000 layers in release mode, and write the time per update into this file.

### Commit 7: `editor: resize layers`

Result: Eight handles

**Build:** `resize(start: &Node, handle, pointer) -> (Transform, Size)`. The opposite side stays in place. Dragging past it mirrors the direction, and the size never becomes negative. The mouse pointer shows the direction.

**Choices:** the function works in the layer's own coordinates, so M18 can add rotation without a rewrite.

**Test:** all 8 handles, crossing over, and one rotated layer whose opposite corner must not move.

### Commit 8: `editor: resize with Shift and Alt`

Result: Keep proportions, resize from the center

**Build:** modifiers for `resize`. Pressing them during a drag takes effect immediately.

**Test:** both, alone and combined, for corner and side handles.

### Commit 9: `editor: delete layers`

Result: Delete and Backspace

**Build:** the command `Delete`. Undo restores the layer at the same place in the order.

**Test:** delete, undo, compare.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. The operation model is our own code and does not depend on uncertain library features. Commit 1 is where it proves itself, which is why its tests come first.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Copying the document for each preview is too slow | Measure in commit 6. Alternative: apply to the real document and reverse it on the next move |
| Undo and selection disagree | The selection drops missing IDs after every change |

## Done when

- [x] All 9 commits exist, and the app runs at each one
- [x] Random operations can be undone completely
- [x] Every gesture can be cancelled with Esc and creates exactly one undo step
- [x] The dragging time is written into this file
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m03-draw-move-undo` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. What is the reverse of `Remove`, and what information does it need?
2. Why does a drag not create an operation for every mouse movement?
