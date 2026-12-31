# MCP token benchmark — Alto

[Editable design](alto.dnk) · [Saved preview](alto.png) · [Scene source](scene.json) · [Script source](scene.txt) · [Measurements](results.json)

Measures the MCP token cost of building an editable desktop screen from scratch across DraftNook's endpoints and payload strategies. The benchmark screen is **Alto**, an original rail journey interface with a fictional Zürich–Milan timetable, custom Alpine illustration, ticket card and seven-station route (103 editable layers, including 41 text layers and five SVG assets).

## How to use it

- **`/mcp/script`** (default for new connections): Two tools. `edit` runs a script with one line per layer or command, and `look` answers queries such as `tree`, `find`, `check` and `shot`. `edit` can end with `shot` as well. An error says what to write instead, and `look` with `help` explains the rest.
- **`/mcp/agent`**: Lists all 42 tools with one-sentence summaries and compact schemas that name the fields of nested objects. `describe_tool` fetches any full schema on demand. Replies are short:
  - `create_layers` and `update_layers` answer with IDs and warnings (pass `ids_only: false` for boxes). `create_components`, `create_instances`, `set_mode` and `set_interactions` do the same, and `depth` adds the boxes of new instances.
  - `get_layers` defaults to `compact: true`. It leaves out `x=0`, `y=0`, the font Inter, `font_weight=400` and names that repeat the text. Layers that hug their content have a measured `size` instead of `width` and `height`. Pass `compact: false` for all fields.
  - `duplicate_layers` gives `inside_offset`, the distance from the old to the new IDs, and lists the IDs only if they are not equally far apart.
  - `check_design` counts the colors without a variable (pass `colors: true` to list them).
- **`/mcp/scene`**: Minimal 5-tool endpoint (`get_status`, `create_scene`, `check_design`, `get_screenshot`, `undo`) for building and verifying screens with the smallest catalog.
- **`/mcp`**: Original full-schema endpoint with detailed replies by default.

On all of them, a screenshot has at most 500,000 pixels unless `scale` is set.

Two editable labels in one frame, as a script for `edit`:

```text
.label 14 #132E45
frame 0,0,320,96 #FFF : Stops
 text 16,$2 .label : $1
 * Zürich HB|16
 * Milano Centrale|52
```

The same as arguments for `create_scene`:

```json
{
  "styles": {
    "label": ["text", {"font_size": 14, "fill": "#132E45"}]
  },
  "layers": [
    ["frame", "Stops", 0, 0, 320, 96, {"fill": "#FFFFFF"}, [
      {"each": ["label", null, 16, null], "rows": [["Zürich HB", 16], ["Milano Centrale", 52]]}
    ]]
  ]
}
```

- A layer tuple is `[kind_or_style, name_or_text, x, y, width?, height?, props?, children?]`. Omit both sizes or give both. Local `styles` supply default properties.
- Repeat siblings with `{each: layer, rows: [[...], ...]}`. Each row fills `null` array entries left to right (including children) with string, number or boolean scalars. Properties inside objects stay constant and repeats cannot nest.
- Place local PNG, JPG, WebP or SVG artwork at natural size by setting `dir` to an absolute directory (no subdirectories) and adding `["asset", name, x, y, filename]` inside a frame, group or section. SVG shapes remain editable.
- Optional `parent` targets an existing page or container. The entire request is one undo step and returns `{ids, warnings?, missing?}`. Limits: 1,000 layers after expansion, 32 nesting levels and 10 MB of local assets in total.

## Token comparison

Each run starts with a blank DraftNook editor. All six strategies produce byte-identical `.dnk` files, layer trees and live/reopened PNG renders, with zero `check_design` issues.

| Method | Writes | Write tokens | Catalog | Checks | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Standard layer tree and five SVG imports (`/mcp`) | 6 | 7,660 | 13,829 | 78 | 21,567 |
| Limit reply depth (`/mcp`) | 6 | 6,263 | 13,829 | 78 | 20,170 |
| Also request only IDs for the tree (`/mcp`) | 6 | 4,987 | 13,829 | 78 | 18,894 |
| One compact scene on `/mcp/agent` | 1 | 1,180 | 4,090 | 60 | 5,330 |
| One compact scene on `/mcp/scene` | 1 | 1,180 | 1,502 | 78 | 2,760 |
| **One script on `/mcp/script`** | **1** | **875** | **575** | **31** | **1,481** |

The totals exclude startup instructions from `initialize`, which add 99 tokens on `/mcp/agent`, 120 on `/mcp`, 69 on `/mcp/scene` and 12 on `/mcp/script`.

The compact write uses 1,174 request tokens and 6 reply tokens — an **84.6%** reduction in write tokens over the standard tree + SVG imports. Including one catalog load and verification, `/mcp/agent` cuts total tokens by **75.3%** and `/mcp/scene` cuts them by **87.2%**.

The script needs 88.6% fewer write tokens and 93.1% fewer tokens in total. It also covers everything that `/mcp/agent` can do, unlike `/mcp/scene`.

## From-scratch authoring

The scene JSON measures 1,238 tokens and the five SVG sources measure 1,517, for **2,755 source tokens**. The script says the same as the scene JSON in 835 tokens. These overlap with the request data, so they are reported separately.

Counts use `tiktoken` (`o200k_base`) over minified tool names, arguments, reply text, one `tools/list` result, `check_design` and `get_screenshot` metadata. They exclude image input charges, protocol envelopes, prompts, reasoning and retries. Local paths can slightly change counts.

## Reproduce

From the repository root, with the Rust toolchain and Node.js installed:

```sh
cd examples/mcp-benchmark
npm ci
npm run benchmark
```

The [Rust example](../../crates/draftnook-mcp/examples/measure.rs) starts a fresh loopback MCP server with a temporary token for each strategy, saves and reopens the `.dnk` file, and fails if any output differs. Each run writes to `runs/comparison-*` and saves the exact `create_scene` arguments to `compact/request.json`.
