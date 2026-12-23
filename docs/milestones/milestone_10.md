# Milestone 10: rich appearance

**Status:** done, merged on 2026-12-23  
**Branch:** `m10-rich-appearance`  
**Based on:** [MVP.md](../../MVP.md), section 9, M10  
**Features:** APP-3, APP-5, APP-6, APP-12  
**Needs:** M9 merged

## Result

All 8 commits are built, and two fixes on top:

- Dragging the label of some numbers of fills ran away, because the drag was added again in every frame. This also affected patterns from milestone 9.
- Enter in a text field of the panel also ran the command for Enter, which selects the children of a frame.

Different from the plan:

- A stroke with separate sides is an area between two rectangles. Dashes, ends and corners do not apply to it, so the panel hides them.
- Finished shadows are kept by a hash of their mask, not by shape, size, blur and zoom. Then nobody has to know what can change a shadow.
- Very soft shadows are calculated with fewer pixels.
- The offset of a shadow turns with its layer, like in CSS.

Known limits: the spread has no effect on a layer without a fill, because its shadow comes from its content. A stroke with dashes casts the shadow of a solid one.

Not checked: the balance card side by side with the reference picture. A similar card with gradients and a shadow was built and looks right.

## Goal

The purple balance card from the reference picture can be recreated: gradients, exact strokes, shadows.

**Not in this milestone:** blur and blend modes (M21), corner smoothing (M21), shared styles (M14).

**Try at the end:** recreate the purple balance card.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `render: draw linear and radial gradients` | Two gradient types |
| 2 | `render: draw angular and diamond gradients` | All four types |
| 3 | `editor: edit gradients on the canvas` | Drag the stops |
| 4 | `render: position strokes inside, center or outside` | Sharp borders |
| 5 | `render: add dashes, caps, joins and single sides` | All stroke settings |
| 6 | `render: draw drop shadows` | Depth |
| 7 | `render: draw inner shadows` | Shadows inside |
| 8 | `editor: edit all colors of a selection` | Selection colors |

### Commit 1: `render: draw linear and radial gradients`

Result: Two gradient types

**Build:** `Paint::Gradient { kind, stops, transform }`. The transform places the gradient relative to the layer, so it grows with it. The inspector gets the type choice and a bar with stops: add, move, delete, color.

**Learn:** one matrix can move, turn and stretch a gradient.

**Test:** reference images with 2 and 4 stops and with transparency.

### Commit 2: `render: draw angular and diamond gradients`

Result: All four types

**Build:** angular with tiny-skia's `SweepGradient`. Diamond does not exist there, so we calculate it for each pixel of the layer's area and use the result as an image fill.

**Test:** reference images, including a rotated layer.

### Commit 3: `editor: edit gradients on the canvas`

Result: Drag the stops

**Build:** a line with handles for start, end and width, and the stops on it. Clicking the line adds one, Delete removes one. Each drag is one undo step.

**Test:** converting between pointer and gradient position on a rotated layer.

### Commit 4: `render: position strokes inside, center or outside`

Result: Sharp borders

**Build:** `StrokePosition`. Inside: draw at double width and clip to the shape. Outside: draw at double width and keep only the part outside it. Rectangles and ellipses get a direct solution by shrinking or growing the shape, which is faster and sharper.

**Test:** 1 px borders are exactly one pixel wide at 100%.

### Commit 5: `render: add dashes, caps, joins and single sides`

Result: All stroke settings

**Build:** dash and gap, three caps, three joins, and separate widths for the four sides of rectangles and frames.

**Test:** reference images. A side with width 0 is not drawn.

### Commit 6: `render: draw drop shadows`

Result: Depth

**Build**

- `Effect::DropShadow { offset, blur, spread, color, visible }` as a list, with an Effects section in the inspector.
- `blur.rs`: three box blurs one after the other, which look like a Gaussian blur.
- The shape is drawn into a small alpha mask, blurred, colored and drawn below the layer. Unchanged shadows are cached.

**Choices:** the blurred area is only as large as the shadow, never as large as the screen.

**Learn:** a box blur with a running sum takes the same time for every radius.

**Test:** the shadow of a half transparent layer does not shine through it. Compare the blur with a real Gaussian.

### Commit 7: `render: draw inner shadows`

Result: Shadows inside

**Build:** the same steps with the inverted shape, clipped to the layer.

**Test:** reference images with several shadows in the right order.

### Commit 8: `editor: edit all colors of a selection`

Result: Selection colors

**Build:** collects all colors in the selection including children, gradients, strokes and shadows. Changing one replaces it everywhere in a single undo step. A target icon selects the layers that use it.

**Test:** the same color with different opacity counts separately.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- tiny-skia 0.12 offers linear, radial and sweep gradients.
- Three box blurs with radius 16 took 0.6 ms for 400 x 300 pixels, and 85 ms for 2560 x 1440. This is why the area is limited and the result cached.

Measured after commit 6, at 2560 x 1440 with all layers visible (`cargo run --release -p draftnook-render --example bench`): 200 cards with a blur of 24 take 162 ms the first time and 31 ms from the cache. 1,000 layers without shadows take 13 ms.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| 100 cards with shadows are slow | The cache key is shape, size, blur and zoom. Repeat the benchmark with 200 shadows |
| Inside and outside strokes show fine light edges | The direct solution for rectangles and ellipses covers most cases |

## Done when

- [x] All 8 commits exist, and the app runs at each one
- [ ] The balance card looks like the reference, side by side
- [x] The benchmark with 200 shadows is written into this file
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m10-rich-appearance` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does a gradient have a transform and not two fixed points?
2. Why is the time of the blur independent of the radius?
