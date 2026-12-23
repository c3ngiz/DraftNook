# Milestone 9: images and icons

**Status:** done, merged on 2026-12-23  
**Branch:** `m09-images-and-icons`  
**Based on:** [MVP.md](../../MVP.md), section 9, M9  
**Features:** LAY-6, APP-4, FIL-8  
**Needs:** M8 merged

## Result

All 8 commits exist, and two more: caps and joins of strokes, and drawing linear and radial gradients. Both were planned for milestone 10, but SVG files would have looked wrong without them.

| Check | Result |
|---|---|
| fmt, clippy, tests, both windows | Passed for every commit |
| SVG compared with resvg | Ten icons and five small pictures with gradients, groups, clipping and an image differ by at most 16 of 255 in one channel, which is one step of edge smoothing |
| Hostile SVG files | 900 nested groups, a shape that multiplies itself 100,000 times and a link to a local file do no harm |
| Tried in the real editor with simulated input | Dropping pictures and SVG files, cropping, messages and patterns looked right |
| Saving with 20 photos | Not measured |
| Dropping from Explorer, the file dialog, pasting a real screenshot | Not tried, because this needs a person |

What is different from the plan:

- An image is a fill of a rectangle and not its own kind of layer.
- The ten icons are written by hand in the style of Lucide. The crate contains only a font and no SVG files.
- An SVG file becomes one frame. Its groups stay only if they have a name or change how their content looks.
- Masks, clip paths that are not a rectangle, dashes, filters and blend modes are named in a message. They follow in M10, M20 and M21.
- Text in an SVG file needs its font on this computer to become paths.
- A pattern is made with the command "Fill back layer with front layer". The fill gets a choice of its type in M10.
- Patterns do not go along when they are pasted into another document without their source.

## Goal

Photos and SVG icons can be placed on a screen and are stored inside the file.

**Not in this milestone:** drawing or editing paths (M19), text inside SVG files as editable text, export (M11).

**Try at the end:** drop a photo and an SVG icon onto a screen.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add path layers` | Free shapes can be displayed |
| 2 | `doc: store images as assets` | Images live in the file |
| 3 | `render: draw image fills` | Fill, fit, crop, tile |
| 4 | `app: place images` | File dialog, paste, drop |
| 5 | `app: crop images on the canvas` | Double-click an image |
| 6 | `import: read SVG shapes` | Icons as layers |
| 7 | `import: read SVG groups, gradients and masks` | More complex files |
| 8 | `render: draw pattern fills` | A repeated layer as fill |

### Commit 1: `doc: add path layers`

Result: Free shapes can be displayed

**Build:** `NodeKind::Path { outlines: BezPath, fill_rule }`. The outline is stored in the layer's own size and scales with it. In JSON it is SVG path text such as `M0 0L10 0`. Hit testing uses kurbo's winding number.

**Choices:** SVG path text is compact, readable and already supported by kurbo.

**Learn:** a bezier curve is two end points and two handles. The fill rule decides what counts as inside.

**Test:** a ring with both fill rules, reading and writing.

### Commit 2: `doc: store images as assets`

Result: Images live in the file

**Build**

- `AssetId` is the SHA-256 of the file content (dependency `sha2`). `Document.assets` holds format and size, and the bytes are in a shared `AssetStore`.
- `draftnook-file` writes `assets/<hash>` and leaves out images that are no longer used.
- Reading checks the hash.

**Choices:** the original file is kept and not converted, so there is no loss of quality. Bytes sit behind `Arc`, so copying a document for autosave stays cheap.

**Learn:** content addressing: the name is calculated from the content, and duplicates vanish by themselves.

**Test:** the same image twice is stored once. Undo after deleting an image and saving still has the image.

### Commit 3: `render: draw image fills`

Result: Fill, fit, crop, tile

**Build:** `Paint::Image { asset, mode, crop }`. Decoded and reduced versions are cached with a memory limit. An image layer is a rectangle with an image fill.

**Choices:** tiny-skia has no smooth reduction for large images, so we prepare a version of about the right size first.

**Test:** reference images for all four modes, and a photo reduced to 10%.

### Commit 4: `app: place images`

Result: File dialog, paste, drop

**Build:** `Ctrl+Shift+K`, drop from Explorer, and paste from the clipboard with `Event::PasteImage`. Images larger than the frame are scaled down. The rotation stored by cameras is applied.

**Choices:** limits of 100 megapixels and 100 MB, checked before decoding.

**Test:** a broken file, a wrong file ending, a very large image.

### Commit 5: `app: crop images on the canvas`

Result: Double-click an image

**Build:** a crop mode: the hidden part is shown faintly, and frame and image can be moved separately.

**Test:** cropping and then resizing keeps the section.

### Commit 6: `import: read SVG shapes`

Result: Icons as layers

**Build** in `draftnook-import` (dependency `usvg`): file to `Subtree`, with paths, solid fills, strokes and transforms. usvg already converts circles, `use` elements and styles into plain paths.

**Choices:** loading external files and images from the network is switched off.

**Learn:** converting from a foreign model into your own at the edge of the program keeps the core clean.

**Test:** ten Lucide icons, imported and compared with a picture made by `resvg`.

### Commit 7: `import: read SVG groups, gradients and masks`

Result: More complex files

**Build:** groups with opacity, clip paths as frames where possible, embedded images, linear and radial gradients (stored now, drawn in M10). The result contains a list `unsupported`, shown as a message. SVG text becomes paths.

**Choices:** a clear message is better than a silently wrong picture.

**Test:** a file with an unsupported filter names it. Hostile files: deep nesting, external links.

### Commit 8: `render: draw pattern fills`

Result: A repeated layer as fill

**Build:** `Paint::Pattern { source: NodeId, spacing, scale }`. The source is rendered once and repeated. A pattern containing itself is refused.

**Test:** a reference image and the loop check.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- `usvg` 0.51 offers a tree of groups, paths, images and text with a `flattened()` version of text as paths.
- egui 0.38 has `Event::PasteImage` and `dropped_files`.

Not tested: `usvg` may use a different version of `tiny-skia-path` than our renderer. We convert to kurbo paths, so this should not matter.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Photos make files and autosave slow | Assets are already compressed and are copied into the zip unchanged. Measure with 20 photos |
| SVG files in the wild contain surprises | Report what is unsupported, collect failing files as tests |

## Done when

- [x] All 8 commits exist, and the app runs at each one
- [x] A photo and an icon survive saving, closing and moving the original file
- [x] An SVG file cannot load anything from outside
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m09-images-and-icons` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why is the hash a better file name than `photo.jpg`?
2. Which crates know about SVG, and which do not?
