# DraftNook

A local, open-source interface design tool for Windows, written in Rust. It is a personal project for designing app and web screens, and for learning Rust and design systems along the way.

**Status:** version 0.1. All planned features are built, but only tests and its developers have used it so far, so keep copies of important designs. You can draw frames and shapes, arrange them in layers and pages, and save them. The panel on the right edits their position, size, colors, gradients, strokes and shadows. Text can be written on the canvas, in all installed fonts. Layers snap to each other, can be grouped, aligned and copied, and `Ctrl+K` finds every action. Images and SVG files can be dropped onto the canvas, and layers can be exported as PNG, JPG, SVG and PDF. Frames arrange their content with auto layout (`Shift+A`), in a row, a column or a grid. Without it, constraints decide where layers stay when their frame changes its size. Layers can be turned, flipped and scaled, and rulers, guides and a pixel grid (`Shift+R`, 800% zoom) help to place them exactly. The pen (`P`) and the pencil (`Shift+P`) draw paths, and a double-click opens their points. Shapes can be combined (`Alt+Shift+U`), flattened (`Ctrl+E`) and used as masks (`Ctrl+Alt+M`), and strokes and text can become paths. Layers have blend modes, blurs, noise and glass that bends what is behind it. A frame can become a component (`Ctrl+Alt+K`), and all its copies follow it. A component can have variants, such as sizes, and properties, such as a label or an icon. Variables and styles give colors, numbers and fonts a name, and a mode such as Dark changes them all at once. `examples/marlow.dnk` shows this with four screens. The app starts with a library of all your designs, with projects, a search and a trash. Claude and other AI agents can work on the open design through a local MCP server, which is off by default. Dev mode (`Shift+D`) shows measurements, notes, and the code of a layer for the web and for phones. The prototype tab connects screens, and `Ctrl+Alt+Enter` plays them like a real app, with variables, conditions and layers that move from one screen to the next. A board is a second kind of file for sketching ideas: sticky notes (`S`), shapes with text, connectors (`X`) that follow them, markers, stamps, tables and code. A deck is the third kind of file: its frames are slides (`Ctrl+M` adds one) with speaker notes, `F5` presents them, and they can be exported as one PDF. A design can be published as a library, so that other files use its components, styles and variables and review every update. Variables can be exported and imported as design tokens. `Ctrl+F` finds and replaces texts and names, the Tools panel also checks the contrast of texts, and `F1` lists all shortcuts. `cargo run -- --gallery` shows all widgets.

![The editor with an example design](docs/editor.png)

## Run it

You need Windows and [Rust](https://rustup.rs) 1.100 or newer.

```powershell
cargo run
```

The first build takes about a minute and needs about 2 GB of disk space, and more once you also make release builds. `cargo clean` frees it again.

## Make an installer

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

This needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`). The installer is written to `target\installer`. It installs for the current user without an administrator, and a double click on a `.dnk` file then opens DraftNook. Uninstalling keeps designs and settings.

The installer is not signed, so Windows shows a warning at the first start: choose "More info", then "Run anyway".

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

The reason is in the newest file in `%LOCALAPPDATA%\DraftNook\crashes`. DraftNook never sends it anywhere. Look through it before you share it, because it can contain names of folders on your computer.

## License

Your choice of [MIT](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). DraftNook also contains the work of others, see [THIRD_PARTY.md](THIRD_PARTY.md).

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change something, and [SECURITY.md](SECURITY.md) if you find a security problem.
