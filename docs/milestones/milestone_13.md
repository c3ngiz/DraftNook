# Milestone 13: components

**Status:** planned  
**Branch:** `m13-components`  
**Based on:** [MVP.md](../../MVP.md), section 9, M13  
**Features:** CMP-1, CMP-2, CMP-3, CMP-4, CMP-7, CMP-8  
**Needs:** M12 merged

## Goal

A button exists once and is used everywhere. Changing the component changes all copies, while their own texts and colors stay.

**Not in this milestone:** variants and properties (M16), components from other files (M29).

**Try at the end:** place ten buttons and change all of them at once.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `scene: identify layers by path` | Preparation without new behavior |
| 2 | `scene: resolve instances` | Instances are displayed |
| 3 | `editor: create components and instances` | `Ctrl+Alt+K` |
| 4 | `doc: refuse components inside themselves` | No endless loop |
| 5 | `editor: override text` | Each button with its own label |
| 6 | `editor: override appearance` | Fills, strokes, effects, visibility |
| 7 | `editor: nest and swap instances` | An icon in a button |
| 8 | `editor: reset, detach, go to component` | `Ctrl+Alt+B` |
| 9 | `app: add the assets panel` | Drag components onto the canvas |
| 10 | `editor: handle deleted components` | Instances survive |

### Commit 1: `scene: identify layers by path`

Result: Preparation without new behavior

**Build:** scene, layout, hit testing and selection use `NodePath` in place of `NodeId`. All paths still have exactly one entry.

```rust
/// Identifies a layer, also inside nested instances.
/// The last ID is the layer itself, the ones before are the instances around it.
pub struct NodePath(Vec<NodeId>);
```

**Choices:** a mechanical change gets its own commit, so the next one shows only the new idea.

**Learn:** the compiler lists every place that needs changing. This makes large refactorings in Rust safe.

**Test:** all existing tests pass unchanged in meaning, and all reference images stay the same.

### Commit 2: `scene: resolve instances`

Result: Instances are displayed

**Build**

- `NodeKind::Component` behaves like a frame. `NodeKind::Instance { component: NodeId, overrides: Vec<Override> }` has no children in the document.
- `scene/src/resolve.rs` runs before layout and expands each instance into resolved nodes, each with its `NodePath`.

**Choices:** nothing is copied into the document, so instances can never be out of date.

**Learn:** "derived data": store the rule, not the result.

**Test:** 100 instances of one component. Changing the component changes all of them in the scene.

### Commit 3: `editor: create components and instances`

Result: `Ctrl+Alt+K`

**Build:** a frame becomes a component and keeps its ID. Other selections are framed first. Copying a component creates an instance. Components and instances use the violet color and their own icons.

**Test:** creating is one undo step. Pasting an instance into the same file.

### Commit 4: `doc: refuse components inside themselves`

Result: No endless loop

**Build:** `apply` checks before inserting, moving and swapping whether a loop would arise, also through several components. When reading files, `validate` checks the same.

**Learn:** finding loops in a graph with a depth-first search.

**Test:** direct, through two components, and a damaged file.

### Commit 5: `editor: override text`

Result: Each button with its own label

**Build:** `Override { path: NodePath, prop: Prop }`. A double-click enters the instance, and editing text creates an override. An override equal to the original is removed.

**Test:** changing the component's text affects only instances without their own text.

### Commit 6: `editor: override appearance`

Result: Fills, strokes, effects, visibility

**Build:** the inspector works on layers inside instances. Structure and positions are locked there. Changed values have a marker.

**Test:** the override survives reordering and renaming inside the component.

### Commit 7: `editor: nest and swap instances`

Result: An icon in a button

**Build:** overrides through several levels: the outermost one wins. Swapping keeps overrides if the new component has a layer with the same name and kind at the same position.

**Choices:** names are used only at the moment of swapping. Stored overrides always use IDs.

**Test:** three levels, swapping back and forth.

### Commit 8: `editor: reset, detach, go to component`

Result: `Ctrl+Alt+B`

**Build:** reset single changes or all. Detaching turns the instance into normal layers that look the same. "Go to main component" also changes the page.

**Test:** the picture before and after detaching is identical.

### Commit 9: `app: add the assets panel`

Result: Drag components onto the canvas

**Build:** the Assets entry in the rail, a list with previews grouped by page, search, drag and drop. Names with `/` create groups.

**Test:** previews are renewed only when the component changes.

### Commit 10: `editor: handle deleted components`

Result: Instances survive

**Build:** a deleted component moves to a hidden area of the document, as long as instances use it. The inspector offers "Restore component". Without instances, it is removed when saving.

**Test:** delete, save, open, restore.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. The model is our own code. Commit 1 changes how layers are identified in the scene and touches the most places.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Changing to `NodePath` affects many places | Commit 1 does only this. If it exceeds 200 lines, split it by crate |
| Many instances make each change slow | Cache the resolved component as long as it did not change |
| Overrides point to layers that were deleted | They are ignored and listed under "Changed", where they can be removed |

## Done when

- [ ] All 10 commits exist, and the app runs at each one
- [ ] Ten buttons with different labels follow a color change of the component
- [ ] No sequence of actions creates a component that contains itself
- [ ] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits, tried the app and agreed to merge
- [ ] `m13-components` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does an override need a path and not just one ID?
2. What would be the disadvantage of copying layers into each instance?
