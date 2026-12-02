+++
id = "json-write-results"
title = "JSON results from the write commands, and check --json"
filed = 2026-11-25
milestone = ["gui-edit"]
depends_on = ["gui-read-interface"]
updated = 2026-12-02
closed = 2026-12-02
outcome = "shipped"
shipped_as = "#52"
reason = "as-planned"
+++

The GUI planned in [gui-breakdown](../archive/gui-breakdown.md) edits through the CLI's write commands and shows check problems per row. [gui-read-interface](../archive/gui-read-interface.md) gives it a snapshot to read, but leaves the write commands and `check` out, as its 2026-11-12 note says. This item is that part.

It needs:
- **JSON results from the write commands** (`new`, `move`, `split`, `close`, `decide`): what changed, and which other items shifted rank. A refusal carries its rule tag and the ids it names, so the GUI can show the CLI's message word for word and link to the item that blocks the edit.
- **`check --json`**: every problem with its rule tag, and the item it belongs to, if any, so the GUI can mark rows and list the problems that belong to no row.

Both follow the `--json` contract gui-read-interface sets: one document on stdout whatever happens, with `schema` and `ok`, warnings in the document, and an exit code that agrees with `ok`. Scripts and agents get the same benefit.

Done when every write command and `check` take `--json`, the output is documented under the same schema version, and tests fail when its shape changes without the version moving. The GUI's editing ([gui-editing](../items/gui-editing.md)) and its check panel ([gui-check-panel](../items/gui-check-panel.md)) depend on it; its read-only view doesn't.

**2026-12-02:** settled in the plan, after a review:
- Every write command and `check` answer in schema 1, which only gains documents and fields: write results are `{command, id, dry_run, lines, changes, written, removed}`, with each change `created`, `moved`, `shifted`, `closed` or `decided` and its place before and after; `check --json` lists its problems. The text output doesn't change by a byte.
- A refusal is a new failure, `refused`, carrying the problems the edit would add. Each problem names the file it sits on (`path`, `id`) and the other items and milestones its message names (`ids`), so the GUI finds the blocker without parsing the message.
- `--dry-run` on the five write commands, so the GUI can ask whether an edit is allowed before offering it.
- New documents give paths relative to the roadmap, as `export` does; `list --json` keeps its paths relative to where it ran.
- Ships as 3.1.0; [close-body](../items/close-body.md), the breaking change, follows as 4.0.0.

**2026-12-02, later:** close-body turned out not to break anything (old `close --outcome` calls keep working), so both ship together as 3.1.0.

**2026-12-02: shipped in #52, as planned.** Every write command and check answer in schema 1, with --dry-run on all five; the GUI's editing reads the results and refusals. Released with close-body as 3.1.0.
