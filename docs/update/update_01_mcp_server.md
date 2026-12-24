# Update 1: a more capable MCP server

**Status:** package A is done, merged on 2026-12-24. Package B is done, merged on 2026-12-24. Package C is done, merged on 2026-12-24. Package D is done, merged on 2026-12-24. Package E is done, merged on 2026-12-24. Package F is done, merged on 2026-12-24. The update is complete  
**Based on:** 22 points from the first real design job done by an agent through MCP  
**Features:** MCP-1, MCP-2, MCP-4 in [MVP.md](../../MVP.md), section 6  
**Builds on:** [milestone 23](../milestones/milestone_23.md)

## Summary

An agent built a real board through the MCP server. It worked, but the agent had to redraw screens that already existed, and to build a second set of variables and components for the dark version.

The main finding from the code: **DraftNook itself can already do most of this.** The document and the editor know color modes, duplicating, prototypes, styles, shadows, gradients and grids. The MCP server does not offer them. So this update mostly connects existing parts. Three points need more:

- **7** changes a rule about instances.
- **13** needs tabular figures, which DraftNook does not have anywhere yet.
- **22** asks for versions, which MVP.md has ruled out.

**If only three points are built: 1, 2 and 7.** Color mode alone would have made the separate dark build unnecessary.

## Result of package A

All 7 commits exist. There are five new tools: `set_mode`, `duplicate_layers`, `create_page`, `update_page` and `undo`. `get_screenshot` accepts an `area`, and `update_layers` accepts `skip_failed`.

**Checked** with `examples/marlow.dnk`: an agent creates the page Night, copies three screens to it, sets it to Dark and looks at the result. That takes five calls, and no variable or component is created a second time. All 601 tests pass, 12 of them are new.

**Different from the plan**

- A repeated request is compared as a whole at the end, not only property by property. So it works for all tools.
- An agent can send back exactly what it has read, also for layers inside of an instance. Numbers are rounded when they are read, and the first version of the new error would have refused them.
- `duplicate_layers` lists the old and the new ID of each layer, but not what instances show. This keeps the answer short.
- The picture of a page now has the background of the page. White text of a dark page was invisible before.
- The area of a page counts in the coordinates of the page, because a page has no corner.
- `undo` also takes back several steps in a row, as long as all of them come from agents.

**Limits**

- `undo` does not tell two agents apart. With two of them at the same time, one can take back the step of the other.
- After closing and opening a file, there is nothing left to undo, like for the user.
- A deck has one page, so creating and copying pages is refused there.

**Not checked:** a connection from Claude Code itself with the new tools. The tests use the real server, but a client of their own.

## Result of package B

All 4 commits exist. `create_instance` accepts `props`, `values`, `inside` and `depth`. The new tool `create_instances` does the same for a list. An instance can have its own gap and padding, and its layers their own size, size mode, limits and variables for all of that.

**Checked:** all 607 tests pass, 6 of them new. In the real editor with `examples/marlow.dnk`, the tab bar got another padding, which was reset again, and one tab got a width of its own.

**Different from the plan**

- The list of instances is a tool of its own. One tool with both forms would have had to make `component` optional.
- The mistake with the width of 100 was also in the app, when placing, pasting or duplicating. The fix is in the editor, so both have it.
- Gap and padding are the only parts of a layout that an instance keeps. If the component changes its direction or alignment, that still arrives.
- "Remove auto layout" is off for instances now. It could not work there, but changed the size mode.

**Limits**

- Width and height are stored together, and so are gap and padding. An instance with its own width no longer follows a new height of its component, until "size" is reset.
- Layers in an instance cannot be moved. So dragging a left or top handle makes them grow, but outside of a layout their corner stays.
- Several layers or a group in an instance cannot be resized with the mouse, because that would have to move them.
- Without an auto layout around it, a frame that hugs its content and is attached to both sides can get another size than the wanted one.

**Not checked:** a connection from Claude Code itself, and components of a library.

## Result of package C

All 4 commits exist. There is no new tool, only new properties for `create_layers`, `update_layers` and the instances. What `get_layers` returns contains them too.

| Point | Properties |
|---|---|
| 12 | `radius` with one or four numbers |
| 13, first step | `italic`, `letter_spacing`, `max_lines` |
| 14 | `stroke_width` with one or four numbers, `stroke_position`, `stroke_dashes` |
| 16 | `min_width`, `max_width`, `min_height`, `max_height`, `absolute`, `pin_x`, `pin_y` |
| 17 | `layout: "grid"`, `columns`, `rows`, `row_gap`, `cell` |

