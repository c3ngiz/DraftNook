# Milestone 2: rectangles on a canvas

**Status:** done, merged on 2026-12-23  
**Branch:** `m02-rectangles-on-a-canvas`  
**Based on:** [MVP.md](../../MVP.md), section 9, M2  
**Features:** CAN-1, CAN-2  
**Needs:** M1 merged

## Goal

The app draws a sample page with rectangles through the complete path from MVP.md section 3.1: document, scene, pixels, screen. You can pan and zoom smoothly.

**Not in this milestone:** changing anything (M3), frames and nesting (M4), saving (M5).

**Try at the end:** pan and zoom around a sample page.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add document, page and rectangle` | The first piece of the document model |
| 2 | `scene: turn a document into a flat list` | Positions are final |
| 3 | `render: draw a scene with tiny-skia` | The first picture |
| 4 | `app: show the page on the canvas` | Rectangles in the window |
| 5 | `editor: pan the canvas` | Moving around |
| 6 | `editor: zoom at the pointer` | The point under the pointer stays in place |
| 7 | `editor: add zoom commands` | 100%, fit all and the zoom menu |
| 8 | `render: add a benchmark` | Speed is a number |
| 9 | `app: keep panning smooth` | Panning stays under budget |

### Commit 1: `doc: add document, page and rectangle`

Result: The first piece of the document model

**Build** in `draftnook-doc` (dependency `kurbo`):

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(u64);

pub struct Document {
    pages: Vec<Page>,
    nodes: BTreeMap<NodeId, Node>,
    next_id: u64,
}

pub struct Node {
    pub id: NodeId,
    pub name: String,
    pub parent: Parent,          // Page(PageId) or Node(NodeId)
    pub children: Vec<NodeId>,
    pub transform: Transform,    // position, rotation, flip
    pub size: Size,
    pub fills: Vec<Fill>,
    pub kind: NodeKind,          // only Rectangle for now
}
```

- `Transform::to_affine(size)` rotates around the center of the layer.
- `Color` holds red, green, blue and alpha as `f32`.
- `sample::cards(count)` builds test pages for the app, tests and the benchmark.

**Choices:** a `BTreeMap` keeps a fixed order, so saved files and tests are repeatable. The fields of `Document` are private, because in M3 operations become the only way in.

**Learn:** the "newtype" pattern: `NodeId` is a number the compiler will not confuse with another number. Nodes refer to each other by ID, because Rust makes parent and child pointers awkward on purpose.

**Test:** IDs are never reused. A rotated rectangle has the expected corners.

### Commit 2: `scene: turn a document into a flat list`

Result: Positions are final

**Build:** `build(document, page) -> Scene`. `Scene { items: Vec<SceneItem> }`, and each item has its node ID, final `Affine`, shape and fills, sorted from back to front.

**Learn:** borrowing: `build` only reads the document through `&Document`.

**Test:** order, position, and that hidden values cannot get in.

### Commit 3: `render: draw a scene with tiny-skia`

Result: The first picture

**Build**

- `render(scene, view: Affine, size) -> Pixmap`. It skips items outside the visible area.
- `tests/reference.rs`: renders small scenes and compares them with PNG files in `tests/reference/`. A failure writes the actual and the difference image to `target/`.
- Setting `UPDATE_REFERENCE=1` writes new reference images.

**Choices:** the comparison allows a very small difference per pixel, because processors can round differently.

**Learn:** a `Pixmap` stores colors already multiplied by their transparency ("premultiplied"). Forgetting that causes dark edges.

**Test:** the first image: two overlapping, half transparent rectangles.

**Try:** open the PNG in `tests/reference/`.

### Commit 4: `app: show the page on the canvas`

Result: Rectangles in the window

**Build:** `canvas.rs` renders at real screen pixels (`pixels_per_point`), uploads the picture as an egui texture and draws it. It renders again only if document, view or size changed.

**Choices:** texture filter `NEAREST`, since one image pixel is exactly one screen pixel.

**Learn:** points and pixels: at 150% Windows scaling, one point is 1.5 pixels.

**Try:** set the Windows display scaling to 100% and 150%. Edges stay sharp.

### Commit 5: `editor: pan the canvas`

Result: Moving around

**Build:** `draftnook-editor/src/view.rs` with `View { offset, zoom }`, `to_screen`, `to_page` and `pan_by`. The app connects Space-drag, middle mouse and scrolling.

**Choices:** the math is in `editor` without egui, so it can be tested without a window.

