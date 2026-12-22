# Milestone 21: advanced effects

**Status:** planned  
**Branch:** `m21-advanced-effects`  
**Based on:** [MVP.md](../../MVP.md), section 9, M21  
**Features:** APP-7, APP-8, APP-9, APP-10  
**Needs:** M20 merged

## Goal

Frosted glass, blend modes and textures work and stay fast enough.

**Not in this milestone:** 3D effects, custom shaders (not planned).

**Try at the end:** a frosted navigation bar over a photo.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `render: add blend modes` | On layers and fills |
| 2 | `render: add layer blur` | Soft layers |
| 3 | `render: add background blur` | Frosted glass |
| 4 | `render: add progressive blur` | From sharp to soft |
| 5 | `vector: add corner smoothing` | Softer corners as on phones |
| 6 | `render: add noise and texture` | Grain |
| 7 | `render: add glass` | Bent light |
| 8 | `render: measure effects` | Speed check |

### Commit 1: `render: add blend modes`

Result: On layers and fills

**Build:** `BlendMode` with all modes of tiny-skia, plus linear burn, which is missing there and is calculated by us. Layers with a mode are drawn into their own picture first. Groups offer "pass through".

**Learn:** formulas such as multiply are simple calculations for each color channel.

**Test:** a reference sheet with all modes over a gradient, and single pixels calculated by hand.

### Commit 2: `render: add layer blur`

Result: Soft layers

**Build:** uses `blur.rs` from M10, now for four channels. Only the area of the layer plus the blur radius is calculated.

**Test:** transparent edges do not become dark.

### Commit 3: `render: add background blur`

Result: Frosted glass

**Build:** takes the picture drawn so far behind the layer, blurs it and clips it to the shape. For a large radius, it works on a smaller copy of the picture.

**Choices:** the smaller copy is necessary: a blur of the whole screen took 85 ms per channel in the advance test.

**Test:** the layer's own content stays sharp. Blurring half size against full size, compared as images.

### Commit 4: `render: add progressive blur`

Result: From sharp to soft

**Build:** a few blur levels are prepared and mixed along a line with start and end. Handles as for gradients.

**Test:** the start is unchanged, the end is equal to the full blur.

### Commit 5: `vector: add corner smoothing`

Result: Softer corners as on phones

**Build:** `corner_smoothing` from 0 to 100%. `draftnook-vector` creates the path with longer curves at the corners, limited for small layers.

**Test:** 0% is equal to a normal rounded rectangle. Neighboring corners never overlap.

### Commit 6: `render: add noise and texture`

Result: Grain

**Build:** noise with size, density and color. Texture shifts the edge of a layer irregularly. The random numbers depend only on the position in the layer.

**Choices:** no random numbers from the system. Otherwise the picture would flicker, and exports would differ.

**Test:** two runs give the same picture.

### Commit 7: `render: add glass`

Result: Bent light

**Build:** a background blur plus a displacement at the edge and a highlight, with settings for depth, angle and strength.

**Choices:** the look is our own approximation and does not claim to equal Figma's.

**Test:** reference image. Strength 0 equals a background blur.

### Commit 8: `render: measure effects`

Result: Speed check

**Build:** the benchmark gets a page with 50 blurred and 20 glass layers. If the budget is missed, layers are cached as pictures until they change.

**Test:** the cache is renewed when something behind the layer changes.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- tiny-skia 0.12 contains the usual blend modes, including multiply, screen and overlay, but not linear burn.
- Box blur: 0.6 ms for 400 x 300 and 85 ms for 2560 x 1440, per channel on one thread.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Large background blurs make panning slow | A smaller copy, then caching. During panning, the moved image of M2 is shown anyway |

## Done when

- [ ] All 8 commits exist, and the app runs at each one
- [ ] A frosted navigation bar over a photo looks right on the canvas and in the PNG
- [ ] The benchmark with effects is written into this file
- [ ] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits, tried the app and agreed to merge
- [ ] `m21-advanced-effects` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why must noise not be really random?
