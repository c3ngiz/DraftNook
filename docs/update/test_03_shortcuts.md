# Test 3: every shortcut of the design window

**Date:** 2026-12-24
**Tested:** DraftNook 0.1.0, `main` at `19ca1aa`
**Status:** B1 to B6 are fixed, each tried again, and the missing keys G1 to G4 exist. The small points are open. The text below says how it was before, and "Fixed" says what changed

## Summary

All 96 shortcuts reach the right command. No key damaged a document, and undo and redo brought everything back exactly.

**Alt + drag makes a copy, and that is intended.** It is SEL-7 in `MVP.md`, and Figma does the same. But it is easy to make a copy by accident (B2).

**One bug closes the app (B1):** a double click on a narrow table on a board. Random input found it.

| | Problem | Severity |
| --- | --- | --- |
| B1 | A double click on a narrow table crashes the app | high |
| B2 | Alt and a very small movement leave a copy that is hard to see | medium |
| B3 | A held key repeats commands like Group and Add auto layout | medium |
| B4 | `Ctrl+V` pastes in the wrong place after a `Ctrl+Shift+V` without layers | low |
| B5 | Undo after Delete does not select the layers again | low |
| B6 | `Ctrl+Shift+C` during an Alt + drag shows a wrong message | low |

The largest gap is `Ctrl+A`: there is no "Select all" for layers (G1).

## How it was tested

The real code of the window ran without a visible window, in a copy of the project. A test sent keys and mouse events, and compared the layers, the selection, the tool, the view and the open dialogs before and after.

| Test | Amount |
| --- | --- |
| Every shortcut in a design, a board and a deck | 96 shortcuts, 3 kinds of file |
| Every shortcut at an unusual moment: during a drag, while typing, with a dialog open, in dev mode, … | 14 moments |
| Alt + drag | about 30 cases |
| Random keys, clicks and drags, without the command palette | 1,156 runs, about 46,000 actions |

After each random run, everything was undone and redone and compared with the start and the end.

## Alt + drag

| Case | Result | As intended |
| --- | --- | --- |
| Drag with Alt | The original stays, the copy moves and is selected | yes |
| Press Alt during the drag | Becomes a copy | yes |
| Release Alt before the mouse button | No copy, the original moves | yes |
| Alt and a click without movement | Only selects | yes |
| Escape during the drag | No copy | yes |
| Several layers, a component, a layer in an auto layout, into another frame | Copies all. The copy of a component is an instance | yes |
| Shift + Alt | Copy on one axis | yes |
| Alt on a handle, or while drawing | Resizes or draws from the center, no copy | yes |
| Then `Ctrl+D` | Repeats the same distance | yes |
| Undo | One step | yes |
| Locked layer, dev mode | No copy | yes |
| Movement of 3 px, or back to the start | A copy on top of the original | **no, see B2** (fixed) |

Alt has two jobs: hold it to measure a distance (SEL-6), and drag with it to copy (SEL-7). That makes accidents more likely.

## What did not work

### B1. A double click on a narrow table crashes the app (high)

- **Try:** on a board, press `Shift+T` and draw a table that is 30 px wide. Press Escape twice. Double-click the table. The same happens with a normal table that was made narrow with its handle.
- **Result:** the app ends with `min > max, or either was NaN. min = 0.0, max = -10.0`. Tables with a width of 5, 10, 20 and 30 px crashed, 60 px and more worked.
- **Expected:** the cell opens for typing.
- **Cause:** `part_at` in `crates/draftnook-editor/src/board.rs:110` looks for the closest cell with `clamp`. In a narrow cell, the space for the text is smaller than zero after the padding, and `clamp` panics when its minimum is larger than its maximum.
- **Idea:** never let the size be negative in `part_at`. A minimum width for tables would help too, because nobody can read a cell without space.
- **What is lost:** the backup is made 2 seconds after a change, so at most the last moments. This is from the code and was not tried.
- **Fixed:** `part_at` can work with such a cell. A minimum width for tables was not added.

