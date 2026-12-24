# Test 1: a dashboard made only through the MCP server

**Date:** 2026-12-24
**Tested:** DraftNook 0.1.0, all 29 tools of the MCP server, on the open design "Untitled 2"
**Status:** B1 to B5 are fixed, each with a test. All other points are done as well  
**Builds on:** [update 1](update_01_mcp_server.md)

## Summary

An agent designed "Halcyon", the control room of a tidal power station: a dashboard, a page about a broken turbine and a dialog, each in light and dark. Every layer was made through MCP.

**The server is good enough for real design work.** The dark version of all three screens took one call for the copies and one `set_mode` for each. Nearly all wrong input got an error that says what to do instead.

The test also found **5 bugs**, which are fixed by now, and **2 larger gaps**:

- The worst bug loses changes without an error (B1).
- Agents cannot create variants (G1), so a toggle that really switches is not possible.
- Agents cannot see which properties follow a variable (G2).

**Both gaps are closed by now,** with `create_variants` and the field `bindings`.

![Dashboard, light](images/dashboard_light.png)
![Dashboard, dark](images/dashboard_dark.png)
![Turbine T07, dark](images/turbine_dark.png)

## What is in the design

| Page | Content |
| --- | --- |
| Screens | Dashboard, Turbine T07 and Plan dialog, and a dark copy of each. Two prototype flows |
| Components | KPI card, Turbine, Price row, Button, and a toggle in two states |

Two collections of variables: Theme (Light, Dark) and Density (Comfortable, Compact). Six text styles.

## What works

| Area | Tools | Tested |
| --- | --- | --- |
| Reading | `get_status`, `list_pages`, `get_layers`, `get_selection`, `list_variables`, `list_styles`, `list_components` | `depth` and `skip`. The selection was always empty |
| Pictures | `get_screenshot` | Layer, hidden page, `area`, `scale`, automatic smaller scale for the whole page |
| Layers | `create_layers`, `update_layers`, `move_layers`, `delete_layers`, `duplicate_layers` | Nested layers, a copy of a page, `skip_failed`. Copied links lead to the copies |
| Layout | the same | Row, column, grid with `fr` and spans, spread, absolute, all five pins, limits (except B3) |
| Look | the same | Linear, radial, angular and diamond gradients, all four effects, dashes, a width for each side, rotation, opacity |
| Text | the same | Styles, italic, letter spacing, justified, tabular numbers, emoji, Japanese, Arabic |
| Variables | `set_variables`, `bind_variable`, `set_mode` | Color, number, text, boolean and alias. Modes on a frame, an instance and a page |
| Styles | `set_text_styles` | A changed style changes the texts that use it |
| Components | `create_component`, `create_instance`, `create_instances` | 27 instances with their own texts, colors and sizes. The copy of a component is an instance |
| Import | `import_svg`, `add_image` | Charts, icons, gradients, `<use>`, text in an SVG. `missing` named the pattern that was left out. PNG |
| Export | `export_layer` | SVG and CSS. The CSS has the variables, flexbox and `line-clamp` |
| Prototype | `set_interactions`, `set_flow` | All 8 triggers, all actions except `change_to`, all transitions |
| Pages | `create_page`, `update_page` | Name, place, background from a variable |
| Undo | `undo` | 29 steps in a row removed the whole test page, with its variables |

**Wrong input** never changed anything. Tested: unknown IDs, unknown fields, a color name, a number variable as a color, a negative width, a `javascript:` link, a damaged SVG, a file that is no picture, a component inside itself, deleting a layer of an instance, a target on another page, an unknown key and an unknown mode.

## What did not work

The descriptions show how it was during the test.

### B1. Two updates of the same layer lose a change (high)

- **Try:** `update_layers` with `{id: 438, x: 20}` and `{id: 438, y: 30}` in one call.
- **Result:** `y` is 30, but `x` is still 10. The answer lists the layer twice as changed. The same happens with `padding` and `gap`: the padding is lost.
- **Cause:** `update` in `crates/draftnook-mcp/src/write.rs` calculates every update from the design before the call. Place, limits and layout are each stored as one value, so the second update writes the old rest back.
- **Fixed:** a layer that is listed twice is refused, and the error says to put all properties into one update. The same counts for `inside` of `create_instance`. With `skip_failed`, only the second update fails.

### B2. The last line of a shortened text is moved to the right (medium)

- **Try:** a long text with `width` 328 and `max_lines` 2 or 3.
- **Result:** the last line starts about 4 units too far right, as if it began with a space. One line (`max_lines` 1) is fine.
- **Cause:** cosmic-text 0.19 leaves the space of the line break at the start of the line that it cuts off.
- **Fixed:** `without_blank` in `crates/draftnook-text/src/layout.rs` removes it, also for texts from right to left. The app draws with the same code. A text that has exactly as many lines as allowed is no longer sent through the cutting at all.

![The last line starts too far right. The white box should be 220 wide, see B3.](images/bug_shortened_text.png)

### B3. `min_width` has no effect if all children fill (medium)

