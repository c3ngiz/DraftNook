# Milestone 24: dev mode

**Status:** done, merged on 2026-12-23  
**Branch:** `m24-dev-mode`  
**Based on:** [MVP.md](../../MVP.md), section 9, M24  
**Features:** DEV-1, DEV-2, DEV-3, DEV-4, S-5  
**Needs:** M23 merged

## Result

- Seven commits in place of eleven: CSS and HTML, Tailwind, React and Vue, the three mobile targets, and notes and status each share what they have in common, so they came together.
- The four screens of the example were opened in a browser as HTML, React and Vue, the last two also with Tailwind, each next to its PNG. They look the same, except for the smoothing of letters. With Tailwind, large text in Inter is a little narrower, because browsers choose other letter shapes for it.
- SwiftUI, Compose and Flutter were never compiled. The code says so in its first line.
- React and Vue only get parameters for texts, icons and visibility. Another difference writes the instance out in place.
- Pictures with fixed names: icons and shapes become SVG files, and "Export its pictures…" writes them.
- A grid, a wrapping row and layers outside of their layout get fixed places in the mobile targets.
- Not seen: gradient text, blurs and baseline alignment in the generated HTML, and opening a link of a note.

## Goal

A design can be turned into code without guessing: measurements, variables and code for seven targets.

**Not in this milestone:** generating a complete app, synchronizing with a repository.

**Try at the end:** rebuild a card in HTML from the panel alone.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `app: add dev mode` | S-5, `Shift+D` |
| 2 | `app: measure by hovering` | Distances without Alt |
| 3 | `export: generate CSS` | The basis for all others |
| 4 | `export: generate Tailwind` | Classes |
| 5 | `export: generate React` | Components |
| 6 | `export: generate Vue` | The same structure as a Vue template |
| 7 | `export: generate SwiftUI` | First mobile target |
| 8 | `export: generate Jetpack Compose` | Android |
| 9 | `export: generate Flutter` | The last target |
| 10 | `app: add annotations and links` | Notes for the implementation |
| 11 | `app: add the ready status` | "Ready for dev" |

### Commit 1: `app: add dev mode`

Result: S-5, `Shift+D`

**Build:** an own mode in the toolbar. The canvas can be selected but not changed. The panel shows position, size, box model with padding and gap, colors, typography and variables with a copy button.

**Test:** no command that changes the document is available, except those for annotations and status.

### Commit 2: `app: measure by hovering`

Result: Distances without Alt

**Build:** uses the measuring from M8, permanently active in this mode.

**Test:** the display disappears when you leave the mode.

### Commit 3: `export: generate CSS`

Result: The basis for all others

**Build**

- `code/model.rs`: `describe(scene, node) -> StyleModel` with layout, sizes, colors, type and effects, independent of the language.
- `code/css.rs`: turns it into CSS. Auto layout becomes flexbox or grid, variables become `var(--surface-card)`.
- "Copy as CSS" in the menu.

**Choices:** there are now seven targets, so the shared model has a real purpose.

**Learn:** separate "what is it" from "how do I write it".

**Test:** saved texts per example. A layer with settings that CSS does not know gets a comment.

### Commit 4: `export: generate Tailwind`

Result: Classes

**Build:** standard classes where the value fits exactly, otherwise `p-[13px]`.

**Test:** exact and odd values.

### Commit 5: `export: generate React`

Result: Components

**Build:** structure as JSX with CSS or Tailwind. Components become names with props from their properties. Texts and names are escaped.

**Test:** a text with `{`, `<` and quotation marks.

### Commit 6: `export: generate Vue`

Result: The same structure as a Vue template

**Build:** a single-file component. It shares the style output with React.

**Test:** a text with `{{`.

### Commit 7: `export: generate SwiftUI`

Result: First mobile target

**Build:** `HStack` and `VStack` for auto layout, sizes, colors, type.

**Choices:** the output is a starting point and says so. We do not compile it, because these tools do not exist on Windows or are very large.

**Test:** saved texts for the same five examples as CSS.

### Commit 8: `export: generate Jetpack Compose`

Result: Android

**Build:** `Row` and `Column` with modifiers.

**Test:** the same five examples.

### Commit 9: `export: generate Flutter`

Result: The last target

**Build:** `Row`, `Column` and `Container`.

**Test:** the same five examples.

### Commit 10: `app: add annotations and links`

Result: Notes for the implementation

**Build:** `Node.annotations` with text and the property it is about, shown as a numbered sign on the canvas in dev mode. Links only with `https`.

**Test:** they never appear in exports.

### Commit 11: `app: add the ready status`

Result: "Ready for dev"

**Build:** a status on frames with date. If something changes afterwards, it shows "changed since". A list of all ready frames.

**Test:** moving the frame on the page does not count as a change, but its content does.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Seven languages mean a lot of upkeep | CSS, Tailwind and React first. After those, check whether you need the others |
| Generated code looks correct but is not | Check the web examples in a real browser against the PNG |

## Done when

- [ ] All 11 commits exist, and the app runs at each one
- [x] A card can be rebuilt in HTML with only this panel and looks the same
- [x] Variables appear with their names in all languages that support it
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m24-dev-mode` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does the shared model come before the first language?
