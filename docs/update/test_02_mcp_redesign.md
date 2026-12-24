# Test 2: a new interface for DraftNook, made only through the MCP server

**Date:** 2026-12-24
**Tested:** DraftNook 0.1.0, on the open design "DraftNook redesign"
**Status:** the bug (B1) is fixed, with a test. Four of the five gaps are closed (G1 to G4), and the four small points are open
**Builds on:** [test 1](test_01_mcp_dashboard.md)

## Summary

An agent designed a new interface for DraftNook itself: the editor, the library and a panel for agents, each in dark and light. Every layer was made through MCP. Only the empty file was made another way.

**The new tools from test 1 carry a real design system:** variants, component properties, charts and the design check were all used. The largest problem was a bug that took the text style away from a layer (B1). It is fixed by now. The gaps cost extra calls, but none of them stopped the work.

![Editor, dark](images/redesign_editor_dark.png)
![Agent panel, dark](images/redesign_agents_dark.png)
![Library, light](images/redesign_library_light.png)

## What is in the design

| Page | Content |
| --- | --- |
| Screens | Editor, Agents and Library, and a light copy of each. Two prototype flows |
| Components | Six sets with variants (Tool button, Layer row, Field, Section header, Button, File card), 38 icons, 12 thumbnails |

One collection of variables, Theme (Dark, Light), and six text styles.

## What worked well

- `import_svg` for all icons, and icons that are swapped through a property keep their color.
- `duplicate_layers` leads links between copied screens to the copies. One `set_mode` for each copy made the light theme.
- `check_design` found four texts with a low contrast that were not visible by eye.
- After an error, nothing was half done.

## What did not work

### B1. A second layer with the same text property loses its text style (high)

- **Try:** a set with two variants, each with a text that has a text style. `create_property` with `kind: "text"` and `name: "Label"` for the text of the first variant, then the same for the second one. The two texts say something different.
- **Result:** the second text says the same as the first, which is right. But its `text_style` is gone, and it is Inter 16 with weight 400. This happened to five layers. Where both texts were the same before, the style stayed.
- **Expected:** only what the text says changes.
- **Cause:**
  1. `give_value` in `crates/draftnook-editor/src/components/properties.rs` copied the layer from `source`, where the values of its style are not filled in. It then set the whole content with `Prop::Kind`, not only the text.
  2. `without_bindings` in `crates/draftnook-editor/src/design_system/variables.rs` compares that with the layer as it is shown. The look was different, so it took this for a change by hand and removed the style.
- **Fixed:** `give_value` only sets the text. Tried again in the running app, and both texts keep their style. The inspector uses the same function to link a layer and to change the default of a property.

## Gaps

G1 to G4 are closed by now, each with a test. G5 stays, because it keeps the window from stopping. The descriptions show how it was during the test.

| # | Point | Proposal |
| --- | --- | --- |
| G1 | `create_layers` cannot create a star (`unknown variant star`), but the description of `points` says "Only for polygons and stars" | **Done:** the kind `star`, with 5 points like in the app |
| G2 | `create_layers` cannot contain instances. Every screen needs a second pass with the IDs of the new frames | **Done:** the kind `instance` with `component`, `values` and `inside`, at any depth |
| G3 | `inside` of `create_instance` and `create_instances` only reaches layers of the component itself, not those of an instance in it, such as the icon in a layer row. Changing its color takes another call with the long ID | **Done:** the ID of the inner layer is enough, also for an icon that was exchanged. If there are several, the error names a path such as `12/34` |
| G4 | `create_component` and `create_property` take one layer for each call. The design took more than 70 such calls | **Done:** `create_components` and `create_properties`. Each call is one undo step, and makes all of them or none |
| G5 | `check_design` refuses a page with more than 2000 layers. The six screens have 2162, so each needs its own call. The error says so, and the limit is on purpose (see test 1) | Check the screens of a page one after the other |

## Small points

| # | Point |
| --- | --- |
| I1 | An instance of an imported icon is cut off when it gets smaller (16 to 12), and does not scale. Perhaps this is wanted |
| I2 | The outline of a new component set always has the color `#6D28D9`, which is hard to see on a dark page |
| I3 | The bars of `create_chart` begin at the edges, so labels in a row of equal cells do not stand below them |
| I4 | All variants of a set share one description for each property, so it cannot differ between them |

## Not tested

- **Playing the prototype.** The links were only read back for some of the layers. `check_design` found none without a target.
- **Changing a variant on hover.** File cards use `change_to`, but nobody has watched it. The hover variant always shows an empty star, also for a starred file. That is a mistake in the design, not in the server.
- **The tools that test 1 covered** and this design did not need, such as exports and pictures.