**Checked:** all 611 tests pass, 4 of them new. A gallery, a card with a badge and a bottom sheet were created through the server and looked at in the real editor.

**Different from the plan**

- An empty `cell` puts a layer into the next free cell again.
- A pinned layer in a new frame that hugs its content was in the wrong place at first, because its place belongs to the saved size of the frame. Now the real size is found out in a draft and saved.

**Limits**

- Dashes have no effect together with four stroke widths. That is the same in the app.
- If a layer has several strokes, a change keeps only the first one, like before.
- Limits only work for sizes that hug or fill, like in the app.
- New frames hide what sticks out, so a badge over the edge of its card needs `clip: false`.
- `bind_variable` sets all four corners or sides, not a single one.

**Not checked:** a connection from Claude Code itself.

## Result of package D

All 3 commits exist.

- **Effects (6):** the property `effects` has drop shadows, inner shadows, layer blurs and background blurs. Glass, noise and texture are named, and only an empty list removes them.
- **Gradients (15):** `fill` accepts and shows linear, radial, angular and diamond gradients. Linear ones have an `angle` like in CSS.
- **Text styles (5):** the new tools `set_text_styles` and `list_styles`, and the property `text_style`.

**Checked:** all 617 tests pass, 6 of them new. Two cards with a gradient, a shadow and text styles were created through the server and looked at in the real editor, one in Light and one in Dark.

**Different from the plan**

- `list_styles` also shows the values of styles for fills and effects. For other styles than those for texts, `get_layers` names the ID.
- `text_style` together with a font size is only an error if the size differs from that of the style. Otherwise, agents could not send back what they have read.

**Limits**

- If a layer changes its proportions later, the angle of its gradient changes too, like in the app. Only new layers keep the angle until they have their real size.
- Strokes have no gradients for agents.
- A gradient that somebody moved by hand, or one with an opacity, stays "fill with gradient".
- Agents cannot rename or delete styles, and cannot create styles for fills and effects.
- An automatic line height cannot be restored after another one was set.

**Not checked:** a connection from Claude Code itself, and styles of a library.

## Result of package E

All 4 commits exist, and one more that was not planned.

- **SVG (11):** the tool `import_svg` turns the text of an SVG into a frame with paths. Their colors can be changed, also to variables. `missing` names what DraftNook cannot show.
- **Images (11):** the tool `add_image` takes a PNG, JPG or WebP as Base64, up to 10 MB. A request can have 14 MB now instead of 4 MB.
- **Prototype links (3):** the tools `set_interactions` and `set_flow`. `get_layers` shows the interactions, and `list_pages` the starts.
- **Export (22):** the tool `export_layer` answers with SVG or CSS. For CSS, `pictures` names the layers that have to be exported as SVG as well.
- **Not planned:** the tests showed that a small SVG file with very deep groups could end the whole program. Files are now read with a larger stack, which also protects the import in the app.

The MCP crate uses the import crate now, so the table in MVP.md has changed.

**Checked:** all 627 tests pass, 10 of them new. They cover broken, huge and deeply nested SVG files, links to files of the user, wrong Base64 and addresses that are not web pages. A chart, an icon with the color of a variable, a picture and three connected screens were created through the server and looked at in the real editor. The clicks from screen to screen were checked by a test with the real player, not by hand.

**Different from the plan**

- An interaction has a list `actions` instead of one action, because the document stores a list too. `transition` is an object with `kind`, `from`, `easing` and `duration`.
- Actions without a target, which the user has not finished yet, are named like conditions, and are not overwritten either.
- Every target must be possible: a screen on the same page, or a variant. A link that leads nowhere is an error.

**Limits**

- An SVG can have 1000 layers in one request, like `create_layers`.
- An export above 200 KB is refused. Usually, that is an SVG with a photo inside.
- In an exported SVG, texts stay texts and need their font.
- Paths with single points cannot be read or changed by agents.
- Changes of variables, modes and conditions in a prototype are up to the user.

**Not checked:** a connection from Claude Code itself. Whether an agent can send a large picture depends on the agent, because it has to write the Base64 by itself.

## Result of package F

All 4 commits exist. The app calls the feature "Tabular numbers".

