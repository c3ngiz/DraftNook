# Update 2: a new design with a dark and a light theme

**Status:** all five packages are built, with the recommendations for the decisions  
**Based on:** the design "DraftNook redesign", read through the MCP server on 2026-12-24, and the code of commit `6776def`  
**Changes in** [MVP.md](../../MVP.md): section 5 (interface design system), and "Interface look" in the table of decisions  
**Builds on:** [update 1](update_01_mcp_server.md) and [test 2](test_02_mcp_redesign.md), in which the design was made

## Summary

The design shows three screens of DraftNook, each in dark and light: the editor, a panel for agents, and the library. It keeps the warm graphite and the amber of today. Four things are new:

1. **A light theme**, and a button to switch.
2. **Amber gets rare.** It only marks the tool in use and the one main action. Open panels, selected rows and checkboxes become neutral.
3. **Teal for the canvas.** Selection, handles and names of variables are teal and not orange-brown.
4. **A panel for agents.** It shows what they changed and takes it back.

The main finding from the code: **the colors are the easy part.** All of them are in one table in `tokens.rs`, so the light theme is a second table. The work is in what the design does not show:

- **A page has its own background color, which is saved in the file.** The dark theme cannot simply make the canvas dark. On a canvas of the other theme, the new selection color is too weak (point 4).
- **Amber is too weak as a line on a light panel.** Focus rings and drop marks need another color (point 3).
- **Many screens have no design**, such as dialogs, menus, boards and decks (see "What the design does not show").

**If only one package is built: A.** It brings both themes, and everything else can follow later.

![Editor, dark](images/redesign_editor_dark.png)
![Editor, light](images/redesign_editor_light.png)
![Agent panel, dark](images/redesign_agents_dark.png)
![Library, dark](images/redesign_library_dark.png)
![Library, light](images/redesign_library_light.png)

For comparison, [the editor before the update](images/editor_before.png).

## What is in the design

| Page | Content |
|---|---|
| Screens | Editor, Agents and Library, 1440 × 900 each, in dark and light. Two prototype flows |
| Components | Six sets with variants, 38 icons, 12 sample thumbnails |

One collection of variables, Theme (Dark, Light), and six text styles. `check_design` finds no problem on any of the six screens.

![Components](images/redesign_components.png)

### Colors

| Variable | Dark | Light | Today in `tokens.rs` |
|---|---|---|---|
| `surface/app` | `#1B1A18` | `#EAE7E1` | the same |
| `surface/panel` | `#242321` | `#FAF8F5` | the same |
| `surface/field` | `#302E2B` | `#EFECE6` | the same |
| `surface/selected` | `#403C37` | `#E0DBD1` | **new**, today amber with 25% |
| `border/subtle` | `#393632` | `#DFDAD1` | the same |
| `border/strong` | `#7E7A73` | `#857F75` | the same |
| `text/primary` | `#F2F0EC` | `#1F1D1A` | the same |
| `text/muted` | `#A8A49C` | `#625C53` | the same |
| `accent/fill` | `#F2A33A` | `#F2A33A` | the same, `accent` |
| `accent/on` | `#1B1A18` | `#1B1A18` | the same, `text_on_accent` |
| `canvas/background` | `#151412` | `#E4E2DD` | always `#E4E2DD` |
| `canvas/text` | `#A8A49C` | `#4F4A43` | `#393632` |
| `canvas/selection` | `#4DB6A6` | `#0B665F` | `#AD4F08` |
| `canvas/on-selection` | `#10201D` | `#FFFFFF` | **new**, today `text_primary` |
| `canvas/component` | `#B794F6` | `#6D28D9` | always `#6D28D9` |
| `status/danger` | `#F47C6C` | `#B42318` | the same |
| `status/success` | `#6CC08B` | `#1E7A45` | the same |
| `shadow/float` | `#00000066` | `#3A2F1F2E` | **new** |

"The same" is about the dark value. So nearly all of the dark theme exists already.

The 13 variables that start with `sample/` only color the example phones and thumbnails. They do not belong in the app, except for the white of the handles (`sample/paper`).

**Missing in the design, but used by the app:** `accent_hover`, `canvas_guide`, and a color for focus rings. Points 1 and 3 propose values.

### Text

| Style | Size / line | Weight | Used for | Today |
|---|---|---|---|---|
| `heading/screen` | 22 / 28, spacing −1% | 600 | Title of the library | 16 |
| `body/large` | 14 / 20 | 600 | File, selected layer, title of a panel | 12 or 13 |
| `heading/section` | 12 / 16 | 600 | Sections, the main button | 12 |
| `body/medium` | 12 / 16 | **500** | Buttons, tabs, selected rows | 600 or 400 |
| `body/regular` | 12 / 16 | 400 | Everything else | 12 |
| `caption` | 11 / 14 | 400 | Times, hints | 11 |

### Sizes