**Learn:** a small `Copy` struct can be passed around without borrowing.

**Test:** `to_page(to_screen(p))` returns `p`.

### Commit 6: `editor: zoom at the pointer`

Result: The point under the pointer stays in place

**Build:** `zoom_at(pointer, factor)`, limited to 2% to 6400%. Connected to Ctrl+scroll and touchpad pinch through egui's `zoom_delta`.

**Test:** the page point under the pointer is the same before and after, also at both limits.

### Commit 7: `editor: add zoom commands`

Result: 100%, fit all and the zoom menu

**Build:** `zoom_to_rect(rect, viewport)` with a margin, and the zoom menu at the top right. `Ctrl+0` and `Shift+1` work. `Shift+2` follows in M3 with selection.

**Test:** an empty page falls back to 100%.

**Try:** zoom far away and press `Shift+1`.

### Commit 8: `render: add a benchmark`

Result: Speed is a number

**Build:** `draftnook-render/examples/bench.rs`: 1,000 layers at 2560x1440, prints the median of 15 runs. Run it with `cargo run --release -p draftnook-render --example bench`.

**Choices:** an example needs no benchmark crate.

**Learn:** why the median is more honest than the average, and why debug builds say nothing about speed.

### Commit 9: `app: keep panning smooth`

Result: Panning stays under budget

**Build**

- A render thread receives a scene and a view, and returns a picture. Only the newest request counts.
- Until the new picture arrives, the canvas shows the last one moved and scaled to the current view.
- Render a margin around the visible area, so that small movements show no empty edge.

**Choices:** this is needed now and not a guess. The advance test needed about 22 ms for 1,000 layers, and the budget is 16 ms.

**Learn:** threads and channels (`std::sync::mpsc`), and why `Arc<Scene>` can be shared safely: nobody can change it.

**Test:** of three quick requests, the last one wins.

**Try:** open the page with 1,000 layers in release mode and pan quickly.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- A throwaway test drew 1,000 rounded rectangles, a third with text-like shapes and a third with outlines, at 2560x1440 in about **22 ms** (release build, one thread).
- Converting the picture for egui took 2.5 ms. A test window showed a tiny-skia picture as an egui texture.
- A gradient over the full screen took 11 ms.

Not tested: the render thread, and how the moved image feels while zooming.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Result

All checks passed before every commit, and there are 49 tests. The speed was measured in release builds with 1,000 layers on this computer:

| What | Median | Budget |
|---|---|---|
| Build the scene | 0.09 ms | none |
| Draw one picture, 2560x1440 | 7.7 ms | none, it runs on its own thread |
| Work of the window thread per frame, while panning or zooming | 2.0 ms | 16 ms |
| Time between two frames in a 2560x1440 window | 6.9 ms, the limit of the 144 Hz screen | 16 ms |

The slowest of 560 frames took 14 ms while panning and 9 ms while zooming. The canvas was 2024 pixels wide in that window, because the panels take the rest.

Drawing is faster than the 22 ms of the advance test, because these are plain rectangles without round corners, outlines or text. The second thread stays useful: later features make drawing slower.

What differs from the plan:

| Change | Reason |
|---|---|
| `Node` does not contain its ID | The document already files it under its ID, so the two cannot disagree |
| The menu button became an extra commit | It is a widget of its own and shares its list with the dropdown |
| `--many-layers` opens 1,000 layers | Otherwise there was no way to try them in the app |
| The app starts with everything visible | At 100% you would only see a corner |
| Four commits have more than 200 lines of Rust, and the first has 348 | They include their tests, and the parts of the document model need each other |

Not done or tested: panning was checked with simulated input, not with a real touchpad. If the drawing thread ever crashed, the canvas would keep showing the last picture without a message.

## Risks

| Risk | Response |
|---|---|
| The moved image looks blurry for a moment while zooming | Accepted. It becomes sharp as soon as the new picture is there |
| Rendering remains too slow for editing in M3 | Measure dragging there. Next step: render only the changed area |

## Done when

- [x] All 9 commits exist, plus one for the menu button, and the app runs at each one
- [x] The benchmark result is written into this file
- [x] Panning 1,000 layers in a release build has no visible stutter
- [x] MVP.md section 11 is fulfilled as far as it applies: the menu button is in the gallery, and MVP.md matches the result. There are no files or commands yet
- [x] You have read the commits, tried the app and agreed to merge
- [x] `m02-rectangles-on-a-canvas` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does the scene exist, although the document already contains everything?
2. What would happen if the render thread worked through every request in order?
