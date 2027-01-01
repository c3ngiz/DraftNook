# Publishing DraftNook

The [Release workflow](../.github/workflows/release.yml) builds Windows x64 and macOS Apple Silicon on each push to `main`. After both builds succeed, it publishes a [GitHub release](https://github.com/c3ngiz/DraftNook/releases) for the workspace version, for example `v0.1.0`. Later pushes with that version leave the existing release alone.

The release includes the Windows installer and standalone executable, the Mac disk image and zipped app, and `SHA256SUMS.txt` with its detached Ed25519 signature `SHA256SUMS.txt.sig`. A missing download, missing signing key or key mismatch stops publication. The release workflow sets `DRAFTNOOK_AUTO_UPDATE=1` when building both packages. Local builds and standalone Actions builds skip update checks.

Pushing a `v*` or `Release` tag also runs the workflow. To replace missing downloads on an existing release, open **Actions → Release → Run workflow**, select the release tag as the source, and enter the same tag in the input. This keeps the binaries tied to the tagged commit.

## Update signing

Use the same Ed25519 key for every release. Only the base64-encoded raw public key belongs in `crates/draftnook-app/assets/update-key.b64`. Keep the private PEM outside the repository and back it up securely. The key must match the one embedded in existing clients. Replacing it without a transition release prevents those clients from updating.

Before the first updater release, configure the repository Actions secret from a trusted machine with an authenticated GitHub CLI. The following command reads the private key from disk without printing it.

```sh
gh secret set DRAFTNOOK_UPDATE_KEY --repo c3ngiz/DraftNook < ~/.config/draftnook-release/update.pem
```

The publish job uses [sign-update.sh](../installer/sign-update.sh) and OpenSSL 3 to sign the **exact bytes** emitted by `sha256sum`. The client checks this signature, matches the versioned filename, and verifies the SHA-256 digest before running setup or extracting an archive. Retain all four existing artifact names. Publish stable versions as `vX.Y.Z` matching the workspace. The legacy `Release` alias is for prereleases only.

Run `cargo test --locked -p draftnook-app updater` to exercise signed fixtures, corruption, interruption and rollback. See the [startup and platform checklist](update/update_03_auto_updates.md) for native testing. After publishing, verify that the latest stable API reports the expected tag and six assets. Confirm that an older updater-enabled client keeps the requested design through restart. The move from versions before 0.3.0 requires one manual installation.

## Before the first public upload

- [ ] **Your e-mail address** is in all commits, as their author. Everybody can read it after the first upload. See below how to replace it.
- [ ] **The name.** In December 2026, no crate and no GitHub repository was called DraftNook. Look again on GitHub, crates.io and in a search engine, and in the trademark registers if you want to be sure.
- [ ] **The history.** It shows every step, also the mistakes. The other choice is a new repository with a single commit.

### Replace the e-mail address

GitHub gives you an address that hides yours: Settings, Emails, "Keep my email addresses private". Use it for new commits:

```powershell
git config user.email "YOUR-GITHUB-ADDRESS"
```

For the old commits, [git filter-repo](https://github.com/newren/git-filter-repo) writes them again. All of them get a new ID, so do this in a copy of the folder and before the first upload.

## Checked on 2026-12-23

| Check | Result |
|---|---|
| Your name, e-mail address and paths of your computer in all files of all commits, also inside of `.dnk` files and pictures | Not found. Only the author of the commits |
| `cargo audit`, 577 packages | No known weakness. 4 packages have no maintainer anymore: `ttf-parser` reads fonts in SVG files, and `zbus_names`, `zvariant` and `zvariant_derive` are only used on Linux |
| `cargo deny check bans sources advisories` | No problem |
| Licenses of all packages in the program | All allow it. `about.toml` contains the list |

## Before every release

1. Change `version` in `Cargo.toml`.
2. Update the packages with `cargo update`, and do all checks.
3. Look for known weaknesses, and write the licenses again:

   ```powershell
   cargo install cargo-audit
   ```

   ```powershell
   cargo install cargo-about --features cli
   ```

   ```powershell
   cargo audit
   ```

   ```powershell
   cargo about generate about.hbs -o THIRD_PARTY.md
   ```

4. Build the installer, see the [README](../README.md#make-a-windows-installer).
5. Test it on a computer or a Windows account without Rust: install, open a design with a double click, draw a screen, uninstall. The designs must still be there.

## On GitHub

- [ ] Turn on "Private vulnerability reporting" in the settings, or [SECURITY.md](../SECURITY.md) promises something that does not exist.
- [ ] Check that both operating systems passed the [checks](../.github/workflows/check.yml).
- [ ] Verify the files on the release page and compare their hashes with `SHA256SUMS.txt`.