| Part | Design | Today |
|---|---|---|
| Rail | 52 wide, buttons 36 × 36 | 56 wide, buttons 28 × 28 |
| Left panel | 248 | 240, can be 200 to 320 |
| Inspector | 272 | 240, can be 200 to 320 |
| Places in the library | 232 | 220 |
| Toolbar | buttons 36, padding 6, radius 14, a shadow | buttons 40, padding 4, radius 12, no shadow |
| Row, field | 28 high, radius 6 | 28 high, radius 4 |
| Button with text | 32 high, radius 6, with an icon | 28 high, radius 4, without an icon |
| Segmented control | radius 8 outside, 6 inside | radius 4 |
| Card | picture 5 : 3, radius 10, gaps 20 and 28 | picture 4 : 3, radius 8, gaps 16 |
| Icons in rows | 16 | 12 |

## Overview

Size: S is a few lines, M is one commit with new types, L is several commits. "Exists" means that the app can do it and only the look changes.

| # | Point | Today | Size | Package |
|---|---|---|---|---|
| 1 | Colors for both themes | Dark exists | M | A |
| 2 | Switch the theme | Missing | M | A |
| 3 | Lines and focus rings in light | Would be too weak | S | A |
| 4 | Marks on the canvas | Would be too weak | M | A |
| 5 | Neutral selection, amber only twice | Exists in amber | S | B |
| 6 | Shapes and sizes of controls | Exists | M | B |
| 7 | Weight 500 and larger titles | Weight is missing | S | B |
| 8 | Buttons with icons, quiet buttons | Missing | M | B |
| 9 | Rail and toolbar | Exists | S | C |
| 10 | Page switcher, layers | Exists as a list | M | C |
| 11 | Inspector | Exists | M | C |
| 12 | Panel for agents | Exists as a small menu | L | D |
| 13 | Undo to here | Missing | M | D |
| 14 | Marks of an agent on the canvas | Exists as an outline | S | D |
| 15 | Library: places and header | Exists | S | E |
| 16 | Library: cards | Exists | M | E |
| 17 | Kind of file on a card | Missing | M | E |
| – | Tabular numbers in fields | Not possible in egui | – | – |

## Rules for every point

- **Widgets only use semantic tokens**, like today. No color is written into a widget or a screen.
- **Everything is checked in both themes.** The contrast tests run for each table.
- **The app loses no function** because the design does not show it. What has no place there keeps its place of today.
- **The keyboard, names for screen readers and tooltips stay.** The design has icons without a text, and each needs a name.
- **The file format stays the same.** The theme is a setting of the app and not part of a design.
- The gallery (`cargo run -- --gallery`) shows each changed widget.

Most changes are in `crates/draftnook-ui/src` (`tokens.rs`, `style.rs`, `button.rs`, `tree.rs`, `list.rs`, `choice.rs`, `card.rs`) and in `crates/draftnook-app/src` (`editor_view`, `panels`, `inspector`, `canvas/overlay.rs`, `screens/library`, `agents.rs`).

---

## Themes

### 1. Colors for both themes

**Problem:** there is only `DARK`.

**Today:** `Theme` in `tokens.rs` is a table of 17 colors. Nearly every widget gets it as a parameter, so a second table reaches them all.

**Proposal:**

- A second table `LIGHT` with the values above.
- New fields: `surface_selected`, `canvas_on_selection`, `canvas_handle`, `preview_background` (point 4), `shadow_float` and `accent_line` (point 3).
- Values that the design does not have:

| Token | Dark | Light | Why |
|---|---|---|---|
| `accent_hover` | `#FFBD66` | `#FFBD66` | Like today. Text on it has 10.5 : 1 |
| `canvas_guide` | `#BE185D` | `#BE185D` | Like today. 3.05 : 1 on the dark canvas, just enough for a line |
| `canvas_handle` | `#FFFFFF` | `#FFFFFF` | The handles in the design are white in both |

**To know:**

- The label beside a guide has the color `text_primary`. In light, this is dark on pink with only 2.8 : 1. White has 6.0 : 1 in both themes.
- The tests `text_is_readable` and `outlines_are_visible` use `DARK` directly. They have to go through both tables.
- Muted text on `surface_selected` has 4.40 : 1 in dark, which is below 4.5. The design avoids this: in a selected row, even the time is `text/primary`. `table_row` does so already, and it has to stay like this. For icons, 3 : 1 is enough.

**Done when:** the contrast tests pass for both tables, and the gallery opens in both.

### 2. Switch the theme

**Problem:** nothing can choose a theme.

**Today:** `main.rs` passes `tokens::DARK` to the app. `style::apply` sets `egui::Theme::Dark` and loads the fonts at the same time.

**Proposal:**