### B2. Alt and a very small movement leave a copy that is hard to see (medium)

- **Try:** hold Alt, press the mouse button on a layer, move 3 px and release. Or drag with Alt and come back to the start.
- **Result:** there are two layers with the same name, almost or exactly on top of each other. If an edge of the layer is in line with another layer, it snaps back, and the copy lies exactly on the original for movements up to 6 px. Nothing on the screen tells you.
- **Expected:** no copy without a real drag.
- **Cause:** `DRAG_DISTANCE` in `crates/draftnook-editor/src/gesture/mod.rs:51` is 3 px for every drag. `pointer_up` then makes the copy, also when it did not move in the end.
- **Idea:** make no copy when it would lie exactly on its original. That also solves "back to the start". A longer distance for Alt, such as 8 px, would cover the rest.
- **Fixed:** with Alt, nothing happens until the pointer is 8 px away from the start, also when it comes back. A copy closer than that needs `Ctrl+D` or the arrow keys. There is also no copy if snapping or whole pixels lead back to the exact start.

### B3. A held key repeats commands like Group and Add auto layout (medium)

- **Try:** select a layer and hold `Ctrl+G` or `Shift+A` a little too long.
- **Result:** each repeat of the key runs the command again. A key sent 11 times made 11 groups inside each other. `Shift+D` and `Ctrl+Shift+H` switch on and off all the time, so the end is chance.
- **Expected:** once for each press. Repeating is right for undo, redo, `Ctrl+D`, the order and the arrow keys.
- **Cause:** `command` in `crates/draftnook-app/src/shortcuts.rs` ignores the field `repeat` of the key event.
- **Fixed:** only undo, redo, duplicate, forward and backward repeat, and the arrow keys as before. `Ctrl+V` repeats too, because Windows sends it as a text and not as a key.

### B4. `Ctrl+V` pastes in the wrong place after a `Ctrl+Shift+V` without layers (low)

- **Try:** press `Ctrl+Shift+V` while the clipboard is empty or has an image. Then copy a layer and press `Ctrl+V`.
- **Result:** the layer lands exactly on its original, as if it was `Ctrl+Shift+V`. The next `Ctrl+V` is right again.
- **Expected:** `Ctrl+V` always pastes in the middle.
- **Cause:** `paste_place` is set when the key is pressed, but only pasted text takes it back (`read_keys` in `crates/draftnook-app/src/editor_view/canvas_area.rs:139`).
- **Fixed:** the place only counts for the text that arrives in the next frame.

### B5. Undo after Delete does not select the layers again (low)

- **Try:** select two layers, press Delete, then `Ctrl+Z`.
- **Result:** the layers are back, but nothing is selected.
- **Expected:** they are selected, as in Figma, so that work can go on.
- **Fixed:** layers that come back with undo or redo are selected. If undo takes away the selected layers, as after `Ctrl+G` or `Ctrl+D`, the layers from before that step are selected.

### B6. `Ctrl+Shift+C` during an Alt + drag shows a wrong message (low)

- **Result:** "There is nothing to see. The layer is hidden or empty."
- **Cause:** the selection is already the copy, which is not in the document before the mouse button is released.
- **Fixed:** copying does nothing during a drag.

## What is missing

| | Gap | Today |
| --- | --- | --- |
| G1 | `Ctrl+A` to select all layers | **Fixed:** selects all layers beside the selected one, or those of the page. In a deck, those of the slide. Hidden and locked layers stay out, and it is off while someone edits a path |
| G2 | `Ctrl++` and `Ctrl+-` to zoom | **Added:** each press doubles or halves the zoom, and the center of the canvas stays where it is. `Ctrl+=` zooms in too, for keyboards where + needs Shift |
| G3 | The same key closes what it opened (`Ctrl+K`, `F1`, `Ctrl+,`) | **Added:** also in the library and on the variables screen. Closing the settings this way saves them |
| G4 | A key for the next layer beside the selected one (Tab in Figma) | **Added:** `N` for the next and `Shift+N` for the previous layer, from back to front and around again. Hidden and locked layers are left out. Tab still moves the keyboard focus, which is needed for accessibility |

