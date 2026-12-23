# Milestone 11: image export

**Status:** done, merged on 2026-12-23  
**Branch:** `m11-image-export`  
**Based on:** [MVP.md](../../MVP.md), section 9, M11  
**Features:** EXP-1, EXP-4, S-10  
**Needs:** M10 merged

## Result

- Everything in the plan works. The inspector has an "Export" section, `Ctrl+Shift+E` exports all layers with settings, and `Ctrl+Shift+C` copies a picture.
- An export is drawn by the function that draws the canvas. A test compares both at 200%, pixel by pixel, with a turned layer and its shadow.
- A test writes files with difficult layer names (`CON`, `Card: "A/B"`, a tab, nothing) to the disk and finds them again under exactly these names.
- The folder of the last export is remembered until the app is closed.
- **Not tried:** the Windows dialog that asks for the folder, and pasting a copied picture into Paint or a chat.

**Known limits:**

- A frame that starts between two pixels is exported exactly from its border, so its picture can differ slightly from the canvas, where the pixels of the page count.
- A copied picture is drawn while the window waits. For a normal screen that takes a few hundredths of a second.
- Effects reach outside of a layer, and the picture grows with them. So a card with a shadow is exported larger than the card.

## Goal

Layers and screens can be exported as PNG and JPG and look exactly like the canvas.

**Not in this milestone:** SVG and PDF (M22), code (M24).

**Try at the end:** export a screen at 2x and compare it with the canvas.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `export: render a layer to PNG` | The first export |
| 2 | `export: add JPG, scale and suffix` | `home@2x.png` |
| 3 | `app: add export settings` | Export section |
| 4 | `app: export several layers` | S-10, `Ctrl+Shift+E` |
| 5 | `app: copy as PNG` | `Ctrl+Shift+C` |

### Commit 1: `export: render a layer to PNG`

Result: The first export

**Build:** `draftnook-export`: `png(scene, node, scale) -> Result<Vec<u8>, ExportError>`. The area includes shadows and outside strokes, frames are cut at their border. The background is transparent. Fractions of pixels are rounded outward.

**Choices:** rendering uses the same function as the canvas, so both cannot differ.

**Learn:** the reward of a clean pipeline: export needs hardly any new code.

**Test:** the exported image equals the reference image of the renderer.

### Commit 2: `export: add JPG, scale and suffix`

Result: `home@2x.png`

**Build:** JPG with quality and a white background. Scales such as `2x`, `0.5x`, `512w` and `512h`. File names come from layer names, with characters removed that Windows forbids.

**Test:** names such as `Card: "A/B"`, `CON` and an empty name. Two equal names get a number.

### Commit 3: `app: add export settings`

Result: Export section

**Build:** `Node.export_settings`, a list with format, scale and suffix, and a preview with the final size. "Export" writes to a folder of your choice, which is remembered.

**Test:** the settings are saved in the file and can be undone.

### Commit 4: `app: export several layers`

Result: S-10, `Ctrl+Shift+E`

**Build:** a dialog with all layers that have export settings, with checkboxes and progress. It runs in the background and can be cancelled. Errors are listed per file, and the rest continues. Existing files are replaced only after asking once.

**Test:** one failing file among three.

### Commit 5: `app: copy as PNG`

Result: `Ctrl+Shift+C`

**Build:** puts the selection at 2x on the clipboard with egui's `CopyImage`.

**Try:** paste into Paint and into a chat program.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- egui 0.38 has `OutputCommand::CopyImage`.

Not tested: whether all Windows programs keep the transparency of a copied image. Many replace it with white or black.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Very large exports use up the memory | Limit of 16,384 pixels per side, with a clear message before starting |

## Done when

- [x] All 5 commits exist, and the app runs at each one
- [x] An exported screen at 2x matches the canvas at 200%
- [x] Windows opens every exported file name
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m11-image-export` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does the area of a layer with a shadow not equal its size?