- A setting `theme` with `dark` or `light` in `Settings`. Without an entry it is `dark`, so nothing changes for today's users.
- A button in the rail between Agents and Help. It shows a sun in the dark theme and a moon in the light one, so it shows where a click leads.
- In the library, a row "Light theme" or "Dark theme" above "Settings".
- A command, so that `Ctrl+K` finds it as well.
- `style::apply` is divided: the fonts are loaded once, and the colors are set with each switch.

**To know:**

- A window with a running prototype keeps its own copy of the theme (`Present`). It has the old colors until it is opened again. That is fine for a first step.
- Thumbnails in the library contain the color of their page, so they look the same in both themes.
- Older versions keep an unknown setting in the file, so going back is safe.

**Done when:** a click changes the whole window at once, and the choice is still there after a restart.

### 3. Lines and focus rings in light

**Problem:** amber works as an area with dark text on it (8.3 : 1). As a line on a light panel it nearly disappears.

| Amber `#F2A33A` on | Dark | Light |
|---|---|---|
| Panel | 7.5 : 1 | **2.0 : 1** |
| Field | 6.5 : 1 | **1.8 : 1** |
| App | 8.3 : 1 | **1.7 : 1** |

A line needs 3 : 1. The design does not show this, because no screen contains a keyboard focus.

**Today:** about 20 places use `accent` as a line or an icon: the focus ring, the text cursor, the line below a tab, marks for dragging layers, pages and slides, check marks, the star of a card and the curve of a transition.

**Proposal:** a token `accent_line`, with `#F2A33A` in dark and `#AD4F08` in light. This brown is already in `tokens.rs` as `AMBER_700`, and has at least 3.9 : 1 on all four light surfaces. Areas keep `accent`.

**Done when:** the focus is visible in both themes on each widget of the gallery, using only the Tab key.

### 4. Marks on the canvas

**Problem:** the design has a dark canvas in the dark theme. But the color of the canvas belongs to the page and is saved in the file. Most existing files have the light `#E4E2DD`.

| Color of the dark theme | On `#151412` | On `#E4E2DD` |
|---|---|---|
| Selection `#4DB6A6` | 7.5 : 1 | **1.9 : 1** |
| Component `#B794F6` | 7.5 : 1 | **1.9 : 1** |
| Name of a frame `#A8A49C` | 7.4 : 1 | **1.9 : 1** |

The light theme on a dark page has the same problem, with 2.1 to 2.7 : 1.

**Proposal:** the marks follow the *page* and not the theme. Before the canvas is drawn, the app compares the background that is visible with both tables, and takes the canvas colors of the one with more contrast. `overlay.rs`, `frame_names.rs`, `grid_handles.rs`, `typing.rs` and the dots of a board all get the theme as a parameter, so this is one choice in one place. Panels, rulers and the toolbar keep the theme of the app.

**To know:**

- `canvas_background` has three jobs today: the default behind a page, the filling of the handles, and the area behind pictures of components (`previews.rs`, `updates.rs`, `card.rs`). With a dark value, the handles would become dark, and dark text of a component in Assets could not be read. So handles get `canvas_handle`, and pictures of components keep `#E4E2DD` in both themes, as a token `preview_background`.
- The size label uses `text_primary`. On teal, this has only 2.2 : 1 in dark and 2.5 : 1 in light. `canvas_on_selection` has 6.9 and 6.8 : 1. It also fits on the color of components, with 6.9 and 7.1 : 1.
- A page with a medium gray is hard for both tables. That is no worse than today.
- The marks lie on the layers too, not only on the canvas. A white card has 2.5 : 1 with the lighter teal, as the design itself shows. The brown of today was chosen to work on white, on black and on the canvas. If this disturbs in practice, a thin second line in the opposite color helps.

**Decision for you:** which color a new page gets in the dark theme. Recommendation: the setting "Canvas of new designs" stays as it is, and with it `#E4E2DD`. A design then looks the same for everyone, but a new file does not look like the picture of the dark editor. The alternative is a dark default as long as nobody has changed the setting.

**Done when:** selection, names and size are readable on a light and on a dark page, in both themes.

---

## Controls

### 5. Neutral selection

**Problem:** today, the open panel, the active direction of a layout, checkboxes and the tool in use are all amber. The most important one does not stand out.

**Proposal:** two rules, as the descriptions in the design say.

- **Amber as an area** only means "tool in use" (Tool button, `Current`) and "main action" (Button, `Primary`, "only once on a screen").
- **Everything else that is chosen** gets `surface_selected`: open panels, rows of layers, pages and places, and the active part of a segmented control. A checkbox that is on is filled with `text_primary` and has a check mark in the color of the panel.

**To know:**

- `icon_button` and `tool_button` share the function `square_button`, which makes everything selected amber. After this, only `tool_button` does.
- The difference between `surface_selected` and `surface_field` is small, 1.24 : 1 in dark and 1.17 : 1 in light. Today, the chosen segment has an outline, "to make the choice visible without color". In the design it only has the area and a stronger text. **Recommendation:** keep the outline with `border_strong`, because of the rule "Color is never the only signal" in MVP.md, section 5.3.
- The toggle and the points of the alignment field are not in the design. They follow the checkbox.

