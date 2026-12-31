# Prototype

A client that offers the two new tools and carries them out on the real server. It shows that the
interface works and is not meant to be shipped.

- `gateway.mjs` contains the parser, the commands and the reader, `catalog.mjs` the texts for the model.
- `check-properties.mjs` compares every property with today's tools. One difference is expected: a
  centered text that is read and created again (finding 11 of the review).
- `check-operations.mjs` checks all other operations.
- `session.mjs` measures the tasks T1 to T7. `alto.txt` is its script for the Alto screen.

Run from the repository root, after `npm ci` in `examples/mcp-benchmark`. The output folder must not exist.

```sh
cargo run -p draftnook-mcp --example measure -- /tmp/check node docs/mcp-token-review/prototype/check-operations.mjs
```
