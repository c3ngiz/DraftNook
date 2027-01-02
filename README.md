# DraftNook

DraftNook is an open-source design app for **Windows x64** and **Apple Silicon Macs**. Design interfaces, prototype interactions, sketch on a board, or present a slide deck. Your work lives in local `.dnk` files, with optional Google Drive sync.

[Download the latest release](https://github.com/c3ngiz/DraftNook/releases/latest) · [Try the sample design](examples/marlow.dnk?raw=true) · [Build from source](#build-from-source)

![DraftNook editor showing a design on the canvas, layers on the left, and properties on the right](docs/editor.png)

## Install DraftNook

Open the [latest release](https://github.com/c3ngiz/DraftNook/releases/latest) and choose a file under **Assets**.

| Platform | Download | What to do |
| --- | --- | --- |
| Windows x64 | `-windows-x64-setup.exe` | Run the installer. It installs for your account without administrator rights. |
| Windows x64, portable | `-windows-x64.exe` | Save the executable where you want to keep it and run it directly. |
| Apple Silicon Mac | `.dmg` or `.app.zip` | Open the disk image or unzip the archive. Move DraftNook to a writable Applications folder before opening it. |

Windows may warn you about the unsigned installer. The Mac app is ad-hoc signed, so macOS may ask for approval.

DraftNook is a personal project under active development. Keep backup copies of important designs.

## Try your first design

1. Download [marlow.dnk](examples/marlow.dnk?raw=true) and open it in DraftNook. The example has four screens that share components, styles, and variables.
2. Select a layer on the canvas or in the Layers panel. Use the right panel to change its size, fill, stroke, or effects.
3. Press **Ctrl+K** on Windows or **⌘K** on macOS to search for an action by name. Press **F1** for the full shortcut list.

Right-click a layer for commands that apply to it. If the menu is taller than the window, scroll inside the menu to reach the remaining commands.

## What you can make

| Document | Tools |
| --- | --- |
| Design | Frames, vector paths, text, images, auto layout, constraints, and interactive prototypes |
| Board | Sticky notes, shapes, connectors, markers, stamps, tables, and code |
| Deck | Slides, speaker notes, presentation mode, and PDF export |

### Design workflows

- **Reuse elements.** Turn a frame into a component, create variants, and share components, styles, and variables through a published library.
- **Test a flow.** Connect screens in the Prototype tab and use variables and conditions to change what happens next.
- **Prepare for development.** Check text contrast, inspect measurements and code in Dev mode, and import or export design tokens.
- **Move artwork between tools.** Drop images and SVGs onto the canvas. Export layers as PNG, JPG, SVG, or PDF.

### Useful shortcuts

| Action | Windows | macOS |
| --- | --- | --- |
| Find and replace text or layer names | Ctrl+F | ⌘F |
| Add auto layout | Shift+A | Shift+A |
| Draw with the pen or pencil | P or Shift+P | P or Shift+P |
| Toggle Dev mode | Shift+D | Shift+D |
| Add a slide in a deck | Ctrl+M | ⌘M |
| Present a prototype or deck | F5 | F5 |

## Files and updates

**Design library.** Organize files into projects, search for designs, and recover deleted files from the trash. To sync designs across computers, choose **Connect Google Drive** in the library. Connected designs sync through DraftNook’s folder in Google Drive.

**Automatic updates.** Official builds check GitHub for a newer stable release at launch. This check needs no account and sends no designs. If GitHub is unreachable, the editor opens as usual.

When an update is available, DraftNook downloads the full package, checks the signature and package checksum, and restarts before opening your design. Portable Windows copies keep their name and location. Close other DraftNook windows to allow the update.

**If an update fails**, install the [latest release](https://github.com/c3ngiz/DraftNook/releases/latest) manually. Installations older than 0.3.0 also need a manual upgrade.

## Connect an AI agent

DraftNook’s local MCP server is off by default. When enabled, a connected client can read and edit the open design.

1. Open a design and choose **Agents → Connect an agent…**.
2. Enable **Let agents read and edit the open design**.
3. Choose **Set up Codex**, **Set up Gemini CLI**, or **Set up Antigravity**. For Claude Code, choose **Copy setup for Claude Code** and run the copied command in a terminal.
4. Restart the client or reload its MCP servers. Ask the agent which design is open in DraftNook.

Turn the switch off to stop access. If you choose **New token**, set up each client again and reload it.

<details>
<summary>MCP endpoints and examples</summary>

| Endpoint | When to use it |
| --- | --- |
| `/mcp/script` | Default for new connections. Use `look` to inspect a design and `edit` to apply a script in one undo step. |
| `/mcp/scene` | Create and check screens with five tools, including `create_scene`. |
| `/mcp/agent` | Call individual operations with compact schemas and replies. |
| `/mcp` | Get full schemas and detailed replies for individual operations. |

All endpoints use the same token. Refreshing the token preserves the endpoint. To switch endpoints, change the URL suffix and reload the client.

See the [example requests and token benchmark](examples/mcp-benchmark/README.md).

</details>

## Build from source

DraftNook is written in Rust. Install [Rust 1.100 or newer](https://rustup.rs) and the tools for your platform.

- **Windows x64** needs [NASM](https://www.nasm.us/) for AVIF support. Run `winget install NASM.NASM`.
- **macOS** needs the Xcode Command Line Tools. Run `xcode-select --install` if needed.

From the repository root, run `cargo run --locked`. The first build of each profile can take several minutes.

| Task | Command |
| --- | --- |
| Iterate on the UI | `cargo fast` |
| Build without launching | `cargo build --locked --profile fast` |
| Browse the widget gallery | `cargo fast -- --gallery` |
| Preview the updater offline | `cargo fast -- --preview-update` |
| Open the workspace API docs | `cargo doc --workspace --no-deps --open` |

The fast profile skips debug symbols and dependency optimizations. Use the normal development build to judge canvas responsiveness. Local builds skip automatic updates.

### Run the checks

Before committing, run the workspace checks and launch the app.

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked
```

See the [contribution guide](CONTRIBUTING.md), [workspace crate map](MVP.md#32-crates), and [milestone plans](docs/milestones).

### Package a Windows installer

From the repository root, run the packaging script with Windows PowerShell. It uses IExpress, which ships with Windows.

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

Run `target\installer\DraftNook-<version>-setup.exe`. Setup adds a Start menu shortcut, offers a desktop shortcut, and registers `.dnk` files. If you have the old Inno Setup version, uninstall it first in **Settings → Apps**. Uninstalling keeps your designs and settings.

## Troubleshooting

If DraftNook crashes, check the local logs. Review them before sharing because they can contain folder names.

| Platform | Crash logs |
| --- | --- |
| Windows | `%LOCALAPPDATA%\DraftNook\crashes` |
| macOS | `~/Library/Application Support/DraftNook/crashes` |

When [reporting a bug](CONTRIBUTING.md), include the steps to reproduce it, what happened, and what you expected. For security reports, follow [SECURITY.md](SECURITY.md).

## License

Choose either the [MIT License](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). See [third-party notices](THIRD_PARTY.md) for bundled dependencies and assets.