**Done when:** no screen of the editor has more than one amber area, apart from the content of the design.

### 6. Shapes and sizes

**Proposal:** the values from the table "Sizes". In `tokens.rs`, `radius::CONTROL` becomes 6 and `radius::TOOLBAR` 14, and a new `radius::CARD` is 10. `height::TOOLBAR_CONTROL` becomes 36, for the rail as well.

**To know:**

- The design has a gap of 2 between the rows of layers. `layers.rs` and `pages.rs` calculate the place of a row with `height::CONTROL` alone, for scrolling and dragging. **Recommendation:** no gap. 28 for each row shows 7% more layers, and the calculation stays.
- The icons in rows grow from 12 to 16, and the arrow to open a layer too. The indent of 16 for each level is the same in the design.
- The space for the small buttons in a field (`right_end` in `chip.rs`) depends on the height, not on the radius, so it stays.
- The toolbar gets a shadow of 6 down and 20 blur. egui can draw it (`Shadow`), and menus should use the same one.
- Panels get 248 and 272. The smallest window is 960 wide, and then 388 stay for the canvas. That is enough, and the user can still drag the panels to 200.

**Done when:** the gallery and the editor have these sizes, and dragging layers and pages still hits the right row.

### 7. Text

**Problem:** the interface has Inter in 400 and 600. The design also uses 500.

**Today:** `fonts.rs` creates each weight from the same variable font file with the axis `wght`. A third one is one more entry in the same list.

**Proposal:** a function `medium` next to `regular` and `semibold`, and the sizes 14 and 22 in `fonts::size`. `TITLE` (13) and `DIALOG_TITLE` (16) are not in the design. Titles of panels become 14, and dialogs keep 16.

**Not possible for now:** the design uses tabular numbers in fields, so that digits do not jump while dragging. The text of egui (`epaint` 0.38) has no setting for font features. A second font file only for numbers would solve it, but the effect is too small for that.

**Done when:** buttons, tabs and selected rows have the weight 500.

### 8. Buttons

**Today:** `button` has a text and three kinds: `Primary`, `Secondary` and `Danger`.

**Proposal:**

- An optional icon on the left of the text.
- A kind `Quiet` without an area, for "Open other file…".
- The larger height of 32 for the library and the agents panel. In the inspector and in dialogs, 28 fits better to the fields. The design does not show buttons there.
- `Danger` stays, although the design has no example of it.

**To know:** in the light library, a secondary button is hard to recognize. `surface/field` on `surface/app` has only 1.05 : 1. The same is true for "Newest" and the switch between grid and list. **Recommendation:** on `surface_app`, these controls use `surface_panel` as their area.

**Done when:** the header of the library looks like the design, and each button is visible in light.

---

## Editor

### 9. Rail and toolbar

**Proposal:** the panels File, Assets, Tools and Variables stay at the top of the rail. Agents, theme and Help move to the bottom.

**To know:**

- The sign for agents only appears today while the connection is on. The design always shows it. **Recommendation:** always show it. If the connection is off, the panel offers to switch it on (point 12). Otherwise, nobody finds this feature.
- A board has other tools and a deck has no Assets. Both keep their rules of today.
- "Combine shapes" only appears in the toolbar while it is of use. The design does not show it, and it stays.
- In small windows, the two groups of the rail must not overlap. At the smallest height of 600, all buttons together need about 330.

**Done when:** the rail has two groups, and works with a design, a board and a deck.

### 10. Pages and layers

**Problem:** the list of pages takes much space, although most people work on one page for a long time.

**Proposal:**

- One field shows the current page and "Page 1 of 2". A click opens the list of all pages.
- Below it is "Layers" with a magnifying glass. A click opens the search, which has its own line today.
- The name of the file is larger and has no area behind it. The line below it goes away.

**To know:**

- The list can do more than the design shows: create, rename, duplicate, delete, and change the order by dragging. **All of this has to work in the opened list.** `PageList` can move into a popup as it is, with the button "Add page" at the end.
- A popup of egui closes with a click outside. Renaming and the menu of a page both lie in or above it, so this needs a test by hand. If it does not work well, the list opens inside the panel and pushes the layers down.
- An active search must stay visible. Otherwise, somebody wonders where the layers are. So the field only closes when it is empty.
- "Lock" and "Hide" are always visible in the selected row, not only below the pointer.
- The icon of a component or an instance has the color `canvas/component`.
- A deck has "Slides" and "Layers" in this place, which stays.

**Done when:** each action for pages can be reached with the mouse and the keyboard, and at least three more layers are visible than before.

### 11. Inspector

**Proposal:**

