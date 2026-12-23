# Milestone 28: decks

**Status:** done, merged on 2026-12-23  
**Branch:** `m28-decks`  
**Based on:** [MVP.md](../../MVP.md), section 9, M28  
**Features:** DCK-1, DCK-2, DCK-3, DCK-4, S-7, S-8  
**Needs:** M27 merged

## Result

All 5 planned commits exist.

**Different from the plan**

- The canvas always contains all slides, in rows of four. Clicking a slide in the list zooms to it, and the button with the grid shows all of them. So there is no second state in which some slides are hidden, but the neighbors can be visible at the edge.
- Every frame directly on the page is a slide. After each change, all slides return to their places, and a deck without a slide gets an empty one.
- Notes are written into the document with every key, so they cannot get lost.
- New text on a slide has the size 48.

**Checked:** in the app: adding, dragging, the menu, notes with undo, and the presentation, which ran inside of a small window. In tests: order and text of the PDF, hidden slides, black borders. Drawing a screen of Marlow takes 11 to 25 ms in full HD and up to 71 ms in 4K, and the next slide is prepared in advance.

**Not checked:** real fullscreen on a screen, the two PDF commands with the Windows folder dialog, and a second screen.

**Limits**

- The show uses the deck as it was when it started.
- There are no transitions, and prototypes do not run on slides.
- Layers beside the slides stay where they are when slides move.

## Goal

Slides can be designed with the same tools as screens, presented and exported.

**Not in this milestone:** slide transitions, templates, a second screen for the speaker.

**Try at the end:** present three slides in fullscreen.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `doc: add deck files` | S-7 |
| 2 | `app: add the slide list` | Thumbnails on the left |
| 3 | `app: add speaker notes` | A field below the slide |
| 4 | `app: present slides` | S-8, `F5` |
| 5 | `export: export decks as PDF` | One page per slide |

### Commit 1: `doc: add deck files`

Result: S-7

**Build:** `DocumentKind::Deck`. Each slide is a frame of 1920 x 1080 on a single page, and the order of the frames is the order of the slides. A new deck starts with one slide. "New deck" in the library.

**Choices:** slides are frames, so all tools, components and variables work without extra code.

**Test:** a deck always has at least one slide.

### Commit 2: `app: add the slide list`

Result: Thumbnails on the left

**Build:** previews, adding, duplicating, deleting, dragging to reorder. A switch changes to the normal layer tree. The canvas shows one slide or all in an overview.

**Test:** previews are renewed only for changed slides.

### Commit 3: `app: add speaker notes`

Result: A field below the slide

**Build:** `Node.notes`, plain text, one undo step per editing session. Never part of an export.

**Test:** save and load.

### Commit 4: `app: present slides`

Result: S-8, `F5`

**Build:** fullscreen without controls, with Right, Space and Page Down for forward, Left and Page Up for back, Home, End, and Esc to leave. It starts at the current slide. The next slide is prepared in advance.

**Test:** the first and last slide, and the aspect ratio on other screens with black borders.

### Commit 5: `export: export decks as PDF`

Result: One page per slide

**Build:** uses the PDF export from M22 for all slides in order, or for the current one.

**Test:** the number and order of pages, no notes in the text of the PDF.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- egui 0.38 can switch a window to fullscreen (`ViewportCommand::Fullscreen`).

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| You may not need decks | Decide after the checkpoint in M14. No other milestone depends on this one |

## Done when

- [x] All 5 commits exist, and the app runs at each one
- [x] A deck with ten slides can be presented without visible waiting between slides
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m28-decks` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Which code of earlier milestones makes this one so small?
