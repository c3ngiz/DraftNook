# DraftNook Agent Conventions

- Follow Section 8 of [MVP.md](MVP.md) for code style and commit rules.
- Use [$fast-build](.agents/skills/fast-build/SKILL.md) for local development
  builds, focused tests and UI previews. Keep the standard pre-commit checks.
- Use [$versioning](.agents/skills/versioning/SKILL.md) whenever bumping the
  workspace version or preparing a new GitHub release.
- Use [$auto-updates](.agents/skills/auto-updates/SKILL.md) for the startup
  updater, installers, release assets, signing or release workflow. Use it with
  $versioning for every release and preserve compatibility with older clients.
- On macOS, use [$macos-app-build](.agents/skills/macos-app-build/SKILL.md)
  after every change to DraftNook: run `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test`,
  then rebuild and reinstall `DraftNook.app` via
  `./installer/macos/build-app.sh`.
