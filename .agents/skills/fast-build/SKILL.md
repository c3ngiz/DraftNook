---
name: fast-build
description: Use for quick local DraftNook development builds, UI previews, focused Rust tests and diagnosing slow rebuilds. Excludes release packaging and performance measurements.
---

# DraftNook fast builds

Run commands from the workspace root so Cargo finds the `fast` alias.

- For everyday UI changes, run `cargo fast`. For the offline updater preview,
  run `cargo fast -- --preview-update`. The preview continues into the editor.
- For a compile-only pass, run `cargo check --locked --profile fast`. To produce
  a runnable binary without opening a window, use `cargo build --locked --profile fast`.
- For a focused test, use `cargo test --locked --profile fast -p draftnook-app updater`
  or substitute the relevant package and test filter.
- Reuse the same profile between edits. Its first build populates `target/fast`.
  Switching profiles, changing compiler flags or cleaning the target directory
  can cost another dependency build. If Cargo reports a lock wait, check for
  an active build before starting another. Leave other people's builds running.

The fast profile keeps debug assertions and incremental compilation while
disabling debug symbols and the workspace's pixel-processing optimizations.
Use the normal dev build to judge canvas responsiveness and release builds
for benchmarks. Keep the standard checks in [MVP section 8](../../../MVP.md#8-quality)
and the [macOS build workflow](../macos-app-build/SKILL.md) for their usual tasks.

If WSL reports `Could not find wayland compositor` and the WSLg socket exists
at `/mnt/wslg/runtime-dir/wayland-0`, use a command-local override for the preview:

```sh
WAYLAND_DISPLAY=/mnt/wslg/runtime-dir/wayland-0 cargo fast -- --preview-update
```
