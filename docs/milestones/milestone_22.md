# Milestone 22: sVG and PDF

**Status:** done, merged on 2026-12-23  
**Branch:** `m22-svg-and-pdf`  
**Based on:** [MVP.md](../../MVP.md), section 9, M22  
**Features:** EXP-2, EXP-3  
**Needs:** M21 merged

## Result

A screen of `examples/marlow.dnk` looked the same as SVG in the browser, as PDF in the viewer of Chrome, and as PNG. Exporting a screen as SVG takes 2 ms, and all 32 frames of the file as one PDF 120 ms and 200 KB.

What turned out differently from the plan:

- Both formats share one tree of simple parts (`drawing.rs`), so what a layer needs is decided only once.
- `hayro` draws PDF files in tests, like `resvg` does for SVG files. All cases run through both.
- "Export frames as PDF…" in the menu writes all frames of a page into one file, in reading order.
- Linear burn becomes multiply and linear dodge becomes screen, because neither format knows them.

Limits:

- Inside a clipped frame or a mask, blend modes only mix with what is in there. The canvas also mixes with what is behind it. The message after the export says so.
- Under glass, the sharp original stays visible where nothing opaque is behind the layer.
- "Editable text" in SVG looks different where the font is missing, and does not keep the lines under and through a text in one element.

Not checked: Firefox and Acrobat Reader, and a font that forbids to be embedded.

## Goal

Designs leave DraftNook as real vectors: SVG for icons and the web, PDF for sharing.

**Not in this milestone:** slides as PDF (M28 uses the code from here), code export (M24).

**Try at the end:** open an exported screen in a browser and a PDF viewer.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `export: write SVG shapes` | Icons as SVG |
| 2 | `export: write SVG text and gradients` | Text as an option |
| 3 | `export: write SVG effects` | Shadows and what is missing |
| 4 | `export: write PDF pages` | Shapes in a PDF |
| 5 | `export: write PDF text` | Selectable text |
| 6 | `export: write PDF effects` | The same fallback as in SVG |

### Commit 1: `export: write SVG shapes`

Result: Icons as SVG

**Build:** `svg(scene, node) -> SvgExport { text, warnings }`. Paths, simple shapes, solid fills, strokes, groups with opacity, clips. Numbers with at most 3 decimals. Layer names as `id` if you want.

**Choices:** SVG is text, so we write it ourselves with correct escaping and without a crate.

**Learn:** escaping: a layer called `<b>` must not become part of the file's structure.

**Test:** export, read with `resvg`, draw, compare with our own picture.

### Commit 2: `export: write SVG text and gradients`

Result: Text as an option

**Build:** text as paths (standard) or as `<text>` with a font family. Linear and radial gradients and embedded images.

**Test:** the comparison for text as paths. For `<text>`, only the structure is checked, since fonts differ.

### Commit 3: `export: write SVG effects`

Result: Shadows and what is missing

**Build:** shadow and layer blur as SVG filters, blend modes as CSS. Everything else, such as glass and diamond gradients, is embedded as an image for that layer, with a warning in the export dialog. "Copy as SVG" in the menu.

**Test:** a layer with glass creates exactly one warning.

### Commit 4: `export: write PDF pages`

Result: Shapes in a PDF

**Build** (dependency `krilla`): one page per frame, with paths, gradients, images, opacity and clips. The size follows the frame.

**Test:** number and size of pages. The output is the same for the same input.

### Commit 5: `export: write PDF text`

Result: Selectable text

**Build:** the positioned glyphs from `TextLayout` go to krilla with their font. Only used characters are embedded. If a font forbids embedding or has no outlines, its text becomes paths and is reported.

**Choices:** the positions come from our layout, so line breaks are the same as on the canvas.

**Test:** a PDF with "Größe", in which the text can be found.

**Try:** search and copy in the PDF viewer.

### Commit 6: `export: write PDF effects`

Result: The same fallback as in SVG

**Build:** shadows and effects as embedded images with 2x resolution, and blend modes directly where PDF knows them.

**Test:** shared list of cases with the SVG export.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- krilla 0.8 created a two-page PDF of 11 KB with a half transparent rectangle and "Größe ändern" in Segoe UI. Rendered, both pages looked right, and the text could be extracted as text.

Not tested: positioned glyphs instead of simple text, and Inter as a variable font. krilla's example mentions variable fonts.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| PDF viewers show details differently | Check in Edge, Firefox and Acrobat Reader |
| Embedding may be forbidden by a font's license | Read the permission flag in the font, otherwise use paths |

## Done when

- [x] All 6 commits exist, and the app runs at each one
- [x] A Marlow screen looks the same in a browser (SVG), a PDF viewer and on the canvas
- [x] No feature disappears silently. Everything replaced is listed
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m22-svg-and-pdf` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why do we compare the SVG through `resvg` and not only its text?