- **Document and text:** `TextContent` has the optional field `tabular_numbers`, which turns on the font feature `tnum`. cosmic-text supports font features, and the built-in Inter has these digits. Old files open as before.
- **Inspector:** a button next to the lists in "Typography", and a line in dev mode.
- **Exports:** PDF, and SVG with outlines, use the glyphs of the canvas. SVG with real text and all ten code languages ask for the digits, for example with `tabular-nums` in CSS.
- **Agents:** the property `tabular_numbers`.

**Checked:** all 631 tests pass, 4 of them new. `111` and `888` have the same width, and so has every other digit. PDF and SVG files were compared with the canvas, and two columns of prices were looked at in the real editor.

**Limits**

- A font without such digits ignores the setting, and the app does not say so.
- It belongs to the text and not to a text style, like italic.

**Not checked:** the code for SwiftUI, Compose and Flutter in a real project, and an SVG with real text in a browser.

## Overview

"Exists" means that the document or the editor can do it today and only the MCP server is missing. Size: S is a few lines, M is one commit with new types, L is several commits or a new capability.

| # | Point | Today | Size | Package |
|---|---|---|---|---|
| 1 | Color mode for frames and pages | Exists | S | A |
| 2 | Duplicate frames, components, pages | Exists | S | A |
| 3 | Prototype links | Exists | L | E |
| 4 | Create, rename, reorder pages | Exists | S | A |
| 5 | Text styles | Exists | M | D |
| 6 | Shadows and effects | Exists | M | D |
| 7 | Size and padding inside instances | Blocked on purpose | M | B |
| 8 | `create_instance` with changes | Missing in MCP | M | B |
| 9 | Fill-width instances start 100 wide | Bug, reproduced | S | B |
| 10 | Shorter answer of `create_instance` | Missing in MCP | S | B |
| 11 | Images and vector paths | Exists | L | E |
| 12 | A radius for each corner | Exists | S | C |
| 13 | Letter spacing, truncation | Exists | S | C |
| 13 | Tabular figures | Missing everywhere | L | F |
| 14 | Stroke sides, dashes, position | Exists | S | C |
| 15 | Gradients | Exists | M | D |
| 16 | Minimum, maximum, free position in a layout | Exists | S | C |
| 17 | Create grids | Exists | M | C |
| 18 | Apply the rest if one change fails | Missing in MCP | M | A |
| 19 | One error for two cases | Bug, reproduced | S | A |
| 20 | `clip` is not shown | On purpose, but confusing | S | A |
| 21 | Screenshot of an area | Missing in MCP | S | A |
| 22 | Undo | Exists | S | A |
| 22 | Export | Exists | M | E |
| 22 | Versions | Ruled out in MVP.md | – | – |

## Rules for every point

- All changes go through `write::commit`, like today. One request stays one undo step, and the user sees what the agent did.
- What `get_layers` returns must be accepted by `create_layers` and `update_layers`. The test `layers_accept_what_was_read` checks this, and each new property is added to it.
- New properties are optional. Requests that work today keep working.
- Every word in a tool description costs the agent time. Prefer a new property over a new tool.
- The file format stays the same, except for tabular figures (13), which would add one optional field.

Most changes are in `crates/draftnook-mcp/src`: `tools.rs` lists the tools, `props/mod.rs` has the properties and how they are read, `props/change.rs` applies them, `write.rs` changes layers, `system.rs` has components and variables, and `read.rs` creates the answers.

---

## Missing tools

### 1. Color mode

**Problem:** an agent cannot set a frame or a page to Light or Dark. That is why the dark board has duplicate variables and components.

**Today:** frames have `Prop::Mode`, pages have `PageProp::Mode`, and the inspector uses both. `set_variables` can already create the modes, but nothing can choose one.

**Proposal:** a tool `set_mode`, because it works for pages and layers, and a property would only cover layers.

```json
{ "id": "12", "collection": "Theme", "mode": "Dark" }
```

- `id` is a frame or a page such as `p1`.
- Without `mode`, the frame follows its parent again, and a page uses the first mode.
- An unknown name is an error that lists the names that exist.
- `get_layers` and `list_pages` show the chosen modes, such as `"modes": { "Theme": "Dark" }`.

**Done when:** a copy of a light screen becomes dark with one call, without a new variable or component. A frame inside of it can still choose Light.

**Also in this package:** `list_variables` names collections and modes only next to each variable. That is enough, so it stays.

### 2. Duplicate

**Problem:** there is no way to copy a frame, a component or a board, so everything was drawn again.