- One line at the top: Design and Prototype on the left, play and zoom on the right. Today, these are two lines.
- Below it the selected layer with its icon and name, in 14.
- Sections have a line above, 14 of space below, and 8 between the fields.
- **Empty sections are one line.** Stroke, Effect, Layout guide and Export stand together, in a weak color, with a plus. With content, the title becomes strong.
- A value from a variable is teal and has the icon for variables on the right. Today, `chip` shows it in a lighter field and in the normal text color.

**To know:**

- The design shows only a part of the inspector. **These have no place in it and stay where they are:** aligning, angle and flipping, the size modes (fixed, hug, fill), the field with nine places, blend mode, smoothing, constraints, typography, variants and properties of components, the colors of a selection, and "Mixed" for several layers.
- The order is different too: the design has Fill before Appearance. Today it is Appearance, then text, then Fill. **Recommendation:** keep today's order, because nothing in the design explains the change.
- `chip` has a button "Unlink" on the right, exactly where the design has the icon for variables. Proposal: the icon is visible, and turns into "Unlink" below the pointer or with the keyboard focus. `field_button` already works like this.
- Teal text on a field has 5.5 : 1 in dark and 5.8 : 1 in light. But a theme color of the *canvas* is then used in a panel, and point 4 changes the canvas colors with the page. The panel must always take the one of the app's theme.

**Done when:** a frame like the one in the design needs no scrolling in a window with a height of 900, and no control is missing.

---

## Agents

### 12. Panel for agents

**Problem:** what agents do is only visible in a small menu. It closes with the next click.

**Today:** `agents.rs` has everything that the panel shows: whether an agent is connected, the text of the status, the last 20 changes with their time, and the layers of the newest one.

**Proposal:** a fourth panel on the left, `LeftPanel::Agents`, from top to bottom:

1. The title "Agents", and a button that opens the settings.
2. The state with a point and a text: "An agent is connected", and below it "Only programs with the token get in."
3. A card with the newest change: what, when, the names of the layers, and "Undo".
4. "Earlier" with all others, each with its text and time. Below the pointer, a change offers "Undo to here" (point 13).

**To know:**

- The names of layers can be long, and there can be hundreds. The card needs a limit, such as 5 names and "and 12 more". A click on a name selects the layer. A layer that was deleted since then is left out.
- Only the newest change remembers its layers today. For the names of older ones, each entry would have to keep them.
- **The list is not emptied when another design is opened.** In a menu this was harmless. With names and "Undo", the entries would belong to the wrong file, so opening a file has to empty it.
- A change that comes from undoing is an entry of its own today, "Took back a change". In the new list, the entry that was taken back should disappear.
- The texts of the design exist already, such as "Created 4 layers" and "Changed the variables of Theme".
- States that the design does not have: the connection is off, it has a problem, nobody is connected, and nothing has changed yet.
- Names of layers come from the file. They are shown as plain text on one line, like in the layer tree.

**Done when:** an agent changes three layers, and the panel shows their names without a click.

### 13. Undo to here

**Problem:** taking back several steps of an agent takes one `Ctrl+Z` for each. Nobody sees how many belong to the agent.

**Today:** `Editor::undo_for_agent` takes back one step, and only if the last step came from an agent. `agent_steps` knows which positions in the history belong to agents.

**Proposal:** each entry of the list remembers its position in the history. "Undo to here" takes back all steps down to this one, including it. The text says what happens before the click: "Takes back this change and the 2 after it."

**To know:**

- **The own work of the user must be safe.** If the user has changed something after the agent, "Undo to here" would remove that too. Proposal: the button only exists for changes with nothing but steps of agents after them. For the others, a short text says why: "You have changed something since."
- `Ctrl+Z` takes back steps of agents as well. So the list has to be compared with the history in each frame, not only after a click on its button.
- Redo brings the steps back. The entries should then appear again, which works by itself if the list only hides them.
- Two agents at once share one list, like in update 1.

**Done when:** three steps of an agent are taken back with one click. A step of the user in between makes this impossible, and a test covers both.

### 14. Marks of an agent on the canvas

**Today:** `overlay::highlight` draws a strong outline around changed layers for two seconds.

**Proposal:** a dashed line (1.5 wide, 5 and 4 long) and below it a sign with an icon, "Changed by an agent". So nobody confuses it with the own selection, which has the same color and a solid line.

**To know:**

- The design does not say how long the marks stay. Proposal: as long as the panel is open, and otherwise two seconds like today.
- With many layers, only the mark around all of them has a sign.
- In the design, the size label of the selection covers the dashed line. The sign needs a place that is free.

**Done when:** a change next to the selected layer can be told apart from the selection, also without seeing colors.

---

## Library

### 15. Places and header

**Proposal:**

- "Settings" and the theme move from the header to the bottom of the places.
- "Projects" becomes a strong title, and the line above it goes away.
- The title of the place gets 22.
- A line above the files says how many there are, "12 designs". On its right are the order and the switch between grid and list, now with icons.

