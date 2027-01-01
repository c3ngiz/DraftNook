# Update 3 · Automatic updates at launch

**Status** — Implemented for release builds in the [Rust updater](../../crates/draftnook-app/src/updater/mod.rs). The [HTML prototype](startup.html) and `cargo fast -- --preview-update` simulate the stages locally. The versions in previews are examples. Follow [publishing](../publishing.md) to configure signing and test upgrades before rollout.

![DraftNook startup sequence from checking to restart](images/startup.gif)

## Startup window

Use one centered, borderless 360 × 320 logical pixel window before opening the library, recovery prompts or a design. Draw with egui, the existing Inter font and the saved light or dark theme. Use dark as the default. Keep the DraftNook name, status, bar and version in fixed positions. Leave out buttons during normal operation.

Use transparent corners with a 20 px radius and a thin inside border. Press and hold the left mouse button anywhere on the splash to move it. Keep the current position when the installation helper takes over, if the system reports it.

- Keep the ruler fixed over the 14 px drafting grid. Anchor the top-left corner of the card. Expand the right edge by two grid columns while the selection and text resize and a third tile appears. Briefly show the teal snap guide. See [the motion study](startup.html), also available with `?theme=light`.
- Each three-second cycle expands from 180 to 940 ms and returns from 1800 to 2600 ms with cosine easing. Keep the compact layout still and center the indeterminate segment with reduced motion.
- Keep a 204 × 5 px rounded bar below the status. Sweep a 32% segment back and forth every 1.4 s during unknown progress. Use the theme's accent line. Avoid restarting the logo loop on a status change. Redraw only while the window is visible.
- The nine-second demo illustrates every stage. Never delay opening the app to finish a cycle or play the GIF in production.

| Updater event | Visible status | Bar and version |
|---|---|---|
| Check | Checking for updates… | Moving segment, installed version |
| Download | Downloading update… 64% | Received bytes divided by expected size, installed → target |
| Verify | Verifying update… | Moving segment, installed → target |
| Install | Installing 1 of 1 updates… | Moving segment, installed → target |
| Launch | Starting DraftNook… | Full bar, version actually launching |

Show a moving segment and omit the percentage when the size is unknown. Count only packages being installed. Even after several skipped releases the client installs one complete package. For multiple packages use the current one-based index and actual total.

## Finding and verifying releases

- Run the check on each first launch of an official Windows x64 or Apple Silicon build. Exclude local development builds and gallery mode. Use a shared lock for running instances and exclusive access for updates. A second window must never replace a running installation. Preserve the requested file and arguments through relaunch.
- In the desktop app, move network and disk work to a worker and send typed progress events to the window. Use `ureq` with a DraftNook user agent to query the [latest public release](https://api.github.com/repos/c3ngiz/DraftNook/releases/latest) over HTTPS. No backend, client token, telemetry, or document data is needed. Limit discovery to two seconds. Open normally if offline, rate-limited, current or unable to check.
- Compare stable `vX.Y.Z` tags with `CARGO_PKG_VERSION` using `semver`. Ignore drafts, prereleases, non-version tags, equal versions and downgrades. Resolve all assets from the same selected release.
- In the trusted publish job, sign the exact bytes of `SHA256SUMS.txt` with Ed25519 and publish `SHA256SUMS.txt.sig`. Keep the private key in a protected GitHub Actions secret and embed only the public key. Verify the signature with `ring` and require exactly one matching versioned filename. Stream the download into private staging with size and timeout limits and check SHA-256 before extraction or execution. Never fall back to an unsigned install.

## Applying the update

Use a temporary local helper that continues the startup window while the original process exits. Carry the motion clock across the handoff. Recheck the staged package, wait for exclusive access and keep the previous version until the replacement confirms startup. On failure restore the previous version, show a useful error with a manual release link and allow normal startup. Suppress repeat checks on the immediate relaunch. Clean up after a successful start and recover interrupted replacements on the next launch.

| Installation | Asset from the selected version | Handling |
|---|---|---|
| Per-user Windows x64 | `DraftNook-X.Y.Z-windows-x64-setup.exe` | Match the current executable to the registered installation. Run setup with `/Q`, wait, verify the installed version and preserve shortcuts and file associations. |
| Portable Windows x64 | `DraftNook-X.Y.Z-windows-x64.exe` | Replace the executable at its actual path, preserving its name. Leave installation and registry settings alone. |
| Private macOS ARM64 | `DraftNook-X.Y.Z-macos-arm64.app.zip` | Stage the whole app on the destination volume with `ditto`. Verify bundle ID, version, architecture and signature. Swap the complete bundle and reopen it. |

### Private macOS builds

Keep the existing `codesign --sign -` and strict verification in [the build script](../../installer/macos/build-app.sh). Apple Silicon [requires a valid signature and accepts ad-hoc signing for execution](https://developer.apple.com/documentation/macos-release-notes/macos-big-sur-11_0_1-universal-apps-release-notes/). The private workflow requires no paid Apple Developer membership, Developer ID identity, notarization or App Store publication. The release checksum signature is independent of Apple.

Follow [Apple's replacement guidance](https://developer.apple.com/documentation/security/updating-mac-software) by staging new files instead of overwriting executable contents. Keep the original installation path, including ~/Applications. For a read-only disk image or denied write, retain the existing app and explain how to install the download into a writable Applications folder. [Gatekeeper](https://support.apple.com/en-us/102445) or [App Management](https://developer.apple.com/videos/play/wwdc2022/10096/) may require user approval. Respect those controls and avoid promising a silent restart on every Mac.

## Release and acceptance

Use [versioning](../../.agents/skills/versioning/SKILL.md) and [auto-updates](../../.agents/skills/auto-updates/SKILL.md) together. The first updater-enabled release is a minor feature release and requires a manual installation for existing users. With 0.2.2 as the baseline this would be 0.3.0. Test the next higher version using fixtures before publishing. Retain all four existing downloads including the DMG for manual installation.

- Test launch with no update, slow and failed checks, malformed metadata, missing or tampered signatures, corrupt downloads and a jump across several versions. Confirm a failed check never blocks access to designs.
- Exercise the five statuses in both themes and with reduced motion. Check that the progress remains responsive through a slow download and helper handoff. Test that a fast check adds no animation delay.
- Exercise installed and renamed portable Windows builds and private Apple Silicon builds on their native platforms. Include a second running window, a double-clicked design, interrupted installation, denied permissions, rollback and a failed relaunch. Confirm files, settings and recovery data survive.
- Run the project checks in [MVP section 8](../../MVP.md#8-quality). Before rollout, check the signed release from an older updater-enabled client. Keep the signing setup and upgrade procedure in [publishing](../publishing.md) current.