- **Try:** a row without a width, `min_width` 220, and one text with `width_mode: fill`.
- **Result:** the frame is 100 wide. `get_layers` still says `width_mode: hug` and `min_width: 220`.
- **Cause:** `sizing` in `crates/draftnook-scene/src/layout.rs` treats such a frame as fixed, because it would have no size otherwise. Fixed sizes ignore limits.
- **Fixed:** with a minimum there is a size, so the frame keeps hugging. This changes such frames in existing designs, also in the app.

### B4. A deleted component still looks alive (low)

- **Try:** delete a component that has an instance.
- **Result:** the answer has its name and box instead of `is_deleted`, and `get_layers` with its ID still shows it. `list_components` and the page no longer do. The instance keeps working, which is good.
- **Fixed:** the answer says `is_deleted`, and all tools treat the component like any other deleted layer. The instance stays.

### B5. The error for a wrong picture names SVG (low)

`add_image` says "Use PNG, JPG, WebP or SVG", but refuses an SVG with "use import_svg". The first text comes from the import crate, which the app uses as well. **Fixed:** the tool has its own text.

## Larger gaps

### G1. No variants (closed)

**Now:** `create_variants` makes a set from components, with a name and values for each.

Components with names like `Toggle/State=On` stay separate. So `set_variant` and `change_to` had nothing to work with, and only their errors could be tested. **The document and the app already know component sets.** Only a tool is missing, such as `create_component_set` with a list of components.

### G2. Bindings are invisible (closed)

**Now:** `get_layers` has the field `bindings`, such as `{"padding": "v3"}`.

After `bind_variable`, `get_layers` shows the number, not the variable: `width: 180`, not `v455`. An agent cannot check its own work, and cannot see that a card already follows a variable. Colors do show their variable. A field `variables: {"width": "v455"}` would be enough.

## What could be better

| # | Point | Proposal |
| --- | --- | --- |
| I1 (done) | The first mode of a new collection is called "Mode 1", and only the error tells it. The guess "Default" failed | Name it in the description of `set_variables` |
| I2 (done, a warning) | An unknown font is accepted and replaced without a word | A warning in the answer, or a `list_fonts` tool |
| I3 (done, only `create_layers` has the full list) | The description of the properties is sent with four tools and costs an agent a lot of context | Shorter texts, or fewer tools with the full list |
| I4 (done, `pictures: false`) | SVG exports with angular or diamond gradients or inner shadows contain whole pictures as Base64. A row of 7 shapes gave a very long answer | An option to leave the pictures out |
| I5 (done, locked layers are refused until they are unlocked) | Locked layers can be changed without a hint | Decide if that is wanted, then say it in the description |
| I6 (done, see A1) | Every KPI needs its unit on the line of the number, which took an extra frame with padding | See A1 |
| I7 (done, see A3) | An instance cannot get another icon, so the navigation could not be a component | Instance swap, see A3 |

## What could be added

**The app can already do these, only MCP cannot:**

| # | Feature | Used for |
| --- | --- | --- |
| A1 (done, `align_y: "baseline"`) | Baseline alignment in rows | Number and unit, price and currency |
| A2 (done, `wrap`) | Rows that wrap | Tags, chips |
| A3 (done, `create_property`, and `values` of an instance) | Component properties: text, visible, swap | Clean instances without IDs of inner layers |
| A4 (done, `underline`, `text_case`, `list`, `paragraph_spacing`) | Underline, upper case, lists, space between paragraphs | Links, longer texts |
| A5 (done, `scroll`, `when_scrolled`) | Scrolling frames, and layers that stay in place | Long tables, fixed headers |
| A6 (done, `set_variable` and `set_mode` as actions) | Setting a variable or a mode in a prototype | A real switch between light and dark |
| A7 (done, new kinds, `mask`, `blend`) | Groups, sections, polygons, masks, blend modes | Order on the canvas, illustrations |

**New ideas:**

- **A8 (done, `find_layers`). Find layers** by name, text, component or variable. Now an agent has to read everything.
- **A9 (done, `check_design`). A design check:** low contrast, cut off texts, colors without a variable, links without a target.
- **A10 (done, `create_chart`). Charts from numbers.** The tide curve had to be calculated outside and sent as an SVG path.
- **A11 (done, `rename_token`, `delete_tokens`, `delete_page`). Rename and delete** variables, styles and pages. An agent cannot clean up what it made, except with `undo`.

## Tested later

- **Playing the prototype.** The user clicked through it in the window, and it works. On a copy of the dashboard, the toggle became a set that switches off and on, in light and dark.

- **By automatic tests:** `get_selection` with a selection, `undo` after a change by the user, JPG and WebP, lists with more than 150 items, exports above 200 KB, decks, boards, and components from a library.
- **Very large designs.** With 86,000 layers, reading and searching took at most a quarter of a second, but `check_design` would have stopped the window for more than 10 seconds. So it now takes at most 2000 layers at a time.

## Limits that stay

- An agent can use library components that are already in the design, but it does not see the others.
- Prototypes with conditions ("if") are shown to agents by name only.
- Layers of a board, such as notes, can be read and moved, but not created.
