# Milestone 5: files

**Status:** done, merged on 2026-12-23  
**Branch:** `m05-files`  
**Based on:** [MVP.md](../../MVP.md), section 9, M5  
**Features:** FIL-1, FIL-2, S-14  
**Needs:** M4 merged

## Result

All checks passed before every commit. I tried saving, the dialogs, recovery and the question about changed files with simulated input. The crash was a process that ended without closing the app.

**Not tried:** the Windows file dialogs themselves, because they need a person. Please open and save one file.

Trying extreme but valid files crashed the app in three ways: out of memory, a panic in tiny-skia, and too many nested calls. The limits below come from that.

| Change from the plan | Reason |
|---|---|
| Nesting ends at 100 levels instead of 1,000 | 1,000 levels crashed the app |
| Lengths end at 10 million, also for operations | Larger numbers crashed the drawing. Because operations have the same limit, a file you can save can also be opened |
| No limit for the number of layers | The size limit of 200 MB already covers it |
| Two seconds count from the first change, not the last one | Constant work would otherwise put off saving forever |
| A file with a place on the disk is saved when closing, without a question | It is saved automatically anyway. The question remains for new files and if saving fails |
| Extra commits: dialogs, Esc in dialogs, and a fix for renaming frames from M4 | Needed here, or found while testing |

Known limits: `Ctrl+S` does nothing while you type in a text field. Several recovered copies are offered one per start.

## Goal

Work survives closing the app and also crashes. The `.dnk` format exists, is versioned, and does not trust its input.

**Not in this milestone:** the library with projects and thumbnails (M15), the Windows file association (M30), images in files (M9).

**Try at the end:** save, close, reopen. Kill the app and recover your work.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `file: write and read .dnk` | The format exists |
| 2 | `file: save safely and check versions` | A crash cannot destroy a file |
| 3 | `app: open and save files` | `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S` |
| 4 | `app: save automatically` | Two seconds after the last change |
| 5 | `file: refuse damaged and hostile files` | Bad files give messages, not crashes |
| 6 | `app: recover after a crash` | S-14 |

### Commit 1: `file: write and read .dnk`

Result: The format exists

**Build**

- `serde` derives in `draftnook-doc`. IDs are stored as numbers, colors as `#RRGGBBAA`.
- `draftnook-file`: `write(document, impl Write + Seek)` and `read(impl Read + Seek) -> Result<Document, FileError>` with `manifest.json` and `document.json` in a zip.

**Choices:** colors are rounded to 8 bits per channel, which keeps files readable. JSON is written with line breaks, so you can inspect it.

**Learn:** `serde` generates reading and writing code from your structs. Derives are code written by the compiler.

**Test:** save and load give an equal document. A sample file is kept in `tests/files/v1.dnk` forever.

**Try:** rename a copy to `.zip` and look inside.

### Commit 2: `file: save safely and check versions`

Result: A crash cannot destroy a file

**Build**

- `save_to(path)`: write a temporary file in the same folder, `sync_all`, then rename it over the old one.
- `format_version` with a list of upgrade steps from JSON to JSON. It is empty for now.
- A newer version returns `FileError::TooNew`.

**Learn:** on the same drive, a rename replaces the old file in one step. There is never a half-written file under the real name.

**Test:** a write error leaves the old file untouched and no temporary file behind.

### Commit 3: `app: open and save files`

Result: `Ctrl+N`, `Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`

**Build:** file menu, Windows dialogs through `rfd`, file name and unsaved marker in the title. Closing with unsaved changes asks: save, discard or cancel. `draftnook file.dnk` opens a file directly.

**Choices:** "unsaved" means that the history position differs from the saved one. Undoing back to the saved state removes the marker.

**Learn:** paths are `PathBuf`, not `String`, because Windows file names are not always valid text.

**Test:** the marker after change, save, undo and redo.

### Commit 4: `app: save automatically`

Result: Two seconds after the last change

**Build:** a save thread that receives a copy of the document. An error appears as a message with "Save as", and the marker remains. Closing waits until saving is finished.

**Choices:** a file that was never saved goes only to the recovery folder. Autosave does not invent a location for you.

**Test:** several quick changes lead to one save. The newest state wins.

### Commit 5: `file: refuse damaged and hostile files`

Result: Bad files give messages, not crashes

**Build**

- Limits: 200 MB per entry and 1 GB in total after unpacking, 1,000 levels of nesting, 1 million nodes. The limits count what is actually read, not what the zip claims.
- `Document::validate()`: every parent and child exists, each node has one parent, no loops, all numbers finite.

**Choices:** entries are read by their known names and never written to disk, so a manipulated path inside the zip has no effect.

**Learn:** a trust boundary: check once when the file comes in, and the rest of the code can rely on it.

**Test:** cut off file, wrong JSON, loop in the tree, missing child, a small zip that unpacks to a huge size.

### Commit 6: `app: recover after a crash`

Result: S-14

**Build**

- While editing, unsaved work is written to `%LOCALAPPDATA%\DraftNook\recovery\` every 2 seconds after a change. A normal exit removes it.
- At start, leftovers open the recovery dialog with both dates.
- Before saving, compare size and modification time of the file. If another program changed it, ask: overwrite, save as or reload.

**Learn:** a file that should not exist any more is the simplest way to detect a crash.

**Test:** the decision logic with example dates.

**Try:** change something, end the process in the Task Manager, start again.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance. Rust's `std::fs::rename` replaces an existing file on Windows, according to its documentation. Commit 2 tests this for real.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| OneDrive or a virus scanner locks the file while renaming | Try again a few times within one second, then show the error and keep the recovery copy |
| Changing the model breaks old files | From now on, each format change needs an upgrade step and a new sample file |

## Done when

- [x] All 6 commits exist, and the app runs at each one
- [x] Ending the process while editing loses at most 2 seconds of work
- [x] No file in the hostile test set crashes the app
- [x] The file documentation in MVP.md section 3.6 matches the code
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m05-files` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why must the temporary file be in the same folder?
2. Why is it not enough to trust the size that the zip states?
