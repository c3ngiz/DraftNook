# Milestone 30: ready to share

**Status:** done, merged on 2026-12-24  
**Branch:** `m30-ready-to-share`  
**Based on:** [MVP.md](../../MVP.md), section 9, M30  
**Features:** CMD-4, S-12  
**Needs:** M29 merged

## Result

All 8 planned commits exist. The names of three differ: `docs: measure the speed budgets`, because no code had to change, `app: add the icon and version`, because the installer registers the files, and `docs: prepare publishing` has more files than planned.

**Different from the plan**

- The review of keyboard and contrast needed one commit and not several. A script went through the screens and listed every control without a name.
- The installer builds the Visual C++ runtime into the program. Without it, DraftNook would not start on a new computer.
- `about.toml` contains the allowed licenses. There is no second list for `cargo deny`.

**Checked:** in the app: replacing one text, the contrast check, the shortcut list. All controls of the editor, the library, a board and a deck have a name, and the start view of each was walked through with Tab. The four speed budgets, see [Measured speed](#measured-speed). A design with spaces and umlauts in its path opens. `cargo audit` and `cargo deny` found no known weakness.

**The installer, checked on 2026-12-24** with Inno Setup 6.7.3 on the development computer: it installs without an administrator, opening a `.dnk` file by its type starts the installed program, a second installation replaces the first, and uninstalling removes the program, its shortcut and the file type. Settings and designs were the same before and after.

**Not checked**

- The installer on a computer without Rust or the Visual C++ runtime, its windows (the test ran without them), and the warning of Windows for a downloaded file.
- The Windows Narrator itself. Only the names that it receives were read.
- "Replace all" with the mouse. A test covers it.
- The workflow for GitHub.

**Limits**

- Find and replace and the contrast check are in the Tools panel, which only designs have.
- Clicking a found variable opens nothing.
- The contrast list does not follow changes. Click "Check this page" again.
- The contrast check found seven small white texts on the violet card of Marlow with 4.2:1. The example keeps them.
- For a few packages without a license file, `THIRD_PARTY.md` contains the general text without a name.

**Next step for you:** decide on the list in [publishing.md](../publishing.md).

## Goal

DraftNook can be installed by someone else, and you can decide on a good basis whether to publish it.

**Not in this milestone:** publishing itself. This remains your decision.

**Try at the end:** install it on a clean Windows account.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `editor: find and replace` | `Ctrl+F` |
| 2 | `app: check contrast` | Accessible designs |
| 3 | `app: add the shortcut screen` | S-12 |
| 4 | `ui: review keyboard and contrast` | Our own accessibility |
| 5 | `render: meet the speed budgets` | Measure and improve |
| 6 | `app: add the icon and file association` | Double-click a design |
| 7 | `app: add the Windows installer` | Install and remove |
| 8 | `docs: prepare publishing` | Licenses and checklist |

### Commit 1: `editor: find and replace`

Result: `Ctrl+F`

**Build:** searches texts, names, components and variables on a page or in the whole file. Replaces one by one or all, as one undo step. Results are listed with their page.

**Test:** upper and lower case, umlauts, texts in instances become overrides.

### Commit 2: `app: check contrast`

Result: Accessible designs

**Build:** calculates the contrast of texts to their background from the rendered picture, following WCAG, and lists texts below 4.5:1 (3:1 for large text) in the Tools panel. For gradients and photos, it takes the weakest place.

**Test:** known pairs of colors, text over a photo.

### Commit 3: `app: add the shortcut screen`

Result: S-12

**Build:** the Help entry in the rail opens a searchable list, created from the command table.

**Test:** every command with a shortcut is contained.

### Commit 4: `ui: review keyboard and contrast`

Result: Our own accessibility

**Build:** a complete pass through all screens with only the keyboard and with the Windows Narrator. Problems are corrected in separate small commits.

**Test:** the contrast test of M1 covers all token pairs that are in use.

### Commit 5: `render: meet the speed budgets`

Result: Measure and improve

**Build:** all four budgets from MVP.md section 8 measured with the Marlow example and the benchmark. If one is missed, improve exactly the slowest part, for example by redrawing only the changed area.

**Test:** the numbers before and after are written into this file.

#### Measured speed

Release build on the development computer, 2026-12-23. The window is 2560x1440 and "1,000 layers" are the cards of the benchmark. Panning, zooming and dragging are the work of the window thread for one frame.

| Budget | Target | Median | Slowest of 120 |
|---|---|---|---|
| Panning, 1,000 layers | 16 ms | 6.5 ms | 8.6 ms |
| Zooming, 1,000 layers | 16 ms | 6.7 ms | 9.2 ms |
| Dragging a layer, 1,000 layers | 33 ms | 10 ms | 18 ms |
| Dragging a screen of Marlow | 33 ms | 5.8 ms | 10.6 ms |

| Budget | Target | Result |
|---|---|---|
| Reading, layout and first picture of a file with 1,204 layers | 1 s | 33 to 42 ms |
| Start with that file until its name is in the title bar | none | 0.5 s |
| Start until the window has its title | 2 s | 0.5 s |

All budgets are met, so nothing was improved. The canvas picture is drawn on a second thread: 8.3 ms for 1,000 layers. With 200 different soft shadows the first picture takes 97 ms and the next ones 19 ms, because the shadows are kept.

Not measured: a slower computer, the first start after switching the computer on, and files with many photos.

### Commit 6: `app: add the icon and file association`

Result: Double-click a design

**Build:** app icon and version information in the program (build dependency `winresource`). `.dnk` is registered for the current user by the installer.

**Test:** opening a file with spaces and umlauts in its path.

### Commit 7: `app: add the Windows installer`

Result: Install and remove

**Build:** an Inno Setup script and a command that builds everything. It installs for the current user without administrator rights. Uninstalling keeps designs and settings.

**Choices:** the installer is not signed, so Windows shows a warning. A certificate costs money and is a decision for the time of publishing.

**Test:** install on a clean Windows account, open, uninstall.

### Commit 8: `docs: prepare publishing`

Result: Licenses and checklist

**Build**

- `THIRD_PARTY.md`, created with `cargo about`: licenses of all dependencies, Inter (OFL) and Lucide (ISC and MIT).
- `cargo audit` and `cargo deny` once over all dependencies.
- `docs/publishing.md`: a new check of the name, private data in the git history, a picture for the README, `CONTRIBUTING.md`, `SECURITY.md`, a GitHub workflow with the checks.

**Choices:** the workflow is only prepared, and nothing is uploaded.

**Test:** search the history for names, e-mail addresses and paths. Your git e-mail address is in every commit, so decide on it before the first upload.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- In December 2026, no crate and no GitHub repository was called DraftNook. This must be checked again before publishing.

Not tested: Inno Setup and the license tools.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| Unsigned programs are blocked on some computers | Explain it in the README, or buy a certificate |
| The accessibility review finds many problems | It starts early: each milestone checks its new widgets |

## Done when

- [x] All 8 commits exist, and the app runs at each one
- [ ] A person who does not know the project can install the app and draw a screen
- [x] All features of MVP.md section 6 are built or intentionally removed there
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m30-ready-to-share` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. What should be decided before the first upload, because it cannot be taken back?
