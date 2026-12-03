+++
id = "gui-old-cli"
title = "Name a CLI too old for the GUI, and the copy that ran"
filed = 2026-12-02
milestone = ["gui-edit"]
depends_on = ["gui-read-interface"]
closed = 2026-12-03
outcome = "shipped"
shipped_as = "#56"
reason = "as-planned"
+++

When the CLI the GUI runs is older than 3.0.0, the window shows only that it "didn't answer with JSON schema 1", with the raw output under it. The cause stays hidden: a global `roadmap` 3.0.0 hands off to the copy a repo pins, so in a repo that pins 2.0.1 the GUI gets 2.0.1's usage error (`invalid choice: 'export'`). On 2026-12-02 this happened twice: in cv-skill, which pinned 2.0.1, and through a stray `~/package.json` that `npx --no -- roadmap`, the GUI's fallback, found above the repo. Neither the banner nor the raw output names the copy that ran or its version, so it took a debugging session to find. The banner is also out of date: it says `roadmap export` arrived in 2.3.0, a version that shipped as 3.0.0.

Done when:
- with no JSON to read, the GUI runs `--version` on the same CLI, and when that prints a version below 3.0.0 the banner names it and what to do. For example: "This repo runs roadmap 2.0.1; the GUI needs 3.0.0 or later. Bump the pin: npm install -D simple-agentic-roadmap-skill@3".
- the banner says how the CLI was found (`--cli`, `ROADMAP_CLI`, `roadmap` on PATH or `npx --no -- roadmap`), and that a global `roadmap` runs the copy the repo pins.
- no message says 2.3.0.
- a test covers each case with a fake CLI.

[handoff-override](../items/handoff-override.md) makes the CLI itself say when it hands off. This item is the GUI's side and doesn't wait for it.

**2026-12-03: shipped in #56, as planned.** When export gets no JSON, the GUI runs --version on the same CLI from the same folder; below 3.0.0 the banner names the version, how the CLI was found and the fix. Only a 'roadmap X.Y.Z' line on stdout of a clean exit counts as a version, since npx without the package prints npm errors naming another roadmap's version. 'This repo runs' is said only for roadmap on PATH: for --cli, ROADMAP_CLI and npx the banner names those instead, as the copy that ran may not be the repo's. A load without JSON drops check's own non-answer so the status bar can't contradict the banner. Tested with fake CLIs for each source; not hand-tested in the window.