**Today:** `Editor::copy_of` returns a complete copy with new IDs. `create_instance` already uses it. `Editor::duplicate_page` copies a page.

**Proposal:** a tool `duplicate_layers`.

```json
{ "ids": ["12", "15"], "parent": "p2", "x": 1200, "y": 0 }
```

- Without `parent`, each copy goes right in front of its original.
- `x` and `y` move all copies by this distance, so that their arrangement stays.
- The answer has the old and the new ID of each layer. An agent needs this to go on with the copy.
- A page ID copies the whole page, with its layers and modes. Such a request has only this one ID and no `parent`.

**To know:**

- A copied component becomes an *instance*, like in the app. The description has to say so. An independent component needs one more step that does not exist yet: detaching it. Leave that out until somebody needs it.
- Links between copied layers should lead to the copies. `copies_of` does this for several layers at once, but it is only visible inside the editor crate, so it has to become public.
- `duplicate_page` also shows the new page to the user. An agent should not move the view, so that part has to be separate.
- The limit of 1,000 layers for one request counts here, too.

**Done when:** a screen with 60 layers is copied with one call, looks the same in a screenshot, and one undo removes it.

### 3. Prototype links

**Problem:** links between screens cannot be created, read or changed.

**Today:** layers store a list of interactions (`Prop::Interactions`): a trigger, and actions that run one after the other. Starting points are flows of the page (`PageProp::Flows`).

**Proposal, first step:** only what most prototypes consist of.

```json
{
  "id": "31",
  "interactions": [
    { "trigger": "click", "action": "navigate", "target": "48",
      "transition": "smart", "duration": 300 }
  ]
}
```

- A tool `set_interactions` replaces the list of one layer. An empty list removes all links.
- Triggers: `click`, `hover`, `press`, `drag`, `mouse_enter`, `mouse_leave`, `key` with its keys, `delay` with milliseconds.
- Actions: `navigate`, `back`, `scroll_to`, `open_overlay`, `swap_overlay`, `close_overlay`, `open_link`, `change_to`.
- Transitions: `instant`, `dissolve`, `move`, `push`, `slide`, `smart`, plus side, easing and duration.
- `get_layers` shows the interactions of a layer.
- A tool `set_flow` names a screen as a starting point.

**Second step, only if needed:** `set_variable`, `set_mode` and conditions. They contain formulas and lists inside lists. Until then, `get_layers` names them, and `set_interactions` refuses to replace a list that contains one. Otherwise an agent would delete them without noticing.

**Done when:** an agent connects three screens, and they work in the presentation.

### 4. Pages

**Problem:** pages can be listed, but not created, renamed or moved.

**Today:** the editor has `add_page`, `rename_page` and `move_page`. The operations below them (`InsertPage`, `SetPage`, `MovePage`) can go through `commit` directly.

**Proposal:** two tools.

- `create_page` with `name` and an optional `index`. The answer has the ID.
- `update_page` with `id` and optional `name`, `index` and `background`.

**To know:** `Editor::add_page` also shows the new page. The tool should not do that, because the user may be working on another one. So it uses `InsertPage` itself.

**Not included:** deleting pages. Nobody asked for it, and it is the change with the largest damage. The user can do it in the app.

**Done when:** an agent creates the pages Light and Dark, puts them in order, and the user's view stays where it was.

### 5. Text styles

**Problem:** text styles cannot be created or applied.

**Today:** styles exist for fills, texts, effects and layout guides. A text style has a font, weight, size, line height and letter spacing. `get_layers` only says "uses styles", without a name.

**Proposal:**

- `list_styles` returns ID, kind, name and values. IDs start with `s`, like `v` for variables.
- `set_text_styles` creates and changes styles by their name, like `set_variables` does. The same call can hold a whole type scale.
- A property `text_style` with the ID of the style, or `none`. With `none`, the text keeps its look.

**To decide while building:** what happens if a request contains both `text_style` and `font_size`. Proposal: an error that names both, because one of them would be lost without a word.

**Done when:** one call creates the styles Title, Body and Caption, a second one applies them, and a change of Title changes all texts that use it.

**Later:** styles for fills and effects. They use the same tools once 6 and 15 exist.

### 6. Shadows and effects

**Problem:** there is no property for them. `get_layers` only shows a number, such as "2 effects".

**Today:** drop shadow, inner shadow, layer blur, background blur, glass, noise and texture (`EffectKind`).

**Proposal:** a property `effects`, a list from back to front.

