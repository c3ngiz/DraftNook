---
name: auto-updates
description: >-
  Plan, change or review DraftNook's startup updater, Windows and macOS release
  packages, update signing and GitHub Releases. Use alongside versioning for
  release preparation. Excludes design-library updates.
---

# DraftNook automatic updates

Check the [release workflow](../../../.github/workflows/release.yml), app entry
point, [Rust updater](../../../crates/draftnook-app/src/updater/mod.rs) and [updater requirements](../../../docs/update/update_03_auto_updates.md) first.
Distinguish shipped behavior from proposed behavior. The HTML animation uses
illustrative versions and simulated progress. Never infer a live update path
or a release number from it.

Use `cargo fast -- --preview-update` for the native offline preview.
Only release packages built with `DRAFTNOOK_AUTO_UPDATE=1` perform real checks.
Use `cargo test --locked -p draftnook-app updater` to run the local fixtures.

## Preparing a release

- Use [versioning](../versioning/SKILL.md) for the bump. Compare the latest
  published stable GitHub tag with local tags, the workspace version, lockfile,
  license entries and package metadata. Resolve stale local tags before deciding.
  A push to main with a fresh version can publish automatically.
- Preserve the filenames consumed by older clients. Check the Windows installer
  and portable executable, Mac app ZIP and DMG against the workflow and checksums.
  The first release containing the updater needs a manual install.
- For automatic distribution, verify the Ed25519 signature on the checksum file
  with the public key embedded in the previous client. Check the chosen package
  hash before running it. A checksum alone cannot authenticate its publisher.
  Follow [publishing](../../../docs/publishing.md) for the DRAFTNOOK_UPDATE_KEY
  secret. Keep private keys out of the repo, logs and client. If a signed update cannot
  be verified, report that gap and keep the current installation usable.
- Exercise upgrades with local fixtures before publishing. Preparing or checking
  an update does not itself authorize a push or release.

## Changing the updater

- Keep checks at fresh launch before designs open. Preserve version ordering,
  offline startup, other running windows, original arguments and rollback.
- Follow the [motion study](../../../docs/update/startup.html) for the fixed ruler,
  resizing card and snap guide. Keep the rounded splash draggable with the
  left button and preserve its position across the helper handoff. Use real bytes and package counts. Skipped
  versions still need only one full download. Respect reduced motion and skip
  unnecessary delays.
- Keep Windows portable installs portable. Test quiet setup for installed copies.
  For private Apple Silicon builds keep free ad-hoc signing, stage and swap the
  whole app and respect macOS security prompts. No paid Apple credentials are
  needed for this workflow. On macOS follow [macos-app-build](../macos-app-build/SKILL.md).
- Run the relevant failure and platform scenarios in the plan. Report which
  platforms were actually exercised and any remaining manual approval steps.
