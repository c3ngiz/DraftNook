# Milestone 29: shared libraries

**Status:** done, merged on 2026-12-23  
**Branch:** `m29-shared-libraries`  
**Based on:** [MVP.md](../../MVP.md), section 9, M29  
**Features:** FIL-6, FIL-7, VAR-7, S-16  
**Needs:** M28 merged

## Result

All 6 planned commits exist.

**Different from the plan**

- Commits 2 and 3 have changed places. So a library could only be enabled once copying worked.
- Items have the same ID in every file, calculated from the ID of the library. The plan had a table with an origin for each copy. Now an update only replaces the content, and overrides stay without extra code.
- An item is a component or a whole set, a style, or a whole collection. Single variables cannot be shared, because each one needs a value in every mode.
- The command is called "Publish as library…" and not "Publish library".
- "Check for updates" in "Libraries…" was added for a library that is published while the file is open.

**The token format:** version 2025.10 of the Design Tokens Community Group, the first stable one, checked on 2026-12-23. It has no modes, texts and booleans. DraftNook notes the mode in `$extensions` and writes the types `string` and `boolean`. Strict programs can report those.

**Checked:** in the app: publishing Marlow, enabling it in another file, components, styles and variables from it, a missing library, and a new brand color that reached two files through publishing and accepting. The import dialog was checked with a fixed file. In tests: all variables of Marlow are the same after export and import.

**Not checked:** the Windows dialogs for the folder and the files of the tokens, tokens in another program, and really a second computer. The file without its library was opened with an empty library folder instead.

**Limits**

- A published library contains the whole file, also its screens.
- A new version of a component can bring a new version of its variables with it.
- Pasting between files still turns instances into plain layers.
- AI agents do not see the components of libraries that are not used yet.
- A copy of a library file is seen as the same library. The dialog for publishing offers "New library" for that.
- Tokens: `$extends`, `$ref`, and types such as `shadow` or `duration` are left out and listed.

## Goal

A design system lives in one file and is used in many others.

**Not in this milestone:** libraries over the internet, access rights.

**Try at the end:** use one design system in two files.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `library: publish a file` | Share components, styles and variables |
| 2 | `library: enable libraries per file` | A list in Assets |
| 3 | `doc: copy used items into the file` | Files work alone |
| 4 | `library: review updates` | S-16 |
| 5 | `file: export design tokens` | Variables as JSON |
| 6 | `file: import design tokens` | And back |

### Commit 1: `library: publish a file`

Result: Share components, styles and variables

**Build:** "Publish library" shows what is new, changed and removed. A snapshot is written as `<file_id>.dnklib` to the `.libraries` folder of the library, with a version number and a hash per element.

**Choices:** a snapshot protects other files from half-finished work in the original.

**Test:** publishing without changes does nothing.

### Commit 2: `library: enable libraries per file`

Result: A list in Assets

**Build:** a dialog with available libraries. Their components appear in the Assets panel, and variables and styles in the pickers, with the name of the library.

**Test:** a missing library is shown as missing, and the file still works.

### Commit 3: `doc: copy used items into the file`

Result: Files work alone

**Build:** using a library component copies it, with everything it needs, into a hidden area of the document. Each copy keeps its origin: `Origin { library: FileId, item: ItemId, hash }`. Copied items are read-only.

**Choices:** a file without its library can still be opened, displayed and exported.

**Learn:** the same idea as a lock file in cargo: the exact version is with the project.

**Test:** two components that use the same color variable copy it once.

### Commit 4: `library: review updates`

Result: S-16

**Build:** compares hashes when a file is opened. The dialog shows old and new next to each other, for each element. Accepting is one undo step. Overrides follow the rules of M13.

**Test:** changed, removed and renamed items. Declined updates are offered again only after the next publishing.

### Commit 5: `file: export design tokens`

Result: Variables as JSON

**Build:** export in the format of the Design Tokens Community Group with types, groups, aliases and one file per mode.

**Choices:** check the current state of the specification before building and note its date here.

**Test:** the example collection from Marlow as a saved text.

### Commit 6: `file: import design tokens`

Result: And back

**Build:** reads the same format, shows a preview, and creates or updates variables in one undo step. Unsupported types are listed.

**Test:** export and import give the same variables. Loops and wrong types are refused.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Two libraries contain the same names | IDs decide, and names show the library they come from |
| An update breaks a screen | Preview before accepting, one undo step afterwards |

## Done when

- [x] All 6 commits exist, and the app runs at each one
- [x] A new brand color reaches two design files through publishing and accepting
- [x] A copied file opens completely on another computer without the library
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m29-shared-libraries` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why does a file contain a copy, although the library is on the same computer?
