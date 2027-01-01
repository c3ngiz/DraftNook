# DraftNook

A local, open-source interface design tool for Windows and Apple Silicon Macs, written in Rust. It is a personal project for designing app and web screens, and for learning Rust and design systems along the way.

**Status:** version 0.3. All planned features are built, but only tests and its developers have used it so far, so keep copies of important designs. You can draw frames and shapes, arrange them in layers and pages, and save them. The panel on the right edits their position, size, colors, gradients, strokes and shadows. Text can be written on the canvas, in all installed fonts. Layers snap to each other, can be grouped, aligned and copied, and `Ctrl+K` finds every action. Images and SVG files can be dropped onto the canvas, and layers can be exported as PNG, JPG, SVG and PDF. Frames arrange their content with auto layout (`Shift+A`), in a row, a column or a grid. Without it, constraints decide where layers stay when their frame changes its size. Layers can be turned, flipped and scaled, and rulers, guides and a pixel grid (`Shift+R`, 800% zoom) help to place them exactly. The pen (`P`) and the pencil (`Shift+P`) draw paths, and a double-click opens their points. Shapes can be combined (`Alt+Shift+U`), flattened (`Ctrl+E`) and used as masks (`Ctrl+Alt+M`), and strokes and text can become paths. Layers have blend modes, blurs, noise and glass that bends what is behind it. A frame can become a component (`Ctrl+Alt+K`), and all its copies follow it. A component can have variants, such as sizes, and properties, such as a label or an icon. Variables and styles give colors, numbers and fonts a name, and a mode such as Dark changes them all at once. `examples/marlow.dnk` shows this with four screens. The app starts with a library of all your designs, with projects, a search and a trash. Claude and other AI agents can work on the open design through a local MCP server, which is off by default. Dev mode (`Shift+D`) shows measurements, notes, and the code of a layer for the web and for phones. The prototype tab connects screens, and `Ctrl+Alt+Enter` plays them like a real app, with variables, conditions and layers that move from one screen to the next. A board is a second kind of file for sketching ideas: sticky notes (`S`), shapes with text, connectors (`X`) that follow them, markers, stamps, tables and code. A deck is the third kind of file: its frames are slides (`Ctrl+M` adds one) with speaker notes, `F5` presents them, and they can be exported as one PDF. A design can be published as a library, so that other files use its components, styles and variables and review every update. Variables can be exported and imported as design tokens. `Ctrl+F` finds and replaces texts and names, the Tools panel also checks the contrast of texts, and `F1` lists all shortcuts. `cargo run -- --gallery` shows all widgets.

![The editor with an example design](docs/editor.png)

## Download DraftNook

Open the [latest release](https://github.com/c3ngiz/DraftNook/releases/latest) and choose a file under **Assets**.

- **Windows x64** — Run the file ending in `-setup.exe` to install DraftNook, or use the standalone `-windows-x64.exe`.
- **Apple Silicon Mac** — Open the `.dmg` and drag DraftNook to Applications. The app is also available as a `.app.zip`.

### Automatic updates

Install the first updater-enabled release (0.3.0) manually. On each fresh launch, official Windows x64 and Apple Silicon releases check GitHub for a newer stable version. DraftNook downloads a complete package, verifies its signature and checksum, then installs and restarts before opening your design. A portable Windows copy keeps its name and location. Close other DraftNook windows to allow an upgrade.

The check needs no account and sends no designs. If GitHub is unreachable, the editor opens as usual. On a Mac, copy DraftNook into a writable Applications folder before launching. The private build uses ad-hoc signing and macOS may ask for approval. If installation fails, use the [release downloads](https://github.com/c3ngiz/DraftNook/releases/latest).

Local builds skip automatic updates. To preview the native animation with simulated progress, run `cargo fast -- --preview-update`.

## Run it

You need [Rust](https://rustup.rs) 1.100 or newer. From the repository directory on Windows or an Apple Silicon Mac, run the following command.

```sh
cargo run --locked
```

On macOS, install the Xcode Command Line Tools with `xcode-select --install` if needed. Use Command for keyboard shortcuts shown as Ctrl.

For quick UI edits, run **`cargo fast`** from the repository root. This alias runs `cargo run --locked --profile fast`. To build without launching the app, use `cargo build --locked --profile fast`.

The first build of each profile can take several minutes. Reuse the same profile to keep incremental builds quick. The fast profile skips debug symbols and dependency optimizations, so use the normal dev build to judge canvas responsiveness. `cargo clean` removes cached builds for all profiles.

## Connect an agent to an open design

1. In DraftNook, open a design and select **Agents → Connect an agent…**.
2. Enable **Let agents read and edit the open design**. Select **Set up Codex**, **Set up Gemini CLI**, or **Set up Antigravity** to save the connection in that client's local configuration. For Claude Code, use **Copy setup for Claude Code** and run the copied command in a terminal.
3. Restart the client or reload its MCP servers. Keep the design open and ask the agent what design is open in DraftNook.

The connection listens only on this computer. Turn the switch off when you want to stop agent access. If you choose **New token**, set up each client again and reload it.

New connections use `/mcp/script`. It has two tools: `look` reads the design, and `edit` changes it with a short script, which is one undo step. This needs the fewest tokens. Existing connections keep their address when you refresh the token: `/mcp/agent` lists every operation as a tool of its own with short schemas and replies, and `/mcp` has full schemas and detailed replies. To switch, change the end of the URL to `/mcp/script` and reload the client.

On the other endpoints, `create_scene` builds a screen with shared styles, repeated rows and local artwork in one undo step. `/mcp/scene` offers only five tools for creating and checking screens. All endpoints use the same token. See the [request example and token benchmark](examples/mcp-benchmark/README.md).

## Make a Windows installer

Packaging uses IExpress and Windows PowerShell, both included with Windows. The x64 build of DraftNook also needs [NASM](https://www.nasm.us/) for AVIF images. Install it once with `winget install NASM.NASM`.

From the repository directory, run the following command.

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

Run `target\installer\DraftNook-<version>-setup.exe` to install for your account without administrator rights. Windows may warn you because the installer is unsigned. Setup adds a Start menu shortcut, offers a desktop shortcut and registers DraftNook for `.dnk` files.

Run setup again to update. If you have the old Inno Setup version, uninstall it first in **Settings → Apps**. Removing DraftNook keeps your designs and settings.

## Work on it

[MVP.md](MVP.md) defines the product and its rules. [docs/milestones](docs/milestones) contains the plan for each step.

These checks must pass before every commit:

```powershell
cargo fmt --check
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo test --workspace
```

```powershell
cargo run
```

The code is split into 13 crates in `crates/`. `draftnook-app` is the program, and the others each have one responsibility. The table in [MVP.md, section 3.2](MVP.md#32-crates) describes them, and this command opens their documentation:

```powershell
cargo doc --workspace --no-deps --open
```

## If it crashes

Crash logs are in `%LOCALAPPDATA%\DraftNook\crashes` on Windows and `~/Library/Application Support/DraftNook/crashes` on macOS. DraftNook keeps the logs on your computer. Read the log before sharing it because it can contain folder names.

## License

Your choice of [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). DraftNook also contains the work of others, see [THIRD_PARTY.md](THIRD_PARTY.md).

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change something, and [SECURITY.md](SECURITY.md) if you find a security problem.
