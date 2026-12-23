# Before you publish DraftNook

Nothing is uploaded yet. This list says what to decide and to do first.

## Decide first, because it cannot be taken back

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

4. Build the installer, see the [README](../README.md#make-an-installer).
5. Test it on a computer or a Windows account without Rust: install, open a design with a double click, draw a screen, uninstall. The designs must still be there.

## On GitHub

- [ ] Turn on "Private vulnerability reporting" in the settings, or [SECURITY.md](../SECURITY.md) promises something that does not exist.
- [ ] `.github/workflows/check.yml` starts with the first upload. It has never run, so look at its result.
- [ ] A release needs the installer as a file. Without a signature, Windows warns about it. A certificate costs money every year.
