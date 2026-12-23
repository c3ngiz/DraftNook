# Milestone 15: library

**Status:** done, merged on 2026-12-23  
**Branch:** `m15-library`  
**Based on:** [MVP.md](../../MVP.md), section 9, M15  
**Features:** FIL-3, FIL-4, FIL-5, S-1, S-11  
**Needs:** M14 merged

## Result

Built as planned, in 8 commits. What differs from the plan:

- A design opens in the same window. "Open in new window" and "New window" start another process.
- The lock file has no process ID. Windows holds the lock and opens it when a program ends, so a stale lock cannot block anything.
- `file_id` comes with M29, the first milestone that needs it. A duplicate is a plain copy until then.
- The scan reads only names, dates and sizes. The picture is read separately on another thread, and never for files that are only in the cloud.

Measured: 200 designs are listed in less than 1 ms, and reading all of their pictures takes 0.7 s in the background (development build).

Limits:

- A design that is moved in Explorer loses its star and its place under "Recent".
- Grid or list and the order are forgotten when the app closes.
- A lock is only seen on the same computer, not through OneDrive.

Not tried: a real OneDrive folder with files that are only in the cloud, "Show in Explorer", and the Windows dialog that chooses a folder.

## Goal

DraftNook starts with an overview of your files, sorted into projects. Files stay normal files in normal folders.

**Not in this milestone:** shared component libraries (M29), boards and decks as file types (M27, M28).

**Try at the end:** organize three files in two projects.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `library: list files in a folder` | S-1 appears |
| 2 | `library: show thumbnails` | Grid and list |
| 3 | `library: add projects and folders` | Order |
| 4 | `library: rename, move and duplicate` | File actions |
| 5 | `library: add the trash` | Restore instead of regret |
| 6 | `library: add recents, stars and search` | Find things fast |
| 7 | `app: open several windows` | One file per window |
| 8 | `app: add settings` | S-11 |

### Commit 1: `library: list files in a folder`

Result: S-1 appears

**Build**

- `draftnook-library`: `scan(root) -> Vec<Entry>` with name, path, change date and size. It reads only `manifest.json` and the thumbnail, never the entire document.
- The first start asks for a folder and suggests `Documents\DraftNook`.
- Starting without a file opens the library. Closing a design returns to it.

**Choices:** the folders are the truth, there is no database that could contradict them.

**Learn:** iterators over directories, and errors per entry: one unreadable file must not hide the rest.

**Test:** an empty folder, a damaged file, a folder that has disappeared.

### Commit 2: `library: show thumbnails`

Result: Grid and list

**Build:** saving writes `thumbnail.png` (400 px wide) of the first page. The grid loads previews in the background. A switch changes between grid and list, with sorting by name and date.

**Test:** an old file without a preview shows a placeholder.

### Commit 3: `library: add projects and folders`

Result: Order

**Build:** folders on the first level are projects, nested folders are allowed. A path at the top leads back.

**Test:** names that Windows forbids are refused with an explanation.

### Commit 4: `library: rename, move and duplicate`

Result: File actions

**Build:** context menu, `F2`, dragging into folders. A duplicate receives a new `file_id`. An existing name gets a number.

**Choices:** never overwrite an existing file when moving.

**Test:** moving a file that is currently open is refused with an explanation.

### Commit 5: `library: add the trash`

Result: Restore instead of regret

**Build:** deleting moves to `.trash` inside the library, together with the original location. Restoring puts the file back, also if the folder no longer exists. "Empty trash" asks first and names the number of files.

**Choices:** nothing is emptied automatically.

**Test:** restoring when a file with the same name exists by now.

### Commit 6: `library: add recents, stars and search`

Result: Find things fast

**Build:** `library.json` in the library folder with stars and recent files, saved like documents. The search covers names and folders.

**Test:** a missing or damaged `library.json` creates a new one, and all files are still there.

### Commit 7: `app: open several windows`

Result: One file per window

**Build:** each window is its own process, started with the file path. A lock file next to the design contains the process ID. A second attempt offers "Open as copy". A lock left behind by a crash is recognized and replaced.

**Choices:** separate processes are simpler than several editors in one, and a crash affects only one file.

**Learn:** processes do not share memory. This is a protection and not only a limitation.

**Test:** the decision logic for an active, outdated and unreadable lock.

### Commit 8: `app: add settings`

Result: S-11

**Build:** library folder, step size of arrow keys, canvas color of new files, interface scale. Stored in `%APPDATA%\DraftNook\settings.json`. Unknown entries are kept.

**Test:** a damaged settings file leads to the defaults and a message.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

Not tested in advance.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| OneDrive folders contain files that are not downloaded yet | Read only when needed and show a placeholder during loading |
| The recovery from M5 and the library overlap | Recovery is checked first, then the library opens |

## Done when

- [x] All 8 commits exist, and the app runs at each one
- [x] A folder with 200 files opens in under a second
- [x] Files that you move in Explorer appear correctly after a refresh
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m15-library` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. What are the advantages of having no database?