**To know:**

- "Read the folders again" is not in the design, but it is needed for folders in a cloud. Proposal: keep `F5`, and put the button next to the order.
- "Add folder" inside a project and the path to it (All designs › Clients) are not in the design either. Both stay.
- The number also counts boards and decks. "12 files" would be exact, but the place is called "All designs" too. Leave it like in the design.
- The switch with icons needs names for screen readers. `segmented_control` only knows texts today.

**Done when:** the library looks like the design, and all buttons of today can still be found.

### 16. Cards

**Proposal:** pictures with 5 : 3 and radius 10, the name in weight 600, and below it the time and the project: "2 hours ago in Clients". A thin outline with `border_strong` appears below the pointer. The star is gray and not amber.

**To know:**

- Thumbnails are saved with 400 × 300, which is 4 : 3. Three ways: cut them, leave space on both sides, or draw new ones. **Recommendation:** cut them at the top and bottom at first. `thumbnail` leaves a space of 16 around the layers, and cutting removes 30 on each side, so tall designs lose a little. New files can get 400 × 240 later.
- On a large screen, cards with 274 at a scale of 150% need 411 pixels. The 400 of today are then slightly too few.
- The sizes come from the design with four columns at 1440. The number of columns still depends on the width.
- A selected card and one with the focus are not in the design. The selected one gets an outline of 2 with `accent_line`, like today.
- **A mistake in the design:** below the pointer, the card always has an empty star, also for a starred file. In the app, a filled star stays filled. An empty one appears below the pointer, and a click adds the star. Today, this is only possible in the menu.

**Done when:** the cards look like the design at 1440 and at 960, and a click on the star works.

### 17. Kind of file on a card

**Problem:** designs, boards and decks look the same in the library. The design has an icon for each.

**Today:** `Entry` in `draftnook-library` has the path, time and size, but not the kind. It is inside the file, which is a zip.

**Proposal:** read the kind on the thread that already reads the thumbnails. The thumbnail is a picture of its own in the zip, but the kind is in the JSON of the document. So this reads more than today, and the result has to be kept until the file changes, like the picture. Until it is known, and for files that are only in the cloud, the card shows the icon of a design.

**Done when:** a board and a deck have their own icons, and a library with many files opens as fast as before.

---

## What the design does not show

These parts get the new colors and shapes by themselves, because they use the same widgets. Somebody still has to look at each of them, in both themes.

| Area | Missing |
|---|---|
| States | Keyboard focus, pressed, disabled, errors, mixed values. Hover only for the card and one change |
| Popups | Menus, tooltips, dropdowns, the palette (`Ctrl+K`), the color picker |
| Dialogs | Settings, deleting, missing fonts, updates of libraries, and all others |
| Editor | Prototype tab, dev mode, Assets, Tools, Variables, rulers and guides, text editing, nothing or several layers selected |
| Other files | Boards, decks, notes, the presentation |
| Library | List, trash, folders in a project, search results, empty places, the first start |

**Recommendation:** no more designs in advance. Build package A, look at these screens, and only design what does not look right.

## Order

Each package can be used on its own. Inside a package, each line is one commit.

### Package A: two themes (built)

| # | Commit | Points |
|---|---|---|
| 1 | `ui: a table for the light theme` | 1 |
| 2 | `ui: a color for lines and the focus` | 3 |
| 3 | `app: marks that fit the page` | 4 |
| 4 | `app: choose the theme` | 2 |

What differs from the points above:

- In the library, the switch is a button beside Settings, because the settings are still in the header. It moves with them in package E.
- The part of the rulers that shows the selection is filled with 30% of the selection color. Otherwise, its numbers would be hard to read.
- `surface_selected` and `shadow_float` are in the tables, but only package B uses them.

![The light theme in the app](images/package_a_editor_light.png)

**Checked in the running app, in both themes:** the editor with and without a selection, the prototype tab, dev mode, Variables, Tools, Assets, the color picker, the main menu, the palette, the settings, the list of shortcuts, an empty board, a new deck, and the library as a grid, as a list and with an empty trash. A dark page and the presentation were only seen in the light theme, rulers only in the dark one.

This found four mistakes, which are fixed: selected text in a field was orange on orange, the pattern behind transparent colors was nearly black, overlays in a presentation got a light shade, and the name of the new command did not fit into the menu.

**Checked later, in both themes:** the dialogs for deleting, missing fonts, publishing, libraries and updates, layers on a board, several slides, text editing on the canvas, an overlay in a presentation, rulers, and a dark page. The way with Tab was checked through the editor (rail, toolbar, layers, inspector) and the library, each part in one theme.

This found four mistakes, which are fixed:

- Lists in dialogs cut off the focus ring of their first row.
- The handle that sorts fills and variables had no focus ring, and a component in Assets looked the same with the focus as below the pointer.
- The corners of the pictures of slides stuck out of their round frames.
- An instance without auto layout showed the title "Auto layout" with nothing below it.

