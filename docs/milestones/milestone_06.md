# Milestone 6: the inspector

**Status:** done, merged on 2026-12-23  
**Branch:** `m06-inspector`  
**Based on:** [MVP.md](../../MVP.md), section 9, M6  
**Features:** SEL-14, APP-1, APP-2  
**Needs:** M5 merged

## Result

Everything in the plan works, and these parts came out differently:

- **Two commits more.** One fixes damaged files that were reported as a disk error: the test now flips every byte of a file, not just one. The other adds the background color of a page, which was promised in M4.
- **No `Value` type for mixed values.** `Layers::common` returns an `Option`: `None` means mixed. There is always at least one layer, so a third case would never occur.
- **The picker shows one opacity.** A fill has two, its own and that of the color. The picker shows the product and stores it in the fill.
- **The eyedropper draws 11 × 11 pixels again** instead of reading the picture on the screen. That is simpler and gives the same colors, but without anything that only the window shows, like the selection outline.
- **Esc closes only the picker.** At first, it also cleared the selection.

Known limits:

- `I` takes the top fill. If the layers have different fills, or none, the picked color goes nowhere.
- Several selected layers each show their own handles on the canvas. M8 changes that.

## Goal

The right panel shows and changes all properties that exist so far, for one or several layers. The color picker is finished.

**Not in this milestone:** typography (M7), gradients, stroke details and effects (M10), auto layout section (M12), variables (M14).

**Try at the end:** change every value of one layer, then of three layers at once.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `app: edit position and size` | The first inspector section |
| 2 | `app: edit opacity and corner radii` | Appearance section |
| 3 | `ui: add the color picker` | Choose a color visually |
| 4 | `ui: add color input formats` | HEX, RGB, HSL, HSB |
| 5 | `app: edit the fill list` | Several fills |
| 6 | `editor: edit several layers at once` | "Mixed" |
| 7 | `app: pick colors from the page` | `I` and page colors |

### Commit 1: `app: edit position and size`

Result: The first inspector section

**Build:** `inspector/mod.rs` with the layer's name, icons for hide and lock, and `inspector/position.rs` with X, Y, W, H. A drag on a label previews on the canvas and commits once.

**Choices:** sections are functions `fn section(ui, &EditorState) -> Option<Edit>`. They read the state and return a wish. Only the editor changes the document.

**Learn:** data flows down, edits flow up. The borrow checker supports this design, because nobody holds the document while drawing.

**Test:** values are relative to the parent.

### Commit 2: `app: edit opacity and corner radii`

Result: Appearance section

**Build:** `Node.opacity`, one radius field that expands to four, clip content, and the settings of ellipse, polygon and star. The renderer draws a layer with opacity and children into its own pixmap first.

**Learn:** two overlapping children at 50% must not shine through each other. The group is drawn first, then made transparent.

**Test:** a reference image of exactly this case. Radii larger than half the side are limited when drawing, not in the document.

### Commit 3: `ui: add the color picker`

Result: Choose a color visually

**Build:** `color_picker.rs`: an area for saturation and brightness, sliders for hue and opacity, a preview. All reachable with arrow keys.

**Choices:** the picker remembers the hue separately. Otherwise black or gray would forget it and jump to red.

**Test:** converting between RGB and HSB and back.

### Commit 4: `ui: add color input formats`

Result: HEX, RGB, HSL, HSB

**Build:** a dropdown for the format and fields for the values. HEX accepts 3, 4, 6 and 8 digits, with or without `#`.

**Test:** all formats, and invalid text keeps the old color.

### Commit 5: `app: edit the fill list`

Result: Several fills

**Build:** add, remove, hide, reorder, opacity for each. `Fill { paint: Paint, opacity, visible }` with `Paint::Solid(Color)`. The same list for strokes with color and width.

**Test:** the drawing order in a reference image. The top fill in the list is in front.

### Commit 6: `editor: edit several layers at once`

Result: "Mixed"

**Build:** `common_value(nodes, get) -> Value`, with the variants `Same(T)`, `Mixed` and `None`. Fields show "Mixed", and a new value applies to all. Dragging a number changes each layer by the same amount.

**Choices:** the tree and Shift+click in it allow several selected layers from here on. Canvas multi-selection follows in M8.

**Learn:** closures as parameters: one function reads any property.

**Test:** three layers, one undo step.

### Commit 7: `app: pick colors from the page`

Result: `I` and page colors

**Build:** the eyedropper reads the pixel of the rendered image under the pointer and shows a magnifier. The picker lists the colors used on the page, most frequent first.

**Choices:** it picks colors only from the canvas, not from the entire screen.

**Test:** counting the colors, including inside frames.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. Everything here is built from widgets of M1 and operations of M3.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| The inspector becomes one huge file | One file per section, each below about 300 lines |
| A typed value is lost when you click from a field to the canvas | Leaving a field commits before the click changes the selection. This order gets its own test |

## Done when

- [x] All 7 commits exist, and the app runs at each one
- [x] Every value can be set by typing, dragging and with arrow keys
- [x] Changing three layers is one undo step
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m06-inspector` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does a section return an edit instead of changing the document?
2. Why does group opacity need its own picture?
