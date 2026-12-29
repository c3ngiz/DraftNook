# MCP token benchmark — Alto

[Editable design](alto.dnk) · [Saved preview](alto.png) · [Scene source](scene.json) · [Measurements](results.json)

Measures the MCP token cost of building an editable desktop screen from scratch across DraftNook's endpoints and payload strategies. The benchmark screen is **Alto**, an original rail journey interface with a fictional Zürich–Milan timetable, custom Alpine illustration, ticket card and seven-station route (103 editable layers, including 41 text layers and five SVG assets).

## How to use it

- **`/mcp/agent`** (default for new connections): Lists all 42 tools with one-sentence summaries, compact schemas (preserving enum options and array element types) and `describe_tool` to fetch any full schema on demand. `create_layers` and `update_layers` default to `ids_only: true` (pass `ids_only: false` for boxes), and `get_layers` defaults to `compact: true` (omits `x=0`, `y=0` and `font_weight=400` independently; pass `compact: false` for all fields).
- **`/mcp/scene`**: Minimal 5-tool endpoint (`get_status`, `create_scene`, `check_design`, `get_screenshot`, `undo`) for building and verifying screens with the smallest catalog.
- **`/mcp`**: Original full-schema endpoint with detailed replies by default.

Here is a minimal `create_scene` argument object for two editable labels in one frame:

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

Each run starts with a blank DraftNook editor. All five strategies produce byte-identical `.dnk` files, layer trees and live/reopened PNG renders, with zero `check_design` issues.

| Method | Writes | Write tokens | Catalog | Checks | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Standard layer tree and five SVG imports (`/mcp`) | 6 | 7,660 | 13,672 | 74 | 21,406 |
| Limit reply depth (`/mcp`) | 6 | 6,263 | 13,672 | 74 | 20,009 |
| Also request only IDs for the tree (`/mcp`) | 6 | 4,987 | 13,672 | 74 | 18,733 |
| One compact scene on `/mcp/agent` | 1 | 1,180 | 3,936 | 74 | 5,190 |
| **One compact scene on `/mcp/scene`** | **1** | **1,180** | **1,453** | **74** | **2,707** |

The totals exclude startup instructions from `initialize`, which add 184 tokens on `/mcp/agent`, 120 on `/mcp` and 69 on `/mcp/scene`.

The compact write uses 1,174 request tokens and 6 reply tokens — an **84.6%** reduction in write tokens over the standard tree + SVG imports. Including one catalog load and verification, `/mcp/agent` cuts total tokens by **75.8%** and `/mcp/scene` cuts them by **87.4%**.

## From-scratch authoring

The scene JSON measures 1,238 tokens and the five SVG sources measure 1,517, for **2,755 source tokens**. These overlap with the request data, so they are reported separately.

Counts use `tiktoken` (`o200k_base`) over minified tool names, arguments, reply text, one `tools/list` result, `check_design` and `get_screenshot` metadata. They exclude image input charges, protocol envelopes, prompts, reasoning and retries. Local paths can slightly change counts.

## Reproduce

From the repository root, with the Rust toolchain and Node.js installed:

```sh
cd examples/mcp-benchmark
npm ci
npm run benchmark
```

The [Rust example](../../crates/draftnook-mcp/examples/measure.rs) starts a fresh loopback MCP server with a temporary token for each strategy, saves and reopens the `.dnk` file, and fails if any output differs. Each run writes to `runs/comparison-*` and saves the exact `create_scene` arguments to `compact/request.json`.
