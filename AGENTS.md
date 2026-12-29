# DraftNook Agent Conventions

- Follow Section 8 of [MVP.md](MVP.md) for code style and commit rules.
- Use [$versioning](.agents/skills/versioning/SKILL.md) whenever bumping the
  workspace version or preparing a new GitHub release.
- On macOS, use [$macos-app-build](.agents/skills/macos-app-build/SKILL.md)
  after every change to DraftNook: run `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test`,
  then rebuild and reinstall `DraftNook.app` via
  `./installer/macos/build-app.sh`.
