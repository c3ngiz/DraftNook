---
name: macos-app-build
description: Rebuild and reinstall DraftNook.app for macOS after any code, asset, or dependency change in DraftNook. Use at the end of every DraftNook edit on macOS so /Applications/DraftNook.app always reflects the latest changes.
---

# macOS App Rebuild

On macOS, rebuild and reinstall `DraftNook.app` **every time** you make changes
to DraftNook (Rust code, UI, MCP server, assets, or `Cargo.toml` /
`Cargo.lock`).

## Workflow

1. Run the standard code checks before packaging:

   ```bash
   cargo fmt --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test
   ```

2. Rebuild, ad-hoc sign, and install `DraftNook.app`:

   ```bash
   ./installer/macos/build-app.sh
   ```

   What the script does:
   - Compiles `draftnook` in release mode (`cargo build --release --locked --bin draftnook`).
   - Packages `target/macos/DraftNook.app` with `Info.plist` (including `.dnk`
     document association), `DraftNook.icns` generated from
     `crates/draftnook-app/assets/icon.png`, and license files.
   - Ad-hoc signs and verifies the bundle with `codesign`.
   - Installs the updated bundle to `/Applications/DraftNook.app` (falling back
     to `~/Applications/DraftNook.app` if `/Applications` is not writable).
   - Accepts `--no-install` to build only `target/macos/DraftNook.app` without
     copying to `/Applications`, or `INSTALL_DIR=/custom/path` to override the
     install destination.

3. If `DraftNook` is currently running and the user needs the newly built
   binary active immediately (for example, to pick up new MCP tools or UI
   changes), let the user know or relaunch `/Applications/DraftNook.app`.
