# MCP token review

The MCP interface can do the same work with **70 % fewer tokens**. This needs a new endpoint with two
tools that take short scripts, next to the existing endpoints. A prototype of it was tested against the
real server at 3f647f1.

**All steps of the [plan](#plan) are done.** `/mcp/script` is part of DraftNook and the default for new
connections, see [Result of steps 4 to 7](#result-of-steps-4-to-7). `/mcp/agent` itself became 35 % cheaper,
see [Result of steps 1 to 3](#result-of-steps-1-to-3). Afterwards, `/mcp/script` was **halved once more**, from
3,495 to 1,747 text tokens, see [Halving /mcp/script](#halving-mcpscript). "Today" in this document means 3f647f1, before
all of them, and "new interface" means the prototype.

| Session of seven tasks (T1-T7) | Today, `/mcp/agent` | New interface | Change |
| --- | ---: | ---: | ---: |
| Tools | 42 | 2 | |
| Calls | 29 | 13 | -55 % |
| Tool definitions and instructions | 4,120 | 1,067 | -74 % |
| Schema lookups | 2,115 | 508 | -76 % |
| Other requests | 2,037 | 1,325 | -35 % |
| Other replies | 3,159 | 541 | -83 % |
| **Text tokens** | **11,431** | **3,441** | **-70 %** |
| Screenshot tokens | 4,518 | 2,178 | -52 % |
| Reading the whole Alto screen | 6,381 | 1,933 | -70 % |

The bill falls less than the token count, because other context is paid for as well. With 20,000 tokens
of other context and prompt caching, the same session costs about **45 % less** (see [Cost](#cost)).

T1 builds Alto, T2 changes a text, T3 reads and restyles a card, T4 makes a component with three
instances, T5 adds eight variables and a dark copy, T6 adds a prototype link, T7 repairs a wrong value.
Every change is followed by a design check and a screenshot, except in T6 and T7.

## Contents

- [What changed since the first review](#what-changed-since-the-first-review)
- [Findings in today's interface](#findings-in-todays-interface)
- [State of the art](#state-of-the-art)
- [The new interface](#the-new-interface)
- [Is everything still possible?](#is-everything-still-possible)
- [Blind tests](#blind-tests)
- [Cost](#cost)
- [Plan](#plan)
- [Result of steps 1 to 3](#result-of-steps-1-to-3)
- [Result of steps 4 to 7](#result-of-steps-4-to-7)
- [Halving /mcp/script](#halving-mcpscript)
- [Limits of this review](#limits-of-this-review)

## What changed since the first review

The first review compared tool lists and requests. It had these gaps, which are closed here:

| Gap | Now |
| --- | --- |
| Screenshots were not counted | Counted. One Alto screenshot costs 1,440 tokens, more than building Alto (1,174) |
| The replies of the script design were invented | All replies come from the real server |
| Nothing proved that all functions remain | 225 checks compare the old and the new way |
| One blind test per variant, checked by hand | 24 runs with two model sizes, scored by a program |
| Every call was counted once | The cost of reading the context again is modelled |
| `create_layers` was only judged by size | Its schema is also too large for Codex, see finding 2 |

## Findings in today's interface

Ordered by the tokens they cost in the measured session. Line numbers are those of 3f647f1, in
`crates/draftnook-mcp/src`.

1. **Many calls.** 29 calls for seven tasks. Every call makes the model read the whole context again.
   A check and a screenshot are always calls of their own, and so are search and change, variable and
   use, component and property.
2. **Large schemas.** `create_layers` has 15,251 bytes and `set_interactions` 5,956 bytes on `/mcp`.
   Codex shortens schemas above 5,000 bytes and drops all descriptions first. On `/mcp/agent` the
   schemas are small enough, but nested objects appear as a bare `object` (`compact_field`,
   `tools.rs:721`). Models then need `describe_tool`: 3 to 6 times per run in the first blind test.
3. **The hint points to the largest schema.** `AGENT_HINT` (`tools.rs:49`) recommends
   `describe_tool("create_layers")`, which costs 3,929 tokens.
4. **Screenshots at full size.** `get_screenshot` uses scale 1 by default (`tools.rs:314`).
5. **Reading repeats defaults.** `get_layers` on Alto spends about 1,770 of 6,381 tokens on `.0` (804), hug
   modes (410), names equal to the text (242), the font Inter (164), clip (89) and full opacity (61).
6. **Replies nobody needs.** `set_interactions` returns the whole layer (`prototype.rs:474`).
   `create_components`, `create_instances` and `set_mode` cannot return IDs only. `duplicate_layers`
   lists every inner pair (`write.rs:472`): 454 tokens for Alto, although all IDs move by the same number.
7. **The check lists every color without a variable** as soon as one color variable exists
   (`check.rs:70`): 898 tokens for the check in T5.
8. **Bulk changes need a full read.** `find_layers` cannot search by font size or color. "All texts of
   size 14 become 15" took both larger-model runs of today's interface a complete read of the screen.
9. **Unclear texts, found by the blind tests.** `duplicate_layers` does not say that `x` and `y` are
   offsets (all four runs first put the copy in the wrong place). `text_style` does not say that it needs the
   ID. `create_instances` does not say that component properties go into `values`. `set_variables` does
   not name the mode of a new collection ("Mode 1"). A `null` size in a `create_scene` tuple is refused.
10. **Errors without a place.** A wrong enum value names neither the layer nor the field.
11. **Texts move when they are copied by hand.** A centered or right-aligned hugging text gets its `x`
    shifted on creation (100 becomes 70), but not on update. A layer that is read and created again
    therefore moves. This is a small bug and not a token problem.

Already good, and to be kept: replies are plain text without `structuredContent` (`tools.rs:811`),
batches are one undo step, IDs are short, `create_scene` shares styles and repeats rows, and the tool
list never changes during a session.

## State of the art

What was found in papers, official documentation and other design tools, and whether it fits here.
"Checked" means that the original page was read again for this review.

| Technique | Evidence | Use here |
| --- | --- | --- |
| **One script instead of many calls** | 70 to 90 % fewer tokens in a study with three open models ([arXiv 2611.19123](https://arxiv.org/abs/2611.19123), checked). Anthropic measured 37 % for whole tasks ([article](https://www.anthropic.com/engineering/advanced-tool-use)) | Core of the new interface. A small language instead of JavaScript, so that no sandbox is needed |
| **Few tools** | Figma, Penpot, Sketch, tldraw and pen.dev now write through one script tool. Copilot went from 40 to 13 tools and solved 2 to 5 points more ([GitHub](https://github.blog/ai-and-ml/github-copilot/how-were-making-github-copilot-smarter-with-fewer-tools/)) | Two tools |
| **Help on demand** | Clients load tools only when needed: Claude Code, Codex, Copilot CLI and Cursor ([Claude Code](https://code.claude.com/docs/en/mcp), [Cursor](https://cursor.com/blog/dynamic-context-discovery)) | Four help topics of 131 to 324 tokens. A search layer in the server is not needed as well |
| **One line per layer when reading** | 45 to 50 % fewer bytes than YAML, shared styles save another 11 to 20 % ([Framelink 394](https://github.com/GLips/Figma-Context-MCP/pull/394), [389](https://github.com/GLips/Figma-Context-MCP/pull/389)) | Used: 70 % fewer tokens than today's JSON |
| **Smaller pictures** | Claude counts one token per 28 x 28 pixels ([documentation](https://platform.claude.com/docs/en/build-with-claude/vision), checked). More screenshots did not improve quality ([Braintrust](https://www.braintrust.dev/blog/paper-vs-figma-mcp), checked) | Default of at most 500,000 pixels, full size on request |
| **The reply is the check** | Figma returns the changed IDs and advises one screenshot at the end ([guide](https://raw.githubusercontent.com/figma/mcp-server-guide/main/skills/figma-use/references/validation-and-recovery.md)) | `edit` returns IDs and the problems of the changed layers |
| **Errors that repair** | Feeding errors back adds 5 to 30 points, mostly in the first two rounds ([arXiv 2604.10508](https://arxiv.org/abs/2604.10508)) | Good lines stay, only the wrong ones are sent again |
| **Plain text replies** | Codex and Claude Code prefer `structuredContent` and can lose text and pictures, Cursor ignores it ([Cursor forum](https://forum.cursor.com/t/mcp-tool-results-containing-only-structuredcontent-are-silently-dropped/167346)) | Keep today's plain text |
| **Prompt caching** | Cached context costs 5 % on Opus and Sonnet 5.6 and 10 % on Haiku 5.5. Writing it costs 125 % ([prices](https://platform.claude.com/docs/en/about-claude/pricing), checked) | Keep the tool list stable |
| TOON and similar formats | Accuracy falls by about 9 points, and parallel calls break ([arXiv 2605.29676](https://arxiv.org/abs/2605.29676), checked). On nested data TOON is 6 to 20 % larger than compact JSON ([TOON](https://github.com/toon-format/toon)) | **Not used** |
| HTML or Tailwind for writing | Good results in Paper and Webflow, about as short as this script | **Not used**: components, variables, prototypes and layer IDs have no HTML form |
| Unlocking tools during a session | Conflicts with the 2026-07-28 specification and empties the cache ([changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog.md)) | **Not used** |

An unknown format is the main risk of this approach. That is why the syntax stays close to CSS, uses the
server's own property names, and was tested with a small model.

## The new interface

[new-interface/catalog.json](new-interface/catalog.json) holds the instructions and both tools,
[new-interface/help.md](new-interface/help.md) the help topics, both as tested with the prototype. The
texts that DraftNook uses are in `crates/draftnook-mcp/src/script/help/`.

- `look` reads: status, selection, pages, components, variables, styles, layer tree, search, check,
  screenshot, SVG and CSS. Several queries fit into one call.
- `edit` changes everything with a script. The whole of T4:

```text
component 104
 prop 105 text Label
in 106
 instance 104 Label=Save
 instance 104 Label=Cancel
 instance 104 Label=Delete
shot 106
```

What saves the tokens:

- **One script for many steps.** `@name` stands for a layer, copy, page or style made earlier in the
  same script, so no reply is needed in between.
- **Positions first, defaults left out**, styles named once, rows repeated from a small table.
- **`replace`** changes a text, color or property everywhere without reading first:
  `replace #132E45 => $ink`.
- **Lines that are read can be written back.** Reading and writing use one syntax.
- **Short replies**: `ok 120-128`, problems of the changed layers, and for copies one offset.
- **Mistakes stay cheap**: other lines are applied, the wrong line is named with the allowed values.
  `all_or_nothing` restores today's behavior.

## Is everything still possible?

Yes, for all 42 tools of `/mcp/agent`. The tests are in [prototype/](prototype/).

- **175 property checks.** Each of the 57 layer properties was set with the old tools and with a script,
  on creation and, where possible, on change. Then the script line was read and written back. 174 pairs are identical.
  The one difference is finding 11, which today's tools have as well.
- **50 operation checks** cover the other tools and the limits: pages, components, variants, instances,
  variables, modes, styles, interactions, imports, charts, export, undo, deletion and rollback.
- **Alto built both ways** gives the same 103 layers.

| Today | New |
| --- | --- |
| `create_scene`, `create_layers`, `create_instance(s)` | lines such as `frame`, `text`, `instance`, `file` |
| `update_layers`, `bind_variable(s)`, `set_variant`, `set_mode` | `ID PROPS`, with `key=$variable`, `Property=value`, `mode=Theme:Dark` |
| `skip_failed` | the default, `all_or_nothing` turns it off |
| `move_layers`, `duplicate_layers`, `delete_layers`, `delete_page`, `delete_tokens`, `undo` | `move`, `dup`, `delete`, `undo` |
| `create_component(s)`, `create_property`, `create_properties`, `create_variants` | `component`, `prop`, `variants` |
| `set_variables`, `set_text_styles`, `rename_token` | `vars`, `textstyle`, `rename` |
| `set_interactions`, `set_flow` | `on`, `flow` |
| `create_page`, `update_page` | `page` |
| `create_chart`, `import_svg`, `add_image` | `chart`, `svg`, `image` |
| `get_status`, `get_selection`, `list_pages`, `list_components`, `list_variables`, `list_styles` | `status`, `selection`, `pages`, `components`, `vars`, `styles` |
| `get_layers`, `find_layers`, `check_design`, `get_screenshot`, `export_layer` | `tree`, `find`, `check`, `shot`, `svg`, `css` |
| `describe_tool`, `compact`, `ids_only`, `depth` of write tools | not needed |

## Blind tests

Every run was a fresh model that saw only the tool definitions and ten tasks. It worked on its own live
copy of the server. A program compared the finished document with the tasks.

| Average per run | Runs | Tasks solved | Calls | Failed calls | Text tokens |
| --- | ---: | ---: | ---: | ---: | ---: |
| **Round 1**, today | 5 | 50 of 50 | 28 | 1 | 11,021 |
| Round 1, first prototype | 5 | 50 of 50 | 11 | 3 | 5,134 |
| **Round 2**, unseen tasks, today | 4 | 38 of 40 | 29 | 3 | 17,807 |
| Round 2, second prototype | 4 | 40 of 40 | 9 | 2 | 6,331 |
| **Final prototype**, both task sets | 2 | 20 of 20 | 8 | 0 | 4,277 |

- Text tokens include tool definitions, instructions, requests and replies. A call counts as failed when any
  part of it was refused.
- Rounds 1 and 2 used Haiku and Sonnet, the final runs only Haiku, the smaller model.
- Four more Haiku runs between round 2 and the final version solved 38 of 40 tasks. Both misses came from
  unclear texts that were then corrected: brackets in the help that were typed literally, and `@name` at
  the end of a line.
- Both tasks that today's interface missed are C3, "put the icon in front of the text". The wording can
  also mean "above it", so this is not counted as a weakness of today's interface.
- The larger model saved more: 5,561 against 16,830 tokens in round 2. The smaller one 7,101 against 18,785.

The tasks are in [blind-tests/](blind-tests/), the results of every run in
[blind-tests/results.json](blind-tests/results.json).

## Cost

Relative to one input token: writing to the cache costs 1.25, reading from it 0.05, output 5 (prices of
Opus and Sonnet 5.6). One call per model turn, session T1-T7 with screenshots.

| | Today, all tools loaded | Today, tools loaded on demand | New |
| --- | ---: | ---: | ---: |
| Without other context | 45,117 | 40,104 | 16,553 (-59 to -63 %) |
| With 20,000 tokens of other context | 99,117 | 94,104 | 54,553 (-42 to -45 %) |
| Context tokens read in all turns | 912,272 | 856,562 | 340,102 |

- The number of calls matters most here. A client that sends several calls in one turn narrows the gap.
- Newer Claude models (4.7 and later) count about 30 % more tokens. A third-party test found 1.13 times
  for JSON and 1.36 times for code. With these factors the session is about 12,900 against 4,700, which
  is still 64 % less.

## Plan

Each step is useful alone. Steps 1 to 3 change only the existing endpoints. Line numbers are those of 3f647f1.

| Step | Work | Files | Expected effect |
| --- | --- | --- | --- |
| 1, done | Limit the default screenshot to 500,000 pixels, `scale` overrides it | `tools.rs:314` | 780 tokens per large screenshot |
| 2, done | Shorter replies: IDs only from `set_interactions`, `set_mode`, `create_components`, `create_instances`; an offset instead of `inside` pairs; colors without variable as a count, with an option for the list; no default values in `get_layers` | `prototype.rs:474`, `write.rs:472`, `check.rs:70`, `read.rs` | 11,431 to about 10,600 in T1-T7, 28 % on a full read |
| 3, done | Name the nested fields, drop the hint to `create_layers`, fix the texts of finding 9 | `tools.rs:49`, `tools.rs:721` | 7,999 together with step 2, no lookups |
| 4, done | `look`: tree as lines, with shared styles, folded drawings and search by property | new `script/read.rs`, on top of `read.rs`, `search.rs`, `check.rs` | 70 % on reads |
| 5, done | `edit`: parser and commands. They call the existing functions and end in one commit, so that a script is one undo step | new `script/{parse,layers,commands}.rs` | the session above, 3,441 |
| 6, done | New endpoint `/mcp/script`, both tools with read-only and destructive hints | `server.rs:124`, `tools.rs:55` | |
| 7, done | Port the 225 checks to Rust tests, repeat the blind tests, then make `/mcp/script` the default for new connections. Keep `/mcp/agent` and `/mcp` | `tests/` | |

Rules that `/mcp/script` keeps, and that later changes should keep as well:

- Each input schema stays below 5,000 bytes and each description below 4,096 characters. Codex and
  Claude Code cut longer ones. A test checks this.
- Text replies stay below 8 KB if possible. Longer trees end with `more: skip=n`.
- No `structuredContent`, no changing tool list, no state in the server between calls.
- An unexpected indented line is an error and never ignored. This was the most expensive mistake of the
  first prototype.

## Result of steps 1 to 3

The same requests, sent to the server before and after the change:

| T1-T7 on `/mcp/agent` | Before | After | Change |
| --- | ---: | ---: | ---: |
| Tool definitions and instructions | 4,120 | 4,189 | +2 % |
| Schema lookups | 2,115 | 0 | |
| Requests | 2,037 | 2,037 | 0 % |
| Replies | 3,159 | 1,164 | -63 % |
| **Text tokens** | **11,431** | **7,390** | **-35 %** |
| Screenshot of Alto | 1,440 | 682 | -53 % |
| Reading the whole Alto screen | 6,381 | 4,618 | -28 % |

- **Two more blind tests** with Haiku solved 10 of 10 tasks each and never called `describe_tool`. With the
  first task set, the run needed 5,860 tokens, against 10,743 on average before. With the second one it
  was 11,082 against 18,785. This is one run per task set, so the exact values can vary. Both are
  in [results.json](blind-tests/results.json), as "changed".
- **The 225 checks** of the prototype were repeated against the changed server, with the same result. The
  prototype first fills in what the shorter replies leave out, which shows that nothing is lost.
- **`/mcp` and `/mcp/scene`** keep their detailed replies. Only the smaller screenshots apply to them too.
  Their texts grew by 157 and 49 tokens, because some descriptions are clearer now.
- **A single `create_scene`** without any lookup costs about 55 tokens more on `/mcp/agent`, for the
  same reason. The savings come from replies, reads and lookups.

Where the result differs from the plan:

- `clip` is still shown for every frame. A test and a comment in the code require it, because other tools
  have the opposite default. It costs about 90 tokens on Alto.
- All 42 tools stay. Dropping the four that have a twin for several layers would save about 400 tokens,
  but clients can have permissions for each tool.
- Bulk changes by font size still need a full read on `/mcp/agent` (finding 8). `/mcp/script` has `replace` and
  `find font_size=14` for this.

The texts are in `catalog.rs`. A test fails if a nested field or option is missing there.

## Result of steps 4 to 7

The real `/mcp/script`, measured like the prototype:

| T1-T7 | `/mcp/agent` before | `/mcp/agent` now | `/mcp/script` |
| --- | ---: | ---: | ---: |
| Calls | 29 | 26 | 13 |
| Tool definitions and instructions | 4,120 | 4,189 | 1,067 |
| Requests and lookups | 4,152 | 2,037 | 1,368 |
| Replies | 3,159 | 1,164 | 1,060 |
| **Text tokens** | **11,431** | **7,390** | **3,495** |
| Reading the whole Alto screen | 6,381 | 4,618 | 1,933 |

That is **69 % less** than before, and 54 tokens more than the prototype. Replies include the help texts.

- **Checks.** The 225 checks are now Rust tests, in `tests/script_props.rs` and `tests/script.rs`. The one known
  difference (finding 11) remains. Alto from a script and from `create_scene` gives the same file, byte for
  byte. It is also a sixth way in the [benchmark](../../examples/mcp-benchmark/README.md), with 2,119 tokens
  against 2,760 for the best one so far.
- **Blind tests.** Six new runs on the real endpoint, four with Haiku and two with Sonnet, solved 60 of 60
  tasks, with 6 calls and 3,732 text tokens on average: 3,497 for the first task set and 3,968 for the
  second one, against 11,021 and 17,807 before. 2 of their 36 calls had an error. They are in
  [results.json](blind-tests/results.json), as "script". After the first four runs one help line was
  rewritten, because Haiku had typed the placeholder `PROPS` literally. The last two runs used the final texts.
- **One script is one undo step**, for the user and for `undo`. A line that fails is taken back alone, and a
  script without any effect leaves the user's redo as it was.
- **Default.** The app sets up new connections with `/mcp/script`. Entries with `/mcp` or `/mcp/agent` keep their
  address when the token is refreshed.

Where it differs from the prototype:

- `undo` must be the first line, because it takes back earlier scripts as a whole.
- `file` works everywhere: directly on a page, at an index, and next to instances.
- `find` also searches by properties, such as `find #132E45 font_size=14`.
- After a script, up to 12 places are checked and up to 20 problems named. The prototype only checked the
  first place of a large script.
- A script stops after 5 seconds, because the window waits for it. The answer names the first line that is
  missing.

## Halving /mcp/script

The same session T1-T7 on the real endpoint, before and after this work:

| T1-T7 | Result of steps 4 to 7 | Now | Change |
| --- | ---: | ---: | ---: |
| Calls | 13 | 7 | -46 % |
| Tool definitions and instructions | 1,067 | 585 | -45 % |
| Requests | 1,368 | 1,088 | -20 % |
| Replies | 1,060 | 74 | -93 % |
| **Text tokens** | **3,495** | **1,747** | **-50 %** |
| Screenshot tokens | 2,244 | 1,013 | -55 % |
| Reading the whole Alto screen | 1,933 | 1,137 | -41 % |

All 103 layers have the same properties as before. Their order in the file differs in T1, because the
shorter script writes equal layers as a list. The scene of the [benchmark](../../examples/mcp-benchmark/README.md)
keeps the order and gives the same file, byte for byte. It now needs 1,481 instead of 2,119 tokens.

The bill falls less. With the model from [Cost](#cost) and 20,000 tokens of other context, the session costs
about 23 % less, and without other context about 41 %. More than half of the
first number comes from the fewer calls.

What made the difference:

- **One example instead of rules.** The description of `edit` is one script that uses almost every command. It
  replaces the help topics, which cost a call and up to 324 tokens each. Help now
  comes with an error, or when it is asked for.
- **A script can look as well.** `shot`, `check` and `tree` are also lines in `edit`, so a change and its picture
  are one call. The picture shows only what changed.
- **"ok" is the whole answer** if nothing is unclear. New IDs come as ranges, and only when a name was used.
- **Lists.** `Label=Save|Cancel|Delete` makes three layers, `56+40` counts on, and `'Stop 1'..'Stop 3'` needs no IDs.
- **An outline for finding things.** `tree` alone gives all IDs of a page in about 500 tokens for the test document. Properties
  come with `tree 12`.
- **Wrong words cost one line.** The rest of the script stays, and the answer names the line and what to write.
  Spellings that agents tried again and again are now accepted.

### Blind tests of this work

Eight rounds, as before with fresh models that saw only the tool definitions. A third task set was added. It
gives names instead of IDs, so that the agents have to search. Round 8 is the final text.

| Average per run | Runs | Tasks solved | Calls | Text tokens |
| --- | ---: | ---: | ---: | ---: |
| Steps 4 to 7, Haiku, sets 1, 2 and 3 | 6 | 60 of 60 | 7 | 4,707 |
| **Round 8, Haiku**, sets 1, 2 and 3 | 12 | 118 of 120 | 7 | **2,049** |
| Steps 4 to 7, Sonnet, sets 1 and 2 | 2 | 20 of 20 | 4 | 3,811 |
| **Round 8, Sonnet**, sets 1, 2 and 3 | 3 | 30 of 30 | 3 | **1,682** |

By task set, Haiku needs 1,668 instead of 2,660 tokens for the first one, 2,113 instead of 4,726 for the second
one, and 2,365 instead of 6,734 for the third one. Single runs of round 8 are between 1,122 and 3,080 tokens.

- **Reading back was the largest waste.** In round 7, 58 % of all reply tokens were reads after the first
  outline, mostly of what had just been written. They led to a correction of none of the five mistakes. The averages were 2,489 (Haiku) and 2,512 (Sonnet).
  For round 8 the description got "reading back wastes tokens", and `w=fill` works without a layout.
- **An example is copied literally.** In round 6 all four Haiku runs used the transition of the example, `slide`,
  where the task asked for a push. The example now uses neither.
- **The two misses of round 8** are an icon behind the text instead of in front of it (the answer says "comes last"),
  and a variable `actions` instead of `space/actions`. The earlier version missed nothing in its 80
  tasks. With so few runs, the difference can be chance.
- Round 6 ran while a build slowed the computer down. One of its runs built a screen twice after a call had hung.
  It is in the data with a note. Two more runs are left out: one of round 4, whose
  server was stopped too early by mistake, and one of round 5, which waited for a permission.
- After round 8, three more spellings were accepted that had been errors: `in=12` on the line of a new layer,
  `in=card` for `in=@card`, and quotes around the old text of `replace`. The texts did not change.

Every run is in [results.json](blind-tests/results.json), as "halving 1" to "halving 8".

### Mistakes that were found on the way

These were in the version of steps 4 to 7 and are fixed:

- Texts that hug their content kept the old width after a change. This was on all endpoints.
- `component 104 : Button` set the description instead of the name, and `blur=` deleted the shadows of a layer.
- A later `on` deleted earlier interactions with another trigger.
- `w=fill` without a layout made a text 0 wide.
- One wrong word deep in a block dropped the whole block, and one wrong line in `vars` also those that
  build on it.
- `find Card` did not find names, and `replace #hex` left out gradients and shadows.
- `vars Space space/gap=12` in one line created nothing and did not say so.

## Limits of this review

- Tokens are `o200k_base` over minified JSON, without the fixed overhead of a client. The counter of
  Claude is not public offline, so the numbers for Claude are estimates.
- The tables before the plan were measured with a prototype, a JavaScript layer in front of the server.
- The blind tests are few and used two Claude models. GPT and Gemini models were not tested.
- The texts of `/mcp/script` were improved with the same three task sets that measure them. Other tasks can
  cost more.
- T1 to T7 and all task sets were written for this review. Only Alto is a real screen. The prototype was
  improved after the first set, and once more after the second.
- Figures in "State of the art" that are not marked as checked come from research notes and were not read
  a second time. The same goes for the 4,096 character limit in the plan. Many are statements of vendors
  about their own products.
- `check_design` refuses pages with more than 2,000 layers. This stays as it is.