```json
"effects": [
  { "kind": "drop_shadow", "x": 0, "y": 8, "blur": 24, "spread": 0, "color": "#0000001F" },
  { "kind": "background_blur", "blur": 20 }
]
```

- First step: both shadows and both blurs. These are what user interfaces need.
- Colors accept the ID of a variable, like `fill`.
- The list replaces all effects of the layer. If the layer has glass, noise or texture, `extras` names them, and replacing them is an error unless the list is empty.

**Done when:** a card gets a soft shadow whose color changes between Light and Dark.

---

## Instances

### 7. Size and padding inside an instance

**Problem:** width, padding and position of layers inside an instance are ignored or rejected.

**Checked:** a small test with an instance shows both behaviors.

| Change | Result |
|---|---|
| Width or fill mode of a layer inside | Error |
| Padding, also of the instance itself | Error |
| Position, rotation or name of a layer inside | Error |
| Position **and** fill in one request | **Success, but only the fill changed** |
| Width of the instance itself | Works |
| Text, fill, visibility | Works |

The fourth line is the most dangerous one: the agent believes that both have worked.

**Why:** the function `split` in `crates/draftnook-editor/src/components/instances.rs` decides what an instance can store. It drops size, position and layout, because "the place and the name of a layer belong to the component". So this is a rule and not an accident. It is the same for the mouse.

**Proposal:**

1. Always tell the truth, even if the rule stays: a property that an instance cannot store is an error with the name of the property and the way out. Example: `padding: comes from the component "Card". Change the component, or make a variant.`
2. Allow size, size mode and limits of layers inside, and padding and gap of all layers. They fit into an auto layout, so the rest moves along.
3. Keep position, rotation, name and order with the component. An instance with its own arrangement no longer follows its component in a way that anybody can predict. If the frame has a layout, a position has no effect anyway.

**To know:**

- This also changes the app: the inspector would offer these fields for instances. It has to show them as changed, and "Reset" has to work for them.
- `split` also blocks variables for gap, padding and inner sizes. That must follow the same new rule.
- Layers without an auto layout follow their constraints when an instance is resized. Test what wins if such a layer also has its own size.
- Older versions of DraftNook can read such a file, because an override already stores any property. Check with `tests/files/v1.dnk` that old files stay the same.

**Decision for you:** whether part 2 is right. It makes instances more flexible, but designs less uniform. Part 1 is right in any case and can come first.

**Done when:** an agent sets the padding of one instance, a change of color in the component still reaches it, and no request reports success for something that was dropped.

### 8. `create_instance` with changes

**Problem:** it accepts no width, name, text or color. Each instance needs a second call.

**Today:** the fields are `component`, `parent`, `index`, `x` and `y`. A second difficulty: the agent only learns the IDs of the layers inside from the answer, so it cannot prepare the second call.

**Proposal:**

```json
{
  "component": "40", "parent": "12",
  "props": { "name": "Save", "width": 200 },
  "values": { "State": "Hover" },
  "inside": [ { "id": "42", "props": { "text": "Save" } } ]
}
```

- `props` are the same as in `update_layers`, for the instance itself.
- `values` chooses the variant, like `set_variant`.
- `inside` changes layers inside. Its IDs are those of the layers *in the component*, because the agent knows them already.
- The tool accepts a list `instances`, so that a table with 20 rows is one request and one undo step. `component`, `parent`, `index`, `x` and `y` keep working on their own.

**To know:** the instance has to be in the document before its content can be changed, but everything must stay one undo step. The path of an override is a list of component IDs, so the overrides can be written into the new instance before it is inserted.

**Done when:** three buttons with their own labels are created with one call, and one undo removes them.

### 9. Fill-width instances start 100 wide

**Problem:** an instance of a component that fills its parent is 100 wide, not as wide as the component.

**Checked:** reproduced. A bar with `width_mode: fill` and a height of 48 lies in a column that is 340 wide.

| Where | Width of the instance |
|---|---|
| In the column | 340, correct |
| Directly on the page | **100**, expected 340 |

**Why:** the real width of such a component comes from its layout. The saved width is still the standard value of 100 that `create_layers` gave it. On a page, nothing stretches the instance, so the saved value counts.

**Proposal:** if the new parent has no auto layout, `create_instance` uses the visible size of the component (`Document::measured`) in every direction that is set to fill, as a fixed size. Check whether dragging a component from the Assets panel has the same mistake. If so, the fix belongs into the editor, and both use it.