**The order of Tab, fixed after that:** Tab goes from left to right in every row of the inspector, the panels and the library, and Shift+Tab goes back the same way. It does not stop at the edges of the side panels anymore. `right_end` and `with_button` in `row.rs` do this. New rows with several controls on the right should use them, not a layout from right to left.

### Package B: controls (built)

| # | Commit | Points |
|---|---|---|
| 1 | `ui: a neutral color for what is selected` | 5 |
| 2 | `ui: shapes and sizes of the new design` | 6 |
| 3 | `ui: a medium weight` | 7 |
| 4 | `ui: buttons with icons, and quiet ones` | 8 |

What differs from the points above:

- Icon buttons that are chosen have an outline too, like the segments. Without it, an open panel in the rail would be hard to see.
- The row below the pointer in a menu has the color `border_subtle`. Muted text on `surface_selected` only has 4.4 : 1 in dark, which is below the 4.5 of our tests. For the same reason, all texts in a selected row of a list are strong.
- The main button keeps the weight 600, as in the table "Text". All others have 500.
- The files in the library are on `surface_app`, and cards have a thin edge. A light picture would melt into the light page otherwise.
- In a small window, "Open other file…" is only an icon, because the title needs the room.
- Numbers of notes in dev mode and the tips for clicks in the presentation are still amber. They are marks on a design and not a selection.
- The new sizes of the cards themselves (5 : 3 and larger gaps) come with point 16.

![The library in both themes](images/package_b_library.png)

**Checked in the running app, in both themes:** the editor with and without a selection, dev mode, the main menu, the settings, a board with the stamps, and the library, also at the smallest width of 960. The list of files was only seen in dark.

**Checked later, in both themes:** the gallery, Variables, Tools, Assets, the list of files, a menu row below the pointer and dragging layers. A quiet button below the pointer was seen in light. In the smallest window, the toolbar of a board is wider than the canvas between both panels, as before.

### Package C: editor (built)

| # | Commit | Points |
|---|---|---|
| 1 | `app: two groups in the rail` | 9 |
| 2 | `app: a field to switch pages` | 10 |
| 3 | `app: a shorter inspector` | 11 |

What differs from the points above:

- The list of pages opens inside the panel and pushes the layers down. egui only shows one popup at a time, so the menu of a page would close the list.
- Empty sections stand together below the full ones, and that includes Fill. With its first entry, a section moves up to its place.
- The colors of a selection come last, below Export. There can be many of them, and they would push everything else out of the window.
- Blend mode and smoothing share a row, and so do "Clip content" and the button for the visibility. That button now says "Visibility…", with the full text in its tip.
- The button for agents led to the settings at first. Since package D, it opens the panel for agents.
- A style in a field is teal like a variable, but with the icon for styles.
- In a panel narrower than 264, play and zoom keep their own line.

![The editor in both themes](images/package_c_editor.png)

The first layer starts 88 higher than before, which is room for three more rows. A frame on the page fits into a height of 900, down to Export. A frame **inside an auto layout** does not: it also has the limits for its size and "Ignore auto layout", and needs about 110 more.

**Checked in the running app, in both themes:** the editor at 1280 × 800, 1280 × 900 and in the smallest window, the list of pages, the search for layers, adding a stroke, the button for agents, dev mode, a board and a deck. Tests press the keys and click for the list of pages (open, choose, menu, rename) and for the button that detaches a variable.

**Checked later, in both themes:** several selected layers and the prototype tab. A test drags a page. The longest command in the menu "Edit" was cut off, so menus are now 256 wide and not 240.

The icon that turns into "Detach" below the pointer was seen in dark.

### Package D: agents (built)

| # | Commit | Points |
|---|---|---|
| 1 | `editor: take back several steps of an agent` | 13 |
| 2 | `app: a panel for agents` | 12, 13 |
| 3 | `app: a sign on what an agent changed` | 14 |

What differs from the points above:

- The panel and its undo buttons are one commit, because the list needs the history from the start: it hides what was taken back.
- The panel has no menu of the file, as in the design. A green point on the button in the rail says that an agent is connected, also while the panel is closed.
- An older change opens below the pointer, with the keyboard focus, or with a click. The click is for touch screens.
- The newest change follows the same rule as the older ones: after a change of the user, the text "You have changed something since." replaces "Undo".
- In dev mode, nothing can be taken back here, because dev mode does not change designs.
- The list keeps the last 100 changes, not 20.
- Each changed layer has its own dashed line, and there is one sign for all. With more than 20 layers, there is one line around all of them.
- The names of layers have the same indent as in the layer tree. In the design, they start further left.

![The panel for agents, with a selected layer next to the marks](images/package_d_agents.png)

