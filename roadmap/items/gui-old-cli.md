+++
id = "gui-old-cli"
title = "Name a CLI too old for the GUI, and the copy that ran"
bucket = "now"
rank = 6
filed = 2026-12-02
milestone = ["gui-edit"]
depends_on = ["gui-read-interface"]
+++

When the CLI the GUI runs is older than 3.0.0, the window shows only that it "didn't answer with JSON schema 1", with the raw output under it. The cause stays hidden: a global `roadmap` 3.0.0 hands off to the copy a repo pins, so in a repo that pins 2.0.1 the GUI gets 2.0.1's usage error (`invalid choice: 'export'`). On 2026-12-02 this happened twice: in cv-skill, which pinned 2.0.1, and through a stray `~/package.json` that `npx --no -- roadmap`, the GUI's fallback, found above the repo. Neither the banner nor the raw output names the copy that ran or its version, so it took a debugging session to find. The banner is also out of date: it says `roadmap export` arrived in 2.3.0, a version that shipped as 3.0.0.

Done when:
- with no JSON to read, the GUI runs `--version` on the same CLI, and when that prints a version below 3.0.0 the banner names it and what to do. For example: "This repo runs roadmap 2.0.1; the GUI needs 3.0.0 or later. Bump the pin: npm install -D simple-agentic-roadmap-skill@3".
- the banner says how the CLI was found (`--cli`, `ROADMAP_CLI`, `roadmap` on PATH or `npx --no -- roadmap`), and that a global `roadmap` runs the copy the repo pins.
- no message says 2.3.0.
- a test covers each case with a fake CLI.

[handoff-override](handoff-override.md) makes the CLI itself say when it hands off. This item is the GUI's side and doesn't wait for it.
