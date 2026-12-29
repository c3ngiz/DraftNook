---
name: versioning
description: >-
  Choose and apply the right workspace version bump for DraftNook before
  releasing or pushing changes meant to publish a new GitHub release. Use when
  bumping Cargo.toml, preparing a release, or deciding between patch, minor,
  and major versions.
---

# DraftNook Versioning

DraftNook publishes a GitHub release from `.github/workflows/release.yml` on
pushes to `main` whenever `v<Cargo.toml version>` does not already exist. If
the workspace version is not bumped, pushes to `main` build both platforms and
skip publishing.

## Version rules (`MAJOR.MINOR.PATCH`)

Choose the bump level strictly by the scope of changes since the last release:

- **`x.x.y` (bump patch)** — Only for small, minor changes: bug fixes, small
  tweaks, copy/documentation updates, or minor internal polish.
- **`x.y.0` (bump minor, reset patch to `0`)** — Only for noticeable, important
  changes: meaningful new features, significant workflow or UX improvements,
  new MCP endpoints/tools, or notable performance wins.
- **`y.0.0` (bump major, reset minor and patch to `0`)** — Only for major
  changes: breaking file/API changes, major architectural overhauls, or major
  milestone releases.

When multiple commits are included in one release, pick the highest applicable
level. Do not bump the version for work-in-progress commits that are not meant
to cut a release.

## How to apply a version bump

1. Check the latest released tag and commits since that tag:

   ```bash
   git describe --tags --abbrev=0
   git log --oneline "$(git describe --tags --abbrev=0)"..HEAD
   ```

2. Update the workspace version in all three places:
   - `Cargo.toml` under `[workspace.package]` (`version = "X.Y.Z"`).
   - `Cargo.lock` for all 13 `draftnook-*` workspace packages (or run
     `cargo check` / `cargo metadata` to refresh the lockfile cleanly).
   - `THIRD_PARTY.md` for all 13 `- draftnook-* X.Y.Z` entries.

3. Verify the lockfile and checks pass with `--locked`:

   ```bash
   cargo fmt --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```

4. Check `git diff --stat` to confirm only `Cargo.toml`, `Cargo.lock`, and
   `THIRD_PARTY.md` changed for the version bump, then commit and push to
   `main` (which triggers `.github/workflows/release.yml` to publish `vX.Y.Z`).