**Done when:** the instance on the page is 340 wide, and the one in the column still fills it.

### 10. Shorter answers

**Problem:** `create_instance` always returns all layers inside. For whole screens, this is very long.

**Today:** `outcome` in `read.rs` has a switch: all levels or none. `set_variant` and `create_layers` also return all levels.

**Proposal:** an optional `depth` for `create_instance`, `set_variant` and `create_layers`. The default for instances is 1. Deeper layers appear as `child_count`, like in `get_layers`. `create_layers` keeps all levels as its default, because the agent needs these IDs.

**To know:** the shorter default changes today's answer. With `inside` from point 8, an agent rarely needs the IDs any more.

**Done when:** adding a screen with 200 layers returns a few lines.

---

## Missing layer properties

### 11. Images and paths

**Problem:** icons and charts had to be built from lines and rectangles.

**Today:** the document has both. `draftnook-import` reads SVG, PNG, JPG and more, and checks what it reads.

**Proposal, in two parts:**

- **SVG:** a tool `import_svg` with `parent`, `x`, `y` and the text of the SVG. An agent can write SVG well, so this solves icons and charts at once. The result are normal paths whose color can be changed.
- **Images:** a tool `add_image` with the content as Base64, which creates a rectangle with this picture.

**Security:** no file paths and no web addresses. MCP-4 limits access to the open document, and a path would let an agent read any file of the user. The existing checks of the import against broken and huge files stay in place, and the size of a request needs a limit that fits images. Add both to `tests/attacks.rs`.

**To know:** the MCP crate may not use `draftnook-import` so far. The table in MVP.md, section 3.2, needs that change.

**Left out:** a path with single points as a property. SVG covers it.

**Done when:** an agent adds a line chart and an icon from SVG and colors the icon with a variable.

### 12. A radius for each corner

**Problem:** all corners share one radius, so a bottom sheet cannot be round only at the top.

**Today:** `corner_radii` has four values. `Props::of` leaves the radius out if they differ, so the agent does not even learn that there are some.

**Proposal:** `radius` accepts a number or four numbers: top left, top right, bottom right, bottom left. Reading returns four numbers only if they differ.

**Also useful:** `bind_variable` sets all four at once. Single corners can wait.

**Done when:** `"radius": [24, 24, 0, 0]` creates a bottom sheet and is read the same way.

### 13. Text details

**Problem:** no tabular figures, letter spacing or truncation.

**Today:** letter spacing, the maximum number of lines with "…", italic, case, underline, lists and the vertical alignment exist in `TextContent`. Tabular figures do not exist anywhere in DraftNook.

**Proposal, first step:** the properties `letter_spacing` (in percent of the size, like in the app) and `max_lines`. A `max_lines` of 0 shows everything again. Add `italic` in the same commit, because it is one more line.

**Second step, separate:** tabular figures. They need

- an optional field in the document,
- the font feature `tnum` in `draftnook-text`,
- a switch in the inspector,
- the same result in the SVG, PDF and CSS export.

First check in a small test whether cosmic-text can turn on a font feature and whether the built-in Inter contains it.

**Done when:** a long title ends with "…" after one line. For the second step: `111` and `888` have the same width.

### 14. Strokes

**Problem:** strokes only have a color and a width.

**Today:** `Stroke` also has a position, dashes, four side widths, line ends and corners. `extras` only says "stroke is not inside". Setting `stroke_width` removes different sides, and setting `stroke` puts the stroke back inside.

**Proposal:**

- `stroke_width` accepts a number or four numbers: top, right, bottom, left. This gives a divider with `[0, 0, 1, 0]`.
- `stroke_position`: `inside`, `center`, `outside`.
- `stroke_dashes`: `[length, gap]`, or an empty list for a solid line.
- Changing only the color keeps everything else.

**Done when:** a row has a line only at the bottom, a drop area has a dashed border, and both are read back the same.

### 15. Gradients

**Problem:** a layer can only have one plain color.

**Today:** `Paint::Gradient` exists with several kinds. `get_layers` says "fill with gradient".

**Proposal:** `fill` also accepts an object.

```json
"fill": {
  "gradient": "linear", "angle": 135,
  "stops": [ { "at": 0, "color": "v3" }, { "at": 1, "color": "#7C3AED" } ]
}
```

- Colors can be variables.
- `angle` is what an agent expects from CSS. The document stores two points, so reading has to calculate the angle back. A gradient that does not fit (moved or stretched by hand) stays as "fill with gradient".

