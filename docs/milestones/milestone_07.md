# Milestone 7: text

**Status:** done, merged on 2026-12-23  
**Branch:** `m07-text`  
**Based on:** [MVP.md](../../MVP.md), section 9, M7  
**Features:** TXT-1, TXT-2, TXT-3, TXT-4, TXT-5, TXT-6, S-15  
**Needs:** M6 merged

## Result

Everything in the plan works, and these parts came out differently:

- **Commits 4 and 5 became one.** Without selecting, there was no natural place to stop. Commit 7 became two: finding the fonts, and the controls for them.
- **Emoji are outlines, not images.** The emoji font of Windows stores colored shapes. They stay sharp at every zoom and in every export. Fonts with emoji as pictures show nothing for them.
- **Loading fonts takes about 10 ms, not 280 ms**, in the second test. It still happens in the background, because other computers have more fonts.
- **The bundled Inter always wins** over an installed one, so that a text has the same size on every computer.
- **`max_lines` counts the lines of the whole layer**, and hidden paragraphs also lead to "…".

Known limits:

- Input for Chinese and Japanese and the emoji panel are only covered by a test, not tried with a real keyboard.
- Lists have one level. Vertical alignment only shows in texts with a fixed size.
- `Ctrl+S` does nothing while you type in a field of the inspector. On the canvas it works.

## Goal

You can write, edit and style text directly on the canvas, with correct umlauts, line breaks and fonts.

**Not in this milestone:** several styles in one layer (not planned), text styles (M14), text to paths (M20).

**Try at the end:** write a heading and a paragraph, and type umlauts.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `text: shape and measure text` | Text has a size |
| 2 | `render: draw text` | Text on the canvas |
| 3 | `editor: add the text tool` | `T` |
| 4 | `editor: type into text` | Caret and typing |
| 5 | `editor: select and copy text` | Mouse and Shift |
| 6 | `editor: support input methods` | Dead keys, emoji panel, IME |
| 7 | `app: choose fonts and typography` | Typography section |
| 8 | `text: add alignment, case and decoration` | The rest of the text settings |
| 9 | `text: truncate long text` | Ellipsis |
| 10 | `app: handle missing fonts` | S-15 |

### Commit 1: `text: shape and measure text`

Result: Text has a size

**Build** in `draftnook-text` (dependency `cosmic-text`):

- `Fonts` wraps `cosmic_text::FontSystem` and always includes Inter.
- `draftnook-doc`: `NodeKind::Text(TextContent)` with content, family, weight, size, line height, alignment and `TextSizing { AutoWidth, AutoHeight, Fixed }`.
- `layout(fonts, content, max_width) -> TextLayout` with lines, positioned glyphs and size.
- The Inter file moves here from `draftnook-ui`, which gets it from the app. There is one copy.

**Choices:** the rest of the app sees only `TextLayout`, never types from cosmic-text. An upgrade then affects one crate.

**Learn:** shaping: letters become glyphs. One character is not always one glyph, and one byte is not one character.

**Test:** "Größe", an empty text, an emoji, line breaks at 120 px.

### Commit 2: `render: draw text`

Result: Text on the canvas

**Build:** glyph outlines from `SwashCache::get_outline_commands` become paths, cached per font, glyph and size. Scenes contain text items. Glyphs without an outline, such as color emoji, are drawn as images.

**Choices:** `Shaping::Advanced` always, and hinting disabled, so that text has the same width at every zoom.

**Test:** reference images with Inter only. Installed fonts differ between computers.

### Commit 3: `editor: add the text tool`

Result: `T`

**Build:** click creates auto width, drag creates a fixed width. The first letters become the layer name until you rename it. An empty text layer disappears when you leave it.

**Test:** sizes in all three modes after a change of the text.

### Commit 4: `editor: type into text`

Result: Caret and typing

**Build**

- `text_edit.rs`: `TextEditState { node, caret, anchor }` with insert, delete, new line, and movement by character, word, line and to the ends.
- Double-click or Enter starts editing, Esc finishes. Shortcuts with single letters are off.
- The caret is an overlay that follows the layer's transform.

**Choices:** positions are byte offsets at the borders of whole characters as people see them. An entire editing session becomes one undo step in the document, and inside the session undo works per word.

**Learn:** why `text[3]` does not exist in Rust, and what UTF-8 has to do with it.

**Test:** movement and deletion with "ß", combined accents and family emoji.

### Commit 5: `editor: select and copy text`

Result: Mouse and Shift

**Build:** drag, double-click for a word, triple-click for a line, `Ctrl+A`, copy, cut and paste. Pasted text loses its formatting.

**Test:** selection backward across lines.

### Commit 6: `editor: support input methods`

Result: Dead keys, emoji panel, IME

**Build:** handles egui's `ImeEvent`: unfinished text is shown underlined and is not in the document yet. The candidate window appears at the caret.

**Try:** type `´` then `e`. Open the emoji panel with `Win+.`.

### Commit 7: `app: choose fonts and typography`

Result: Typography section

**Build:** a searchable font list from installed fonts with a preview, weight, italic, size, line height as a number or automatic, letter spacing and paragraph spacing. Fonts load in the background.

**Test:** the nearest weight is used for display if the chosen one is missing, and the document keeps the chosen one.

### Commit 8: `text: add alignment, case and decoration`

Result: The rest of the text settings

**Build:** horizontal and vertical alignment, original, upper, lower and title case, underline, strikethrough, bullet and numbered lists.

**Choices:** case is a display setting. The original text stays in the document.

**Test:** "straße" in upper case becomes "STRASSE", and the caret still lands correctly.

### Commit 9: `text: truncate long text`

Result: Ellipsis

**Build:** `max_lines` with cosmic-text's `Ellipsize::End(EllipsizeHeightLimit::Lines(n))`. While editing, the entire text is shown.

**Test:** one and two lines, and a text that just fits.

### Commit 10: `app: handle missing fonts`

Result: S-15

**Build:** when opening a file, compare its fonts with the available ones. Show a notice with affected layers and a choice of replacements. "Keep" changes nothing and displays Inter.

**Test:** opening and saving without a decision keeps the original font name.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- cosmic-text loaded 166 installed font faces in about 280 ms, so loading must not block the start.
- "Größe ändern: Über uns, schöne Grüße" was wrapped to 3 lines at 120 px, and shortened to 2 lines with `Ellipsize`.
- Every glyph of it had an outline. Laying out 300 labels took under 3 ms.
- egui 0.38 delivers `ImeEvent`.

Not tested: Inter as a variable font in cosmic-text, right-to-left editing, color emoji.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Text editing takes longer than expected | The order allows stopping after commit 5 with usable text |
| Text in the canvas and in exports differs | Everything uses the same `TextLayout` |
| Case changes the length of the text | Keep a map between shown and stored positions, tested with "ß" |

## Done when

- [x] All 10 commits exist, and the app runs at each one
- [x] A paragraph with umlauts can be written, selected, corrected and undone
- [x] A file with a missing font is not changed without asking
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m07-text` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why is one editing session one undo step and not one per key?
2. Why do reference images use only Inter?