**Checked in the running app with a test agent:** the states off, nobody there and connected, three changed layers with their names, a click on a name, "Undo to here" over several steps, and a change of the user in between. The marks and the panel were seen in both themes. Tests cover the steps, redo, the keyboard and the place of the sign.

**Checked later:** a problem with the connection, 8 and 30 changed layers, marks on a board and on a deck, and that a new file empties the list. Each of them was seen in one theme.

This showed a mistake: a second window waited for the connection, but did not take it when the first window closed, because nothing woke it up. Now it tries again every 3 seconds.

### Package E: library (built)

| # | Commit | Points |
|---|---|---|
| 1 | `app: a new header for the library` | 15 |
| 2 | `ui: new cards` | 16 |
| 3 | `library: the kind of a file` | 17 |

With the first commit of each package, the tables in MVP.md, section 5, change too. After the last one, `docs/editor.png` needs a new picture.

What differs from the points above:

- The line above the files counts folders apart: "1 folder, 2 files". Boards and decks are files too, so the word is not "designs" as in the picture below.
- "Read the folders again" is also there in an empty place and in the trash.
- An empty star appears below the pointer and also on the selected card. Otherwise, touch screens could not reach it. Folders have no star, like before.
- The kind is the first field of the document. So the library reads only its first 64 bytes, and a large file is not slower than a small one.
- Cards are at least 220 wide. That makes four columns at 1440, as in the design, and two at 960. Before, there were three at 960.
- Saved pictures are cut at the top and bottom, as recommended. New files still get 400 × 300, because older versions of the app would stretch another size.
- The icons of the places start 8 further right than in the design, because they share their row with the layer tree. The page has a margin of 24 and not 26, and the search field is 28 high and not 32.
- Times are like before: "less than a minute ago" and "1 day ago", not "Just now" and "Yesterday".
- The list has no icons and no stars. The design does not show the list.

![The library in both themes](images/package_e_library.png)

**Checked in the running app, in both themes:** all designs at 1440, 1280 and 960, a project with a folder, Recent as a list, Starred, the empty trash, a click on a star, a selected card and the row for the theme. Tests cover the star, the cut of the pictures, the count and the kind of each file.

**Checked later, in both themes:** renaming, a trash with a file, many projects in the smallest window, and a scale of 150%. Tests rename a card, drag it into a project and click the empty star. Two things changed:

- With little room, the buttons covered the title. Below 560, the title now has its own line, and the buttons for a board and a deck only show their icons.
- The field for a new name covered half of the second line of a card. Now it covers both lines.

Reading the pictures of 1000 files takes 0.10 to 0.23 seconds in a development build, with or without the kind.

The empty star below the pointer was seen in both themes.

**Not seen yet:** files that are only in the cloud. The code never reads those files, so their cards should show the icon of a design and no picture.

## Decisions for you

| Question | Recommendation |
|---|---|
| Which theme does somebody get who has never chosen (2)? | Dark, like today. Following Windows can come later |
| Does a new page get a dark canvas in the dark theme (4)? | No. The color belongs to the file, and the marks adapt to it |
| Does the chosen part of a segmented control keep its outline (5)? | Yes, although the design has none |
| Does the list of pages become a field (10)? | Yes, if all actions for pages work in it |
| Does the rail always show agents, also while the connection is off (9, 12)? | Yes |
| Can "Undo to here" remove changes of the user (13)? | No |

## How to check the update

**Tests**

- The contrast tests in `tokens.rs` go through both tables. New pairs: `canvas_on_selection` on the selection and on the component color, `accent_line` on all surfaces, `text_primary` on `surface_selected`.
- A test for the choice of the canvas colors: a light, a dark and a transparent page, with both themes.
- A test for the setting: a file without `theme` is dark, and an unknown value does not stop the app.
- Tests in `draftnook-editor` for taking back several steps of an agent (point 13).

**By hand, in both themes**

1. Open `examples/marlow.dnk` and compare the editor with the pictures above, at 1440 × 900.
2. Do the same with 960 × 600, and with an interface of 150%.
3. Go through the editor and the library only with the keyboard. The focus must always be visible.
4. Open each screen from "What the design does not show" once.
5. Let an agent change three layers, take one step back, change something yourself, and try "Undo to here".

## What was checked for this document

- The design was read through the MCP server in the running app, a release build of `6776def`: all variables, text styles and components, and the pictures of all six screens and of the page Components.
- The layers of the dark screens were read in detail. The light ones are copies in another mode, so only their pictures and `check_design` were used.
- The colors, sizes and functions of today come from the code. The new design was not compared with the running app, but with its code and the old picture of the editor.
- All contrast values were calculated with the formula of WCAG 2. The existing test in `tokens.rs` uses the same one.
- **Not checked:** how the light theme looks in egui, whether the list of pages works in a popup, and how fast reading the kind of a file is.
- The sizes S, M and L are estimates from reading the code.
