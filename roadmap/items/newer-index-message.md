+++
id = "newer-index-message"
title = "Say when a newer CLI wrote the index, not that it is stale"
bucket = "now"
rank = 12
filed = 2026-12-29
depends_on = ["never-downgrade", "dev-version"]

[refs]
files = ["cli/src/render.ts", "cli/src/model.ts", "cli/src/commands.ts", "cli/src/install.ts", "gui/src/check.rs", "gui/src/ui/check.rs"]
+++

When a newer CLI has written README.md's index or done.md in a changed format, an older CLI's `check` says "generated block is stale; run `roadmap index`". That advice is wrong: `index` rewrites the file in the old format, which then fails for everyone on the newer CLI. The message can't tell an edited item file from a CLI that is behind, because nothing in the generated block says which version wrote it.

On 2026-12-29 this happened in this repo. The global `roadmap`, the released 3.1.0, still expected the chart line that [drop-mermaid](../archive/drop-mermaid.md) removed, so it called a correct index stale while the working copy's `check` passed. The same day README.md was found with exactly that line added back, uncommitted, most likely by the global CLI or by the GUI, which runs it. Both CLIs printed `roadmap 3.1.0`, which [dev-version](dev-version.md) fixes.

The GUI shows the CLI's message, but its hover text for `[generated]` says the lists are out of date. [gui-old-cli](../archive/gui-old-cli.md) covers only a CLI too old to answer with JSON. The `version` pin in roadmap.toml makes every command warn about another version, but only in a repo that sets it.

Settled on 2026-12-29:
- **The version goes in the begin marker of each generated block.** The marker is found by its prefix, so older wording still counts.
- **A different version alone is never a problem.** `check` compares the content, and `index` leaves a block alone when only the version differs. Otherwise every release would turn CI red.
- **An older CLI refuses only when a block already differs and names a newer version.** Each command that regenerates the lists first renders them from the files as they are, before its own edit. If they match, the formats agree and the edit goes ahead, so 3.2.0 isn't blocked just because someone used 3.2.1.
- **There is no override,** in line with [never-downgrade](never-downgrade.md).

A newer marker doesn't prove that the format changed, since the lists may also be stale. So the message says to update the CLI first, and to run `index` with it if `check` still fails.

CLIs up to 3.1.0 can't be fixed: they keep the old message, and they compare the marker too, so a versioned marker alone fails their `check`. Shipping this in the same release as drop-mermaid saves most repos a second break, but not all: `index` leaves done.md alone until its list next changes, so it can start to fail for them later.

[handoff-override](../archive/handoff-override.md) is related: a global CLI may run the copy the repo pins, and the message has to name the one to update.

Done when:
- `check` reports a block that differs and names a newer version as a `[generated]` problem that names both versions and says how to update: raise the pin where package.json pins the CLI, otherwise update the global one. For a `-dev` marker it says to use that build or wait for the release.
- `index` (with `--renumber` too), `new`, `move`, `split`, `close` and `update` refuse such a block with the same message before they write anything, and `--dry-run` refuses the same way.
- a block from the same or an older version, or with no version, behaves as it does today.
- `merge-driver` keeps the block that names the newer version, so a merge can't hide it from an older CLI.
- `check --json` marks this problem with an optional field, documented in docs/json.md, and the GUI's hover text uses it to say that the CLI is behind.
- the golden files in test/fixtures/valid don't need regenerating only because the version moved.
- the CHANGELOG's upgrade notes, docs/checking.md and the rule-tag tables describe it, including the later break in done.md for 3.1.0.
- tests cover a newer, an older, an equal and a missing version, and a `-dev` one.