**Left out:** several fills on top of each other. A second layer does the same.

**Done when:** a card with a gradient from two variables looks right in Light and Dark.

### 16. Limits and free position

**Problem:** no minimum or maximum sizes, and nothing can be placed freely inside a layout.

**Today:** `Prop::Limits` and `Prop::Absolute` exist.

**Proposal:** `min_width`, `max_width`, `min_height`, `max_height`, and `absolute: true` for a layer that its layout ignores. Then `x` and `y` count again. The description of `x` has to say so.

**To know:** the properties need a way to remove a limit. Proposal: 0 for both minimum and maximum, with this explained in the description. The position in relation to the edges (constraints) decides what an absolute layer does when its parent grows. Without it, a badge in the upper right corner stays at the wrong place. So `pin_x` and `pin_y` belong into the same commit.

**Done when:** a badge sits in the upper right corner of a card with a layout and stays there when the card becomes wider.

### 17. Grids

**Problem:** grids can be read, but not created.

**Today:** `layout: "grid"` returns "a grid can only be created in the app". The document has columns, rows, a gap for rows, and cells for each layer.

**Proposal:**

- `layout: "grid"` together with `columns`, such as `["1fr", 200, "hug"]`, or only a number for equal columns.
- `rows` works the same and is optional. Without it, rows are created as needed.
- `row_gap` next to `gap`, which lies between columns.
- For the children: `cell` with `[column, row, column span, row span]`, counted from 0. Without it, a child gets the next free cell.

**To know:** `get_layers` currently shows only the word `grid`. Without its columns, an agent cannot copy a grid. So reading and writing belong together.

**Done when:** an agent creates a gallery with three equal columns and one picture that covers two of them.

---

## Feedback and errors

### 18. Apply the rest

**Problem:** one change that fails cancels the whole call of `update_layers`.

**Today:** that is on purpose, and the description says so. Half a change is worse than none in many cases, so it stays the default.

**Proposal:** `"skip_failed": true` for `update_layers`. The answer then has two lists:

```json
{ "changed": [ … ], "failed": [ { "id": "31", "error": "radius: only frames …" } ] }
```

If everything fails, it is an error, and there is no undo step.

**To know:** some errors only appear when everything is applied together (`try_commit`). These still cancel the call. Trying every layer on its own would create many undo steps, so do not do that.

**Done when:** 19 of 20 changes arrive, the answer names the one that failed, and one undo takes all 19 back.

### 19. An error for two cases

**Problem:** "Everything is like this already, or cannot be changed here" means two different things and names no layer.

**Checked:** both cases return the same text. It comes from `commit` in `write.rs`, which only notices that nothing has changed. The opposite also happens: setting `clip: true` on a frame that already has it counts as a change.

**Proposal:**

- **Already like this:** not an error. The answer is the normal one, so an agent can repeat a request safely.
- **Not possible:** an error with the layer, the property and the reason, such as `Layer 31 "Label": width comes from the component "Button"`.
- Compare the properties with the layer *before* creating operations. Then nothing equal is sent, and no empty undo step appears.

This is the same check that point 7 needs, so both are built together.

**Done when:** repeating a request succeeds without an undo step, and every refusal names a layer and a property.

### 20. `clip` is not shown

**Problem:** `get_layers` does not show `clip`, even on frames where it was set.

**Checked:** new frames clip by default. `Props::of` leaves out what is normal, so it only shows `clip: false`. The value was saved correctly.

**Proposal:** always show `clip` for frames. It is the only hidden default that surprises, because in other tools and in CSS the normal value is the opposite. Also add one sentence to the description of `get_layers`: "Properties with their normal value are left out." This explains `opacity`, `visible` and the others.

**Done when:** every frame shows `clip`.

### 21. Screenshots of an area

**Problem:** the board with 3440 × 17632 came back about 390 wide and was not readable.

**Today:** the longer side is limited to 2,000 pixels (`MAX_SIDE` in `screenshot.rs`): 3440 × 2000 / 17632 = 390. The limit makes sense, because a large picture costs an agent a lot.

**Proposal:**

- `area` with `[x, y, width, height]`, counted from the upper left corner of the layer or page. The limit then counts for the area only.
- The answer also says in a sentence which scale was used and what the size of the whole is. So the agent notices that a picture was made smaller, and can ask for parts.

**To know:** the page background is missing in the picture today. This is worth checking when a dark board is captured, because white text on nothing is not readable.

