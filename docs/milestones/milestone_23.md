# Milestone 23: mCP server

**Status:** done, merged on 2026-12-23  
**Branch:** `m23-mcp-server`  
**Based on:** [MVP.md](../../MVP.md), section 9, M23  
**Features:** MCP-1, MCP-2, MCP-3, MCP-4  
**Needs:** M22 merged

## Result

All 16 tools work. A script used the real app like an agent: it found the settings screen of `examples/marlow.dnk`, added a row to it as an instance, changed its texts and looked at the result. The app also answered while its window was minimized.

What turned out differently from the plan:

- Texts are changed with `update_layers`, so there is no `set_text`.
- Undo steps have no names in this app. The list behind the sign in the rail names the changes instead.
- "Connected" means that a request came within the last minute, because the server keeps no sessions.
- The port is always 47800, so an agent has to be set up only once. With several windows, the first one has the connection, and another one takes over after it closes.

Limits:

- Gradients, images, effects, styles and grids are named in the answers but cannot be changed.
- Requests wait while you drag or type. After 10 seconds, the agent is told to try again later.
- The token is stored as plain text in your settings folder. Programs that run as you can read it.

Not checked: a connection from Claude Code itself, because that would have changed your Claude settings. So the row was added by a script and not by Claude. The undo of agent changes is checked by tests, not with the keyboard in the app.

## Goal

Claude and your own scripts can read and change the open design. Every change is visible, can be undone, and nobody else gets in.

**Not in this milestone:** access to the library or other files, access over a network (not planned).

**Try at the end:** ask Claude to add a settings row, then undo it.

## Commits

| # | Commit | Result |
|---|---|---|
| 1 | `mcp: add a protected local server` | It answers, but only with the token |
| 2 | `mcp: read the document` | Tools for looking |
| 3 | `mcp: take screenshots` | The agent sees the result |
| 4 | `mcp: change layers` | Tools for working |
| 5 | `mcp: change components and variables` | Design systems too |
| 6 | `app: show agent activity` | You keep the overview |
| 7 | `mcp: test against attacks` | Security as a test |

### Commit 1: `mcp: add a protected local server`

Result: It answers, but only with the token

**Build**

- `draftnook-mcp` with `rmcp`, `axum` and `tokio`. The server runs in its own thread and starts only when it is enabled in the settings.
- It listens on `127.0.0.1`. A random token of 32 bytes is created on first use and is checked by a layer in front of all requests.
- `StreamableHttpServerConfig::default().enforce_origin_validation()`.
- The first tool is `get_status` with app version and file name.

**Choices:** the origin check must be switched on explicitly, because rmcp leaves it off by default. The token is stored in the user's settings folder and never in a design or a log.

**Learn:** why a local server needs protection: every website in your browser can try to send requests to `localhost`.

**Test:** without a token, with a wrong token, with a foreign origin, with a foreign host. All are refused.

### Commit 2: `mcp: read the document`

Result: Tools for looking

**Build**

- Tools: `list_pages`, `get_selection`, `get_layers(id, depth)`, `list_components`, `list_variables`.
- Requests go through a channel to the interface thread, which answers with a copy of the required data. If it does not answer within 10 seconds, the tool returns an error.
- Answers have their own compact format with a depth limit and paging.

**Choices:** only one thread touches the document. This is simpler than locks.

**Learn:** channels between threads, and `async` functions on the server side.

**Test:** a page with 1,000 layers does not lead to a huge answer, but to a hint about the next page.

### Commit 3: `mcp: take screenshots`

Result: The agent sees the result

**Build:** `get_screenshot(id, scale)` as PNG with at most 2,000 px per side, using the export function from M11.

**Test:** an unknown ID returns a helpful error.

### Commit 4: `mcp: change layers`

Result: Tools for working

**Build**

- Tools: `create_layers`, `update_layers`, `move_layers`, `delete_layers`, `set_text`.
- One request becomes one transaction named "Agent: create 3 layers". If one part is invalid, nothing changes, and the error names the layer and the field.

**Choices:** all changes go through `History::commit`, the same door as for the mouse. If the user is dragging at that moment, the request waits until the drag ends.

**Test:** partly invalid requests, undo in one step.

### Commit 5: `mcp: change components and variables`

Result: Design systems too

**Build:** `create_component`, `create_instance`, `set_variant`, `set_variables`, `bind_variable`.

**Test:** the loop check of M13 applies here too.

### Commit 6: `app: show agent activity`

Result: You keep the overview

**Build:** in the settings: on and off, status, copyable setup command, new token. In the editor, a small sign while an agent is connected, a list of the last changes, and a highlight on changed layers for 2 seconds.

**Test:** switching off ends existing connections.

### Commit 7: `mcp: test against attacks`

Result: Security as a test

**Build:** a test file that starts the real server and sends: wrong token, foreign origin and host, 50 MB of data, wrong JSON, numbers such as `1e308`, names of 1 MB, loops of components, 1,000 requests in a row.

**Choices:** texts in a design can contain instructions meant to mislead an agent. The setup guide says so, and tools never carry out instructions from layer texts.

**Test:** the app stays usable and the document remains valid.


## Checks before every commit

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run`, as in [milestone 0](milestone_00.md#checks-before-every-commit).

Every commit message follows MVP.md section 8 with What, Why, Rust, Read and Try, also where this plan lists no Learn or Try for a commit.

## Verified in advance

- A test server with rmcp 3.17 and axum 0.8 answered on `127.0.0.1`: no token 401, wrong token 401, correct token 200, correct token with a foreign web origin 403, with a foreign host 403.
- rmcp's source confirms that the origin check is off unless you switch it on.

Not tested: a connection from Claude Code itself.

Code and names in this plan are a design, not finished code. Compare them with the real code of the milestones before it when you start.

## Risks

| Risk | Response |
|---|---|
| An agent makes many changes that you do not want | One undo step per request and a list of changes |
| rmcp changes often | Only one crate uses it, with its own answer types |

## Done when

- [x] All 7 commits exist, and the app runs at each one
- [ ] Claude adds a settings row to a Marlow screen, and one `Ctrl+Z` removes it
- [x] The server is off after a fresh installation
- [x] MVP.md section 11 is fulfilled: old files open, gallery and command list are up to date, MVP.md matches the result
- [ ] You have read the commits and tried the app (merged before that, as you asked)
- [x] `m23-mcp-server` is merged into `main` with `git merge --no-ff`

## Questions to check your understanding

Optional. Ask me about any that are unclear.

1. Why is `127.0.0.1` alone not enough protection?
2. Why does the server not have its own way to change the document?