## What worked well

- **During a drag**, Delete, undo, tools and dev mode do nothing, so they cannot break it. Dialogs, the prototype and saving do open, and the drag still ends correctly.
- **While typing**, letters stay letters. Only undo, redo and saving work as shortcuts.
- **With a dialog open**, no shortcut reaches the design behind it.
- **In dev mode and on the variables screen**, no shortcut changes a layer. `Ctrl+N` still opens a new file.
- **Boards and decks** only accept the tools that they have.
- **Mouse:** `Shift` + click adds and removes, `Ctrl` + click selects the deepest layer. Shift keeps proportions or one axis. The wheel with `Ctrl` and the middle button move the view.
- **Losing the focus** during a drag cancels it and leaves nothing half done.

## Small points

- While the color picker (`I`) is active, shortcuts still work: `Delete` deletes the selected layer, and `R` changes the tool under it.
- `Ctrl+K` and then Enter, without typing anything, runs the first action, which is "New design". It opens a new file in this window. A design with unsaved changes should bring the question about saving first, which was seen for `Ctrl+O` but not tried here.
- Arrow keys with Alt move a layer like without Alt. It has no meaning of its own.
- `Shift+Delete` cuts, and `Ctrl+Insert` and `Shift+Insert` copy and paste. That is a habit of Windows, but the list of shortcuts does not name them.

## What was not tested

- **Real keys from Windows.** The test starts after Windows has translated the key. So these are open: `AltGr` on a German keyboard (it counts as `Ctrl+Alt`), Windows switching the keyboard language with `Alt+Shift`, and graphics drivers that take `Ctrl+Alt` + arrow. `[`, `]` and `\` need AltGr on a German keyboard, and each has another shortcut.
- **How it looks.** Only the state was compared, no pictures were made. So the lines that Alt draws for distances were only counted.
- **Windows dialogs.** The test checked that opening, saving, placing an image and a new window are asked for, not the dialogs themselves.
- **The keys of the library, the prototype and the slideshow.** They are not part of the design window.

## After the fixes

694 tests pass, eight of them new. The steps of all bugs were tried again, and 1,132 new random runs with 45,280 actions found nothing.

A review of the fixes found four mistakes, which are fixed too:

- `Shift+1` and `Shift+2` worked only once if Shift was released before the digit.
- Alt + drag could still leave a copy exactly on its original, beside layers to snap to or at a zoom of 32 and more.
- Guides and the insertion line were shown with Alt while the pointer was still too close for a copy.
- Undo after `Ctrl+G`, `Ctrl+D` and similar commands left nothing selected.

Deleting many layers was slow, because for each one the whole document was searched for instances that need it. Now one search is enough. For 10,000 layers, it takes 32 ms instead of 1 s.

Two older problems were found then and are fixed as well:

- Alt + drag of thousands of layers was slow, because for each copy all copies before it were counted again. With 2,000 layers, a movement takes 34 ms instead of 342 ms, and with 10,000 layers 0.46 s instead of 33 s.
- A deleted component that instances still use stayed selected, although nobody can see it. Undo selects it again.

A second review found four mistakes in these last changes, which are fixed too:

- Connectors, tables and code blocks could snap to crooked places, because the texts inside them counted as layers of their own.
- `N` could select a layer or a slide that was not on the screen. Now the canvas moves there.
- A number that was still being typed in the settings was lost when their key closed them.
- `Ctrl+Shift+=`, which is `Ctrl++` on some keyboards, did not zoom.

After that, 700 tests pass, and 1,102 more random runs with 44,080 actions found nothing.