**Done when:** an agent looks at the board in readable parts.

### 22. Undo, versions, export

**Undo: build it.** The editor has `Command::Undo`. A tool `undo` takes back the last step, but **only if it was made by an agent through this connection**. Otherwise an agent could remove what the user has just done. `design.editor.position()` tells whether something has changed since the last request of the agent. The answer says what was undone. `redo` is not needed: the agent can send its request again.

**Export: build it later.** `draftnook-export` creates PNG, JPG, SVG, PDF and code, and the MCP crate already depends on it. A tool `export_layer` with `id` and `format` returns the content in its answer. It does not write files, because of MCP-4. Useful first formats are `svg` and `css`, which are text. For PNG, `get_screenshot` exists.

**Versions: not planned.** MVP.md lists version history as "Not chosen. Undo and crash recovery remain". A copy of the page (points 2 and 4) is a good replacement before a large change. If you want real versions, that is a decision for MVP.md and not for the MCP server.

**Done when:** an agent takes back its own last step, and is refused if the user has changed something since.

---

## Order

Each package can be used on its own. Inside a package, each line is one commit.

### Package A: fast work and clear answers (done)

Solves 1, 2, 4, 18, 19, 20, 21 and undo from 22. The greatest benefit for the least work.

| # | Commit | Points |
|---|---|---|
| 1 | `mcp: tell what could not be changed` | 19, and part 1 of 7 |
| 2 | `mcp: choose a color mode` | 1 |
| 3 | `mcp: duplicate layers and pages` | 2 |
| 4 | `mcp: create and change pages` | 4 |
| 5 | `mcp: capture an area` | 21 |
| 6 | `mcp: show clip, skip failed updates` | 18, 20 |
| 7 | `mcp: undo the last step of an agent` | 22 |

### Package B: instances (done)

| # | Commit | Points |
|---|---|---|
| 1 | `mcp: keep the width of filling components` | 9 |
| 2 | `mcp: create instances with their changes` | 8, 10 |
| 3 | `editor: sizes and padding inside instances` | part 2 of 7, after your decision |
| 4 | `app: show and reset them in the inspector` | 7 |

### Package C: simple properties (done)

| # | Commit | Points |
|---|---|---|
| 1 | `mcp: corners and strokes` | 12, 14 |
| 2 | `mcp: text details` | first step of 13 |
| 3 | `mcp: limits and free positions` | 16 |
| 4 | `mcp: grids` | 17 |

### Package D: looks (done)

| # | Commit | Points |
|---|---|---|
| 1 | `mcp: shadows and blurs` | 6 |
| 2 | `mcp: gradients` | 15 |
| 3 | `mcp: text styles` | 5 |

### Package E: larger tools (done)

| # | Commit | Points |
|---|---|---|
| 1 | `mcp: import SVG` | 11 |
| 2 | `mcp: add images` | 11 |
| 3 | `mcp: prototype links` | 3 |
| 4 | `mcp: export layers` | 22 |

### Package F: tabular figures (done)

The second step of 13. It touches the document, the text engine, the inspector and three exports, so it is a small project of its own.

## Decisions for you

| Question | Recommendation |
|---|---|
| May instances have their own inner sizes and padding (7)? | Yes for size, padding and gap. No for position, name and order |
| Should `create_instance` return less by default (10)? | Yes, one level |
| Should a repeated request succeed (19)? | Yes |
| Should versions be added (22)? | No, copy the page instead |

## How to check the update

**Tests:** each point gets one in `crates/draftnook-mcp/tests`: `reading.rs`, `writing.rs` or `system.rs`. Everything that accepts files or large content also gets one in `attacks.rs`.

**The real test at the end:** repeat the job that led to this list.

1. Build one light screen with a component, a gradient, a shadow and an icon.
2. Duplicate it and set the copy to Dark.
3. Change the text and the width of two instances.
4. Connect both screens with a link.
5. Look at the result in readable parts.

This has to work **without a second set of variables or components**. Count the calls that an agent needs, and compare the number after each package.

## What was checked for this document

- All 22 points were compared with the code on 2026-12-24.
- Points 7, 9, 19 and 20 were reproduced with a temporary test against the real server.
- The width in point 21 was calculated from the limit in the code. It matches what you saw.
- Not checked: whether cosmic-text and the built-in Inter support tabular figures (13), whether the Assets panel has the same mistake as point 9, and the size limit for requests with images (11).
- The sizes S, M and L are estimates from reading the code.
