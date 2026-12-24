# DraftNook: product definition

A local, open-source interface design tool written in Rust. This file defines every feature, screen and rule of the app. Implementation plans are made from it, one milestone at a time.

**How to use it:** detailed plans live in `docs/milestones/`, named `milestone_00.md` for M0 and so on. Pick the next milestone in [section 9](#9-milestones), read the features it lists by ID, and turn its commit list into a detailed plan. If a plan needs something this file does not say, change this file first.

## 1. Decisions

| Topic | Decision |
|---|---|
| Name | DraftNook, files end in `.dnk`, crates start with `draftnook-` |
| Purpose | A tool for the owner's own app and web screens. When learning and usability conflict, usability wins |
| Who does what | Claude writes the code. The owner (new to Rust) reads each change to learn, tries it, and reviews |
| First success | The owner designs one of their own apps completely in DraftNook, without opening Figma (after M14) |
| Platform | Windows only. Avoid needless Windows-only code, but nothing else is tested |
| Interface | egui / eframe, all Rust |
| Canvas renderer | tiny-skia (CPU). The same renderer produces the canvas, thumbnails and PNG export |
| Scale | Smooth up to about 1,000 layers per page |
| Changes | Every document change is an operation applied in one place, with undo |
| File | One zip containing JSON and images |
| Saving | Autosave, plus Ctrl+S to save now |
| Text | One style per text layer |
| Interface look | Same layout as the Desigma reference, own identity. Dark and light, built from tokens |
| Structure | Many small crates, created up front |
| Tests | Unit tests for logic, reference images for rendering. The interface is checked by running it |
| Plugins | External programs and AI agents use a local MCP server. No in-app plugin runtime |
| Workflow | One branch per milestone, small commits, owner review, then merge to `main` |
| License | MIT OR Apache-2.0. Local git repository until the owner decides to publish |

### Not in the product

| Left out | Note |
|---|---|
| Live collaboration, accounts, server, comments | Excluded by the owner. Dev mode annotations (DEV-4) cover notes to yourself |
| Motion timeline, keyframes, GIF and video | Excluded by the owner. Prototype transitions, including Smart Animate, stay in |
| Figma, `.fig` and Desigma file import | Not chosen. Only SVG and images are imported |
| Mixed styles within one text layer | Not chosen. Use several text layers |
| Version history | Not chosen. Undo and crash recovery remain |
| WebAssembly plugins | Replaced by MCP |
| AI image generation, brushes, variable-width strokes, 3D transforms, shaders | Not discussed in the interview. Left out by assumption, tell me if you want one |

## 2. Principles

1. **Every commit runs.** `cargo run` opens a working app after each commit. No half-wired buttons: a control appears when it works.
2. **One way to change a document.** Interface, shortcuts and MCP all produce the same operations.
3. **The document knows nothing about the interface.** Only `draftnook-ui` and `draftnook-app` may depend on egui.
4. **Derived data is never saved.** Layout results, resolved instances and resolved variables are recalculated.
5. **Plain code first.** No trait with a single implementation, no generic code with a single use, no macro where a function works.
6. **Measure before optimizing.** Caches are added when a budget in section 8 is missed.
7. **Never lose work.** Saving is atomic, and a damaged file gives an error, not a crash.

## 3. Architecture

### 3.1 From document to pixels

```text
 user input ──► editor ──► operations ──► Document ──► resolve ──► layout ──► Scene
 MCP request ─┘ (tools,                  (saved)      (instances,  (auto        │
                 commands)                             variables)   layout,      ├─► render ─► canvas, PNG, JPG
                    ▲                                               text)       ├─► export ─► SVG, PDF, code
                    └────────────────────── hit testing ◄───────────────────────┘
```

- **Document** is what is saved: pages, nodes, styles, variables, assets.
- **Scene** is a flat, ordered list with final positions and values. Canvas, export and hit testing all read it, so they cannot disagree.
- **Overlays** (selection boxes, handles, guides) are drawn by egui on top of the canvas. They never enter the scene or an export.

### 3.2 Crates

| Crate | Responsibility | May depend on |
|---|---|---|
| `draftnook-doc` | Nodes, pages, styles, variables, operations, undo, resolving instances | none of ours |
| `draftnook-text` | Loading fonts, shaping, measuring, glyph outlines | doc |
| `draftnook-vector` | Path editing, boolean operations, corner smoothing | doc |
| `draftnook-scene` | Auto layout, constraints, hit testing | doc, text, vector |
| `draftnook-render` | Scene to pixels | doc, text, scene |
| `draftnook-file` | Reading and writing `.dnk`, upgrades, recovery | doc |
| `draftnook-import` | SVG and images into nodes | doc |
| `draftnook-export` | PNG, JPG, SVG, PDF, code | doc, text, scene, render |
| `draftnook-library` | Managed library, search, trash, shared libraries | doc, file |
| `draftnook-editor` | Tools, selection, snapping, commands, prototype playback. No egui | doc, text, vector, scene |
| `draftnook-mcp` | Local MCP server | doc, editor, export, import, scene |
| `draftnook-ui` | Tokens, icons and widgets. Knows nothing about documents | none of ours |
| `draftnook-app` | Window, panels and wiring. The only binary | all |

Rules: dependencies point one way, with no cycles. New feature code goes in the crate that owns the responsibility. A new crate needs a row in this table.

The first lines of each `lib.rs` say where to start reading. A crate with many files has a folder for each topic, and `mod.rs` in it is the file to open first.

### 3.3 Main dependencies

Versions checked on crates.io on 2026-12-22. Each is added in the first commit that uses it.

| Crate | Version | Used for |
|---|---|---|
| `eframe` / `egui` | 0.38 | Window and interface |
| `tiny-skia` | 0.12 | Fills, strokes, gradients, masks, blend modes |
| `kurbo` | 0.13 | Points, rectangles, transforms, bezier paths |
| `cosmic-text` | 0.19 | Font fallback, shaping and line breaking |
| `swash` | 0.2 | Glyph outlines, also colored ones for emoji. cosmic-text already uses it |
| `unicode-segmentation` | 1 | Where one character or word ends, for the caret |
| `taffy` | 0.17 | Flexbox and grid calculation for auto layout |
| `resvg` / `usvg` | 0.51 | `usvg` reads SVG files, `resvg` draws them in tests to compare |
| `filtra_types` | 0.1 | The filters in an SVG file. `usvg` uses it and does not pass on its types |
| `image` | 0.25 | Decoding PNG, JPG and WebP, writing JPG |
| `serde`, `serde_json`, `zip` | 1, 1, 9 | File format, and layers on the clipboard |
| `rfd` | 0.18 | Windows file dialogs |
| `krilla` | 0.8 | PDF export |
| `hayro` | 0.10 | Draws PDF files in tests, to compare them with the canvas |
| `linesweeper` | 0.5 | Boolean operations. It keeps curves, and made no mistake with 60 pairs of icons, see [milestone 20](docs/milestones/milestone_20.md) |
| `rmcp`, `axum`, `tokio` | 3.17, 0.8, 1 | MCP server and its local web server |
| `getrandom` | 0.4 | Random bytes of the system for the token of the MCP server |
| `sha2` | 0.11 | Naming images by their content, and finding changed library items |
| `base64` | 0.22 | Images on the clipboard and in SVG files, which only take text |

tiny-skia has no blur, shadows or text. DraftNook draws glyphs as paths and implements blur itself.

### 3.4 Document model

```text
Document
├─ format_version, file_id, kind (design | board | deck)
├─ pages: [Page { id, name, background, children: [NodeId], flows, device }]
├─ nodes: map NodeId → Node
├─ styles: color, text, effect, layout guide
├─ variable collections: modes, variables, values per mode
├─ libraries: the enabled ones, and which items were copied from them
└─ assets: map content hash → image information

Node
├─ id, name, parent, visible, locked, opacity, mask, blend mode
├─ transform (position + rotation + flip), size, constraints, sizing
├─ fills, strokes, effects, corner radii            (always lists), corner smoothing
├─ bindings: property → variable, styles, and modes for everything inside
├─ component: makes a frame a component
├─ notes: what to say while this slide is shown
├─ interactions, scrolling, export settings, dev annotations, ready status
└─ kind: Frame | Group | Section | Rectangle | Ellipse | Line | Polygon | Star
         | Path | Boolean | Text | ComponentSet | Instance
         | Board: Sticky | Shape | Connector | Table | Code
```

- `NodeId` is a number unique within a file and is never reused.
- The transform can hold rotation from the first commit, although the interface for it comes in M18. Adding it later would mean rewriting the geometry code.
- Fills, strokes and effects are lists from the start for the same reason.
- An **instance** stores a reference to its component, property values and overrides. Its layers are never copied into the file. An override is addressed by the path of node IDs inside the component. Before layout, `Document::resolved` turns instances into ordinary layers with IDs that are never saved, so layout, drawing and selection need no special cases. A component is a frame with a mark, so it keeps its ID.
- A **path** is one or more bezier outlines, saved like in SVG (`M0,0 L10,0`). It keeps the size for which it was drawn, and a layer of another size stretches it. Figma's branching vector networks are not reproduced.
- **Variables and styles** replace the values of a layer when the document is resolved. A style comes first, because it can contain variables. The nearest frame that chooses a mode decides which value counts. Whoever changes a value by hand ends the connection.
- An image is a fill and not a kind of layer, so every shape can show one. It is named by a hash of its content, so the same image is stored once.
- **Library items** are copied into the file: components to a hidden page, styles and collections to the others. Their IDs are calculated from the ID of the library and the ID there. So an item has the same ID in every file, and an update keeps the overrides. A collection is always copied as a whole.
- A **pattern** is a fill that names another layer of the document. The scene stops patterns that contain themselves.

### 3.5 Operations and undo

| Operation | Reverse |
|---|---|
| `Insert { subtree, parent, index }` | `Remove` |
| `Remove { node }` | `Insert` with the removed subtree |
| `Move { node, parent, index }` | `Move` back |
| `Set { node, property value }` | `Set` with the old value |
| Page, style, variable and asset operations | The same pattern |

- `Document::apply(op)` checks the operation, applies it and returns its reverse. An invalid operation returns an error and changes nothing.
- A **transaction** is a named list of operations, such as "Move 3 layers", and is one undo step. If one operation fails, the earlier ones are rolled back.
- A drag previews live and becomes one transaction on release. Esc cancels it.
- Selection, zoom and open panels are not part of the document and not part of undo.

### 3.6 File format

```text
my-app.dnk (zip)
├─ manifest.json      format version, file ID, kind, app version
├─ document.json      pages, nodes, styles, variables
├─ assets/<hash>      original image files
└─ thumbnail.png      preview for the library
```

- **Atomic save:** write a temporary file in the same folder, flush it, then replace the original.
- **Autosave:** 2 seconds after the last change, and when closing. It runs off the interface thread on a copy of the document.
- **Upgrades:** older versions are upgraded in memory step by step, with a test file kept for every version. A newer version is refused with a clear message.
- **Library:** a normal folder. `library.json` only knows stars and recent designs, `.trash` holds deleted ones with their origin, `.libraries/<file ID>.dnklib` are published files (a `.dnk` with a `library.json` that has the version and a hash of each item), and `.<name>.lock` marks an open design while Windows keeps it locked. Settings are in `%APPDATA%\DraftNook\settings.json`.
- **Design tokens:** JSON in the format of the Design Tokens Community Group, version 2025.10, one file for each mode.
- **Recovery:** unsaved work is copied to `%LOCALAPPDATA%\DraftNook\recovery`. A normal exit removes the copy.
- **Crashes:** the reason is written to `%LOCALAPPDATA%\DraftNook\crashes`, one file for each run that crashed. It is never sent anywhere.
- **Limits:** 200 MB per entry after unpacking, 100 levels of nesting, lengths up to 10 million. Operations have the same limits, so everything that can be drawn can be opened again.
- **Untrusted input:** `.dnk`, SVG and image files are checked for size and valid references. Zip entries are never unpacked to paths they name. SVGs may not load external files.
- **Changed on disk:** if another program changed the file, ask before overwriting.

## 4. Screens

### 4.1 Editor

```text
┌────┬───────────────┬──────────────────────────────────────┬───────────────┐
│ ◆  │ File name  ⌄  │                                      │Design Pro ▷ ⌄ │
│    │ Mobile 1/2 ⌄  │                                      │ Layer name    │
│File│ Layers     🔍 │                                      ├───────────────┤
│    │  # Settings   │                                      │ Position      │
│Ast │  # Home       │               canvas                 │ Auto layout   │
│    │  # Welcome    │                                      │ Appearance    │
│Tool│               │                                      │ Fill          │
│    │               │                                      │ Stroke      + │
│Vars│               │                                      │ Effect      + │
│ AI │               │                                      │ Layout guide +│
│ ☾  │               │  ┌────────────────────────────────┐  │ Export      + │
│ ?  │               │  │ ▸ # □ ✎ T ✦ │ draw design dev │  │               │
└────┴───────────────┴──└────────────────────────────────┘──┴───────────────┘
```

| Area | Content |
|---|---|
| Left rail | At the top File, Assets, Tools and Variables. At the bottom agents, theme and Help |
| Left panel, File | File menu, a field that opens the list of pages, layer tree with a search |
| Left panel, Assets | Components in this file and enabled libraries, search, drag onto the canvas |
| Left panel, Agents | State of the connection, what agents have changed and which layers, undo down to one of these changes |
| Left panel, Tools | Find and replace, rename layers, unused styles, missing fonts, contrast check |
| Canvas | Frames with names above them, selection, handles, size label, guides |
| Toolbar | Move, frame, shapes, pen, text, actions. Mode switch: draw, design, dev |
| Inspector, Design | The sections shown above, only those that apply to the selection, plus selection colors. A section without content is one line below the others |
| Inspector, Prototype | Flows, interactions, preview device |
| Top right | Present button, zoom menu |

Side panels can be resized and hidden (`Ctrl+\`). Panel widths are remembered.

### 4.2 All screens and dialogs

| ID | Screen | Purpose | Empty or error state |
|---|---|---|---|
| S-1 | Library | Files, projects, recents, starred, trash | "No designs yet" with New design |
| S-2 | Design editor | Main workspace | An empty page hints: "Press F to draw a frame" |
| S-3 | Variables | Table of collections, modes and values | "No variables yet" with Create collection |
| S-4 | Present | Plays a prototype in its own window | "Add a starting point to play this page" |
| S-5 | Dev mode | Measurements, code, assets, annotations | "Select a layer to inspect it" |
| S-6 | Board editor | Whiteboard with its own toolbar | Hint for adding a sticky |
| S-7 | Deck editor | Slide list, slide, speaker notes | Starts with one empty slide |
| S-8 | Slide presentation | Fullscreen slides | none |
| S-9 | Actions | Command palette, `Ctrl+K` | "No matching action" |
| S-10 | Export | Several layers, formats and scales | Lists each file that failed and why |
| S-11 | Settings | Library folder, nudge distance, canvas colors, MCP | none |
| S-12 | Shortcuts | Searchable list, generated from the commands | none |
| S-13 | Widget gallery | Every interface component in every state | none |
| S-14 | Recovery | After a crash: open the recovered or the last saved copy | Names both dates |
| S-15 | Missing fonts | Pick replacements | Lists affected layers |
| S-16 | Library update | Review changed components before accepting | "Everything is up to date" |

## 5. Interface design system

The app's own interface is the first design system you will study. It lives in `draftnook-ui` and is visible in the widget gallery (S-13).

**Direction:** a warm graphite workshop with an amber marker. The layout is familiar from the reference, but its blue, its icons and its logo are not copied. Desigma's trademark policy also forbids using its name or logo for another product.

### 5.1 Tokens

Primitive tokens name raw values. Semantic tokens name a purpose and point to a primitive. **Widgets may only use semantic tokens.** Each theme is one table.

| Semantic token | Dark | Light | Use |
|---|---|---|---|
| `surface.app` | `#1B1A18` | `#EAE7E1` | Behind panels |
| `surface.panel` | `#242321` | `#FAF8F5` | Side panels, toolbar, menus |
| `surface.field` | `#302E2B` | `#EFECE6` | Inputs, segmented controls |
| `surface.selected` | `#403C37` | `#E0DBD1` | Rows and parts that are chosen, such as an open panel |
| `border.subtle` | `#393632` | `#DFDAD1` | Dividers |
| `border.strong` | `#7E7A73` | `#857F75` | Control outlines that must be visible |
| `text.primary` | `#F2F0EC` | `#1F1D1A` | Text, active icons |
| `text.muted` | `#A8A49C` | `#625C53` | Labels, inactive icons |
| `accent` | `#F2A33A` | the same | The area of the active tool and of the primary action |
| `accent.hover` | `#FFBD66` | the same | The accent while the pointer is over it |
| `accent.line` | `#F2A33A` | `#AD4F08` | Focus ring, text cursor, check marks, marks for dragging |
| `text.on-accent` | `#1B1A18` | the same | Text on the accent |
| `canvas.background` | `#151412` | `#E4E2DD` | Behind transparent pages, and the outline view |
| `canvas.selection` | `#4DB6A6` | `#0B665F` | Selection, size label |
| `canvas.on-selection` | `#10201D` | `#FFFFFF` | Text on the selection and component color |
| `canvas.handle` | `#FFFFFF` | the same | The inside of handles, text on a guide |
| `canvas.text` | `#A8A49C` | `#4F4A43` | Names of frames |
| `canvas.component` | `#B794F6` | `#6D28D9` | Components and instances |
| `canvas.guide` | `#BE185D` | the same | Smart guides, gaps and distances |
| `preview.background` | `#E4E2DD` | the same | Behind small pictures of layers |
| `shadow.float` | black, 40% | `#3A2F1F`, 18% | Below what floats: menus, dialogs, the toolbar |
| `status.danger` | `#F47C6C` | `#B42318` | Errors, always with text or an icon |
| `status.success` | `#6CC08B` | `#1E7A45` | Success, always with text or an icon |

**Amber areas only mean two things:** the tool in use and the main action. Everything else that is chosen is gray, with an outline or a stronger text.

The tests in `tokens.rs` measure the contrast in both themes: at least 4.5:1 for text and 3:1 for lines.

**The marks on the canvas follow the page, not the theme.** A page keeps its color in the file. So the `canvas` colors come from the table that has more contrast on this color.

| Scale | Values |
|---|---|
| Spacing | 2, 4, 8, 12, 16, 24 |
| Radius | 4 (checkbox), 6 (control), 8 (menu), 10 (card), 14 (toolbar) |
| Control height | 28, 32 for the buttons of a screen, 36 in the toolbar and the rail |
| Type | Inter: 11 label, 12 body, 14 title, 16 dialog title, 22 screen title |
| Weight | 400, 500 for buttons, tabs and chosen rows, 600 for titles and the main action |
| Icons | Lucide, 16 px, or 20 px in the toolbar |

### 5.2 Widgets

Button, icon button, segmented control, text field, number field, dropdown, checkbox, toggle, slider, color swatch, color picker, menu, context menu, tooltip, tab, tree row, panel section, dialog, message toast, empty state.

Each has these states where they apply: default, hover, pressed, focused, disabled, mixed (several values selected), error.

**Number field:** drag its label to change it, arrow keys step by 1, Shift by 10, and it accepts simple math such as `390/2`. Enter or leaving the field applies, Esc restores.

### 5.3 Accessibility

- Everything except freehand drawing can be done with the keyboard, with a visible focus ring.
- Icon buttons have a name, a tooltip and their shortcut.
- Color is never the only signal.
- The interface scales with the Windows display setting and with a zoom option.

## 6. Features

IDs are stable. Milestones and commit messages refer to them.

### Canvas and view

| ID | Feature |
|---|---|
| CAN-1 | Pan with Space-drag, middle mouse and scroll. Zoom at the pointer with Ctrl+scroll, from 2% to 6400% |
| CAN-2 | Zoom in and out (`Ctrl+Plus`, `Ctrl+Minus`), to 100% (`Ctrl+0`), fit all (`Shift+1`), zoom to selection (`Shift+2`) |
| CAN-3 | Frame names above frames, click to select, double-click to rename |
| CAN-4 | Pixel grid at high zoom, rulers, draggable guides |
| CAN-5 | Outline view, hide interface |
| CAN-6 | Pages: add, rename, reorder, duplicate, delete, background color |

### Selection and editing

| ID | Feature |
|---|---|
| SEL-1 | Click selects the outermost layer, double-click goes deeper, Ctrl+click selects the deepest. Enter and Shift+Enter move to children and parent |
| SEL-2 | Shift+click adds or removes. Dragging on empty canvas draws a selection box |
| SEL-3 | Move by dragging, Shift locks the axis. Arrow keys move 1, Shift+arrow 10, both can be changed |
| SEL-4 | Resize with 8 handles. Shift keeps proportions, Alt resizes from the center |
| SEL-5 | Smart guides snap to edges, centers, equal gaps and guides. Holding Ctrl turns snapping off |
| SEL-6 | Hold Alt to measure the distance to another layer |
| SEL-7 | Cut, copy, paste, paste in place, paste over selection, duplicate (`Ctrl+D`), Alt-drag to copy. Paste works between files |
| SEL-8 | Copy and paste properties |
| SEL-9 | Align, distribute, tidy up |
| SEL-10 | Group, ungroup, frame selection, reorder forward and back |
| SEL-11 | Rotate at corners and by number, Shift steps by 15 degrees. Flip horizontally and vertically |
| SEL-12 | Scale tool (`K`) also scales strokes, radii and text |
| SEL-13 | Select layers with the same fill, stroke, text style or component |
| SEL-14 | Editing several layers shows "Mixed" and applies to all as one undo step |
| SEL-15 | Undo and redo without a fixed limit while the file is open |

### Layers

| ID | Feature |
|---|---|
| LAY-1 | Frame, with presets for common devices, clipping and nesting. Dragging a layer over a frame moves it inside |
| LAY-2 | Rectangle with independent corner radii |
| LAY-3 | Ellipse, with arc and ring settings |
| LAY-4 | Line and arrow |
| LAY-5 | Polygon and star |
| LAY-6 | Image: place, paste, or drop from Explorer. Fill, fit, crop and tile |
| LAY-7 | Section, to organize the canvas |
| LAY-8 | Layer tree: nesting, drag to reorder, rename, collapse, search. Synchronized with the canvas selection |
| LAY-9 | Hide and lock. Locked layers cannot be selected on the canvas |
| LAY-10 | Rename several layers with a pattern |

### Text

| ID | Feature |
|---|---|
| TXT-1 | Click for auto width, drag for fixed width. Auto width, auto height and fixed size |
| TXT-2 | Edit on the canvas: caret, selection, word movement, clipboard, keyboard layouts and IME input |
| TXT-3 | Family, weight, italic, size, line height, letter spacing, paragraph spacing |
| TXT-4 | Horizontal and vertical alignment, case, underline, strikethrough, list style |
| TXT-5 | Truncate with an ellipsis after a number of lines |
| TXT-6 | Inter is included, installed Windows fonts are available. Missing fonts are reported and never replaced silently in the file |
| TXT-7 | Convert text to paths |

### Appearance

| ID | Feature |
|---|---|
| APP-1 | Several fills per layer: reorder, hide, opacity each |
| APP-2 | Solid color. Picker with HEX, RGB, HSL, HSB, eyedropper and colors used on the page |
| APP-3 | Linear, radial, angular and diamond gradients, edited on the canvas |
| APP-4 | Image fill and pattern fill |
| APP-5 | Several strokes: inside, center, outside, per side, dashes, caps and joins |
| APP-6 | Drop shadow and inner shadow, several per layer |
| APP-7 | Layer blur and background blur, uniform or progressive |
| APP-8 | All common blend modes, on layers and fills |
| APP-9 | Noise, texture and glass effects |
| APP-10 | Corner smoothing |
| APP-11 | Masks: alpha, outline and brightness |
| APP-12 | Selection colors: list all colors in a selection and change each everywhere |

### Vector

| ID | Feature |
|---|---|
| VEC-1 | Pen tool: corners, curves, closing and continuing paths |
| VEC-2 | Edit points and handles, add, delete, convert, join |
| VEC-3 | Pencil with smoothing |
| VEC-4 | Union, subtract, intersect and exclude. The parts stay editable |
| VEC-5 | Flatten, outline stroke, simplify |
| VEC-6 | Fill inside a closed area with the paint bucket |

### Layout

| ID | Feature |
|---|---|
| AUT-1 | Auto layout (`Shift+A`): row or column, gap, padding per side |
| AUT-2 | Alignment, and gap "auto" to spread items |
| AUT-3 | Sizing per axis: fixed, hug or fill, with minimum and maximum |
| AUT-4 | Wrap, with a separate gap between rows |
| AUT-5 | Drag to reorder with an insertion marker. Ignore auto layout for single layers |
| AUT-6 | Grid: columns, rows, spans, fixed and flexible tracks |
| AUT-7 | Constraints for layers in normal frames: left, right, both, center, scale |
| AUT-8 | Layout guides: columns, rows and grid |

### Components

| ID | Feature |
|---|---|
| CMP-1 | Create a component (`Ctrl+Alt+K`), place instances from Assets or by copying |
| CMP-2 | Changing the component updates all instances in the same undo step |
| CMP-3 | Override text, fills, strokes, effects, visibility and nested instances. Reset one or all |
| CMP-4 | Go to main component, detach, swap instance |
| CMP-5 | Combine as variants, with a picker per property |
| CMP-6 | Boolean, text and instance-swap properties |
| CMP-7 | Prevent a component from containing itself, directly or indirectly |
| CMP-8 | Deleting a component keeps its instances working and offers to restore it |
| CMP-9 | Description and documentation link |

### Variables and styles

| ID | Feature |
|---|---|
| VAR-1 | Color, number, text and boolean variables in collections, with groups |
| VAR-2 | Modes such as Light and Dark, with a value per mode |
| VAR-3 | A variable can point to another one. Loops are refused |
| VAR-4 | Bind to fills, strokes, effects, sizes, spacing, radii, text and visibility |
| VAR-5 | Choose a mode for a page or frame. Layers inside inherit it |
| VAR-6 | Color, text, effect and layout guide styles: create, apply, edit, detach |
| VAR-7 | Import and export variables as design token JSON |
| VAR-8 | Deleting a used variable first shows where it is used, then keeps the current values |

### Files and library

| ID | Feature |
|---|---|
| FIL-1 | New, open, save, save as, autosave, unsaved marker |
| FIL-2 | Recovery after a crash |
| FIL-3 | Library in a folder you choose: projects, nested folders, recents, starred, search, grid and list. Cards show if a file is a design, a board or a deck |
| FIL-4 | Thumbnails, rename, move, duplicate, trash with restore |
| FIL-5 | One file per window, several windows at once. The same file cannot be opened for editing twice |
| FIL-6 | Publish components, styles and variables of a file as a shared local library |
| FIL-7 | Enable libraries per file. Used items are copied into the file, so it works alone. Review updates |
| FIL-8 | Import SVG as editable layers. Import PNG, JPG and WebP. Report anything unsupported |

Library folders are normal Windows folders. Starred and recent files are stored in one small JSON file next to them, so files stay usable without the app.

### Export and dev mode

| ID | Feature |
|---|---|
| EXP-1 | PNG and JPG at any scale, with suffix. Several settings per layer |
| EXP-2 | SVG with real vectors. Effects SVG cannot express are embedded as an image and reported |
| EXP-3 | PDF, one page per frame, text selectable where fonts allow it |
| EXP-4 | Copy as PNG, SVG or CSS. Export several layers at once |
| DEV-1 | Inspect position, size, spacing, box model, colors, type and variables |
| DEV-2 | Distances by hovering another layer |
| DEV-3 | Code: CSS, Tailwind, React, Vue, SwiftUI, Jetpack Compose, Flutter. Uses variable names |
| DEV-4 | Annotations, links, and "Ready for dev" status |

### Prototype

| ID | Feature |
|---|---|
| PRO-1 | Starting points and named flows |
| PRO-2 | Drag a connector from a layer to a target frame |
| PRO-3 | Triggers: click, drag, hover, press, mouse enter and leave, key, delay |
| PRO-4 | Actions: navigate, back, scroll to, open link (asks first), open, swap and close overlay |
| PRO-5 | Transitions: instant, dissolve, move, push, slide, with easing and springs |
| PRO-6 | Smart Animate between layers with the same name |
| PRO-7 | Scrolling frames, fixed and sticky layers |
| PRO-8 | Change to variant, with interactive component states |
| PRO-9 | Set variable, set mode, conditions with a small safe expression language |
| PRO-10 | Present window: device frame, fit options, restart, hotspot hints. Never changes the file |

### Boards and decks

| ID | Feature |
|---|---|
| BRD-1 | Sticky notes in several colors, text shrinks to fit, Tab creates the next |
| BRD-2 | Shapes with text, sections that carry their content |
| BRD-3 | Connectors that attach to shapes, route around them and follow them |
| BRD-4 | Marker, highlighter, eraser |
| BRD-5 | Stamps, tables, code blocks with highlighting |
| DCK-1 | 16:9 slides with thumbnails: add, duplicate, reorder, delete |
| DCK-2 | Speaker notes per slide |
| DCK-3 | Fullscreen presentation with keyboard control |
| DCK-4 | Export slides as PDF |

Boards and decks use the same document, renderer and file format as designs, with a different toolbar and side panel.

### Commands and MCP

| ID | Feature |
|---|---|
| CMD-1 | Each command is defined once with name, shortcut and availability. Menus, palette and shortcut list are generated from it |
| CMD-2 | Figma-compatible shortcuts, see section 7 |
| CMD-3 | Command palette, main menu, context menus on canvas, layers, pages and assets |
| CMD-4 | Find and replace text, find layers, missing fonts, contrast check |
| MCP-1 | Read: open file, pages, selection, layer details, variables, components, screenshot |
| MCP-2 | Write: create, change, move and delete layers, components and variables, through operations. One request is one undo step |
| MCP-3 | Off by default. Listens on this computer only, requires a random token and checks the request origin. Settings show status and a copyable setup |
| MCP-4 | Every change by an agent is shown in the app and can be undone. File access is limited to the open document |

## 7. Shortcuts

| Keys | Action | Keys | Action |
|---|---|---|---|
| `V` | Move | `Ctrl+G` / `Ctrl+Shift+G` | Group / ungroup |
| `K` | Scale | `Ctrl+Alt+G` | Frame selection |
| `F` | Frame | `Shift+A` | Add auto layout |
| `R` / `O` / `L` | Rectangle / ellipse / line | `Ctrl+Alt+K` | Create component |
| `P` / `Shift+P` / `B` | Pen / pencil / paint bucket | `Ctrl+Alt+B` | Detach instance |
| `T` | Text | `Ctrl+D` | Duplicate |
| `Ctrl+Shift+K` | Place image | `Ctrl+R` | Rename |
| `I` | Eyedropper | `Ctrl+Shift+H` / `Ctrl+Shift+L` | Hide / lock |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo | `[` / `]` or `Ctrl+Shift+Down` / `Up` | Send to back / bring to front |
| `Ctrl+K` | Actions | `Alt+A/D/W/S/H/V` | Align |
| `Ctrl+F` | Find and replace | `F1` | Keyboard shortcuts |
| `Ctrl+S` | Save now | `Shift+D` / `Ctrl+Alt+Enter` or `F5` | Dev mode / present |
| `Ctrl+Shift+E` | Export | `Ctrl+\` or `Ctrl+.` | Hide interface |
| `Shift+R` / `Shift+G` | Rulers / layout guides | `Ctrl+Shift+3` | Outline view |
| `Ctrl+A` | Select all beside the selection | `Shift+Enter` / `Enter` | Select parent / children |
| `N` / `Shift+N` | Select next / previous layer | `Ctrl+Plus` / `Ctrl+Minus` | Zoom in / out |
| `Shift+S` | Section | `Shift+H` / `Shift+V` | Flip |
| `Ctrl+J` / `Ctrl+E` / `Ctrl+Alt+O` | Join points / flatten / outline strokes | `Alt+Shift+U/S/I/E` / `Ctrl+Alt+M` | Union, subtract, intersect, exclude / use as mask |

On a board, some keys choose other tools: `S` sticky note, `X` connector, `M` / `Shift+M` marker / highlighter, `Shift+E` eraser, `E` stamp, `Shift+T` table, `C` code. In a text, `Tab` creates the next sticky note or goes to the next cell. In a deck, `Ctrl+M` adds a slide.

Single-letter shortcuts are off while typing. Matching follows the typed character, so German and other keyboard layouts work. Alternatives must exist for keys that need AltGr, such as `[`, `]` and `\`.

## 8. Quality

| Budget | Target |
|---|---|
| Panning and zooming, 1,000 layers, 2560x1440 | Under 16 ms per frame |
| Dragging a layer on that page | Under 33 ms per update |
| Opening a file with 1,000 layers | Under 1 second |
| Start to usable window | Under 2 seconds |

These are targets for release builds. An advance test on 2026-12-22 needed about 22 ms to draw 1,000 simple layers, so drawing everything again for each frame is too slow for panning. M2 therefore moves the last image while the new one is rendered in the background, and adds the benchmark. Tiles come only if that is not enough. The measured results are in [milestone 2](docs/milestones/milestone_02.md#result) and, for the finished app, in [milestone 30](docs/milestones/milestone_30.md#measured-speed).

**Tests**

- `doc`: applying an operation and then its reverse gives back the same document. Invalid operations change nothing.
- `scene`: layout, instances, variables and hit testing with small, hand-checked examples.
- `render`: small scenes compared with saved images, using the included font. A failure writes a difference image. Reference images only change in a commit that says why.
- `file`: save and load round trip, every old version, damaged and hostile files.
- Interface: each milestone has a short list of things to try by hand.

**Before every commit**

```text
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run
```

**Code rules:** no `unwrap` on input from files, users or MCP. Errors name what failed and what to do. No `unsafe`. A dependency needs a reason in its commit message.

**Commits:** one idea each, ideally under 200 changed lines without generated files and images.

```text
canvas: zoom at the pointer (CAN-1)

What:  Ctrl+scroll zooms and keeps the point under the pointer in place.
Why:   Zooming at the center makes you lose your place.
Rust:  View is a small Copy struct, so passing it around needs no borrowing.
Read:  crates/draftnook-editor/src/view.rs, start at zoom_at
Try:   cargo run, then Ctrl+scroll over a corner of a rectangle.

Co-Authored-By: ...
```

## 9. Milestones

Each milestone is one branch and ends in something you can try. The bullets are the planned commits. When a milestone is planned in detail, a bullet may be split further, but never merged into a larger one. Each bullet includes its tests.

**Overview:** M0 to M14 lead to the first usable version. M15 to M30 complete the product.

### Part A: a basic editor

**M0: An empty app that runs**
Try: `cargo run` opens a DraftNook window.
1. Git repository, workspace, license files, `draftnook-app` opening an empty window
2. The other 12 crates, each with one sentence explaining its responsibility
3. Lints, formatting, optimized dependencies in debug builds, README with the commands

**M1: The interface shell** (S-2, S-13)
Try: open the gallery and use every widget with mouse and keyboard.
1. Primitive and semantic tokens, applied to egui
2. Inter and icons
3. Widget gallery, opened with `cargo run -- --gallery`
4. Buttons, icon buttons, tooltips
5. Text field, then number field with dragging and math (two commits)
6. Dropdown, segmented control, checkbox, toggle, tabs
7. Editor layout: rail, left panel, canvas area, inspector, toolbar frame

**M2: Rectangles on a canvas** (CAN-1, CAN-2)
Try: pan and zoom around a sample page.
1. Document, page, node, and a rectangle with a solid fill
2. Scene from a document
3. Render the scene with tiny-skia, first reference image
4. Show it on the canvas, sharp on high-DPI screens
5. Pan, then zoom at the pointer, then zoom commands (three commits)
6. Benchmark with 1,000 layers
7. Render in the background and move the last image while panning

**M3: Draw, move, undo** (SEL-3, SEL-4, SEL-15, LAY-2, CMD-1)
Try: draw rectangles, move and resize them, undo everything.
1. Operations with reverse
2. Transactions and history
3. Command list with shortcuts, starting with undo and redo
4. Hit testing and click selection with overlay
5. Rectangle tool
6. Move by dragging and with arrow keys
7. Resize handles, then Shift and Alt (two commits)
8. Delete

**M4: Structure** (CAN-3, CAN-6, SEL-1, LAY-1, LAY-3, LAY-4, LAY-5, LAY-8, LAY-9)
Try: build nested frames and rearrange them in the layer tree.
1. Frames with children and clipping
2. Frame tool, presets, names on the canvas
3. Selecting into nested layers
4. Moving layers into and out of frames
5. Ellipse, then line and arrow, then polygon and star (three commits)
6. Layer tree, then drag to reorder (two commits)
7. Rename, hide, lock
8. Pages

**M5: Files** (FIL-1, FIL-2, S-14)
Try: save, close, reopen. Kill the app and recover your work.
1. Write and read `.dnk`
2. Atomic save and version check
3. New, open, save as with file dialogs and unsaved marker
4. Autosave in the background
5. Damaged and hostile file tests
6. Recovery, and the warning when a file changed on disk

**M6: The inspector** (SEL-14, APP-1, APP-2)
Try: change every value of one layer, then of three layers at once.
1. Position and size
2. Opacity and corner radii
3. Color picker, then its input formats (two commits)
4. Fill list
5. Mixed values
6. Eyedropper and page colors

**M7: Text** (TXT-1, TXT-2, TXT-3, TXT-4, TXT-5, TXT-6, S-15)
Try: write a heading and a paragraph, and type umlauts.
1. Shape and measure text with Inter
2. Render glyph outlines, reference images
3. Text tool with auto width, auto height and fixed size
4. Caret and typing, then selection and clipboard, then IME (three commits)
5. Installed fonts and typography controls
6. Alignment, case, decoration and lists
7. Truncation
8. Missing fonts

**M8: Comfortable editing** (SEL-2, SEL-5, SEL-6, SEL-7, SEL-8, SEL-9, SEL-10, CMD-2, CMD-3, S-9)
Try: align a row of cards by feel, then find an action with `Ctrl+K`.
1. Multi-selection, then selection box (two commits)
2. Clipboard and duplicate, then Alt-drag (two commits)
3. Copy properties
4. Group, frame selection, reorder
5. Align and distribute, tidy up
6. Snapping to edges and centers, then equal gaps (two commits)
7. Distance measuring
8. Command palette
9. Main menu and context menus

### Part B: the first usable version

**M9: Images and icons** (LAY-6, APP-4, FIL-8)
Try: drop a photo and an SVG icon onto a screen.
1. Path node and rendering
2. Images as assets in the file
3. Image fill modes and crop
4. Place, paste and drop
5. Import SVG shapes, then groups, gradients and warnings (two commits)
6. Pattern fill

**M10: Rich appearance** (APP-3, APP-5, APP-6, APP-12)
Try: recreate the purple balance card.
1. Linear and radial gradients, then angular and diamond (two commits)
2. Edit gradients on the canvas
3. Stroke position, then dashes, caps and sides (two commits)
4. Drop shadow, then inner shadow (two commits)
5. Selection colors

**M11: Image export** (EXP-1, EXP-4, S-10)
Try: export a screen at 2x and compare it with the canvas.
1. Render one layer to PNG
2. JPG, scale and suffix
3. Export settings in the inspector
4. Export several layers
5. Copy as PNG. SVG and CSS are added in M22 and M24

**M12: Auto layout** (AUT-1, AUT-2, AUT-3, AUT-4, AUT-5)
Try: change a button label and watch the button grow.
1. Rows and columns with gap and padding
2. Alignment and automatic gap
3. Fixed and hug
4. Fill, minimum and maximum
5. Text that wraps inside auto layout
6. Inspector section and `Shift+A`
7. Drag to reorder
8. Wrap, and ignoring auto layout

**M13: Components** (CMP-1, CMP-2, CMP-3, CMP-4, CMP-7, CMP-8)
Try: place ten buttons and change all of them at once.
1. Component and instance, resolved in the scene
2. Create and place instances
3. Refuse components that contain themselves
4. Text overrides, then appearance overrides (two commits)
5. Nested instances and swapping
6. Reset, detach, go to main component
7. Assets panel
8. Deleted components

**M14: Variables and styles** (VAR-1, VAR-2, VAR-3, VAR-4, VAR-5, VAR-6, VAR-8, S-3)
Try: switch a complete screen from light to dark.
1. Collections, variables and resolving, including loops
2. Bind colors, then numbers, text and visibility (two commits)
3. Variables screen
4. Modes, and choosing one for a frame
5. Color styles, then text and effect styles (two commits)
6. Deleting used variables

> **Checkpoint: design one of your own apps in DraftNook.** Collect everything that annoys you, fix the worst, and reorder the milestones below based on what you missed.

### Part C: the complete product

**M15: Library** (FIL-3, FIL-4, FIL-5, S-1, S-11)
Try: organize three files in two projects.
1. Library folder and file list
2. Thumbnails, grid and list
3. Projects and folders
4. Rename, move, duplicate
5. Trash and restore
6. Recents, starred, search
7. Several windows and file locking
8. Settings screen

**M16: Variants and properties** (CMP-5, CMP-6, CMP-9)
Try: one button with size, type and optional icon.
1. Component set
2. Variant picker, keeping overrides when switching
3. Boolean and text properties
4. Instance-swap property
5. Descriptions and links

**M17: Responsive layout** (AUT-6, AUT-7, AUT-8)
Try: resize a phone screen to a tablet.
1. Constraints
2. Layout guides and their styles
3. Grid tracks and placement
4. Grid spans and editing on the canvas

**M18: Transforms and precision** (SEL-11, SEL-12, SEL-13, CAN-4, CAN-5, LAY-7, LAY-10)
Try: rotate a card inside a frame and resize it.
1. Rotation by number, including hit testing
2. Rotate and resize on the canvas
3. Rotated layers in groups and auto layout
4. Flip
5. Scale tool
6. Rulers, guides, pixel grid
7. Outline view
8. Sections, select similar, rename several

**M19: Pen** (VEC-1, VEC-2, VEC-3)
Try: trace a simple logo.
1. Path editing mode with points
2. Draw corners, then curves (two commits)
3. Edit handles, add, delete and convert points
4. Join and continue paths
5. Pencil

**M20: Shape operations** (VEC-4, VEC-5, VEC-6, APP-11, TXT-7)
Try: build an icon from circles and rectangles.
1. Compare the two boolean crates on real shapes, record the choice in the commit message
2. Editable boolean groups
3. Flatten and simplify
4. Outline stroke, text to paths
5. Paint bucket
6. Masks

**M21: Advanced effects** (APP-7, APP-8, APP-9, APP-10)
Try: a frosted navigation bar over a photo.
1. Blend modes
2. Layer blur
3. Background blur, then progressive blur (two commits)
4. Corner smoothing
5. Noise and texture
6. Glass
7. Repeat the benchmark with effects

**M22: SVG and PDF** (EXP-2, EXP-3)
Try: open an exported screen in a browser and a PDF viewer.
1. SVG shapes, then text and gradients (two commits)
2. SVG effects with image fallback, copy as SVG
3. PDF pages and shapes
4. PDF text and fonts

**M23: MCP server** (MCP-1, MCP-2, MCP-3, MCP-4)
Try: ask Claude to add a settings row, then undo it.
1. Local server with token, off by default
2. Reading tools
3. Screenshot tool
4. Writing tools
5. Activity display and settings
6. Security tests: wrong token, wrong origin, invalid operations

**M24: Dev mode** (DEV-1, DEV-2, DEV-3, DEV-4, S-5)
Try: rebuild a card in HTML from the panel alone.
1. Mode and measurements
2. CSS and copy as CSS
3. Tailwind, React and Vue
4. SwiftUI, Compose and Flutter
5. Annotations, links and status

**M25: Prototypes** (PRO-1, PRO-2, PRO-3, PRO-4, PRO-5, PRO-7, PRO-10, S-4)
Try: click through your app like a user.
1. Interactions in the document
2. Prototype tab and connectors
3. Present window with click and navigate
4. Back and overlays
5. Other triggers and actions
6. Transitions and easing
7. Scrolling, fixed and sticky layers

**M26: Smart prototypes** (PRO-6, PRO-8, PRO-9)
Try: a working toggle and a counter.
1. Change to variant
2. Interactive states
3. Set variable and mode, separate from the file
4. Expressions, then conditions (two commits)
5. Smart Animate

**M27: Boards** (BRD-1, BRD-2, BRD-3, BRD-4, BRD-5, S-6)
Try: sketch a user flow.
1. Board file and toolbar
2. Stickies
3. Shapes with text and sections
4. Straight connectors, then routed ones (two commits)
5. Marker, highlighter, eraser
6. Stamps, tables, code blocks (three commits)

**M28: Decks** (DCK-1, DCK-2, DCK-3, DCK-4, S-7, S-8)
Try: present three slides in fullscreen.
1. Deck file and slide list
2. Speaker notes
3. Presentation
4. PDF export

**M29: Shared libraries** (FIL-6, FIL-7, VAR-7, S-16)
Try: use one design system in two files.
1. Publish a file
2. Enable a library, show it in Assets
3. Copy used items into the file
4. Review and accept updates
5. Design token JSON

**M30: Ready to share** (CMD-4, S-12)
Try: install it on a clean Windows account.
1. Find and replace, contrast check
2. Shortcut screen
3. Keyboard and contrast review of the entire interface
4. Performance against section 8
5. App icon, Windows installer with the `.dnk` file association
6. License notices for dependencies, fonts and icons, plus a publishing checklist

## 10. Risks

| Risk | Response |
|---|---|
| The product is huge. Desigma has about 7 MB of Rust source | The checkpoint after M14 is a real product. Later milestones can be dropped or reordered |
| CPU rendering is too slow at high resolution | Benchmark from M2. Only `draftnook-render` would need replacing |
| Text editing takes longer than expected | One style per layer, and M7 stands alone |
| Flexbox does not match Figma's auto layout everywhere | Test the differences in M12. DraftNook's written behavior counts, not exact Figma parity |
| egui changes between versions | Only two crates use it. Update in a separate commit |
| Component overrides become confusing | Overrides address stable IDs, never names or positions |
| An MCP client damages a design | Local only, token, one undo step per request |

## 11. Definition of done

A milestone is finished when:

- all its features work as described here, and its "Try" works from a fresh start
- all four checks in section 8 pass on every commit
- files from earlier milestones still open
- new widgets appear in the gallery, new commands in the palette (from M8)
- this file matches what was built
- the owner has read it, tried it and agreed to merge
