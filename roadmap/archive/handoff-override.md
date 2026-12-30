+++
id = "handoff-override"
title = "Say when a global roadmap hands off to the pinned copy, and allow skipping it and git"
filed = 2026-11-24
updated = 2026-12-29
closed = 2026-12-30
outcome = "shipped"
shipped_as = "#81"
reason = "as-planned"
+++

Raised as [#34](https://github.com/carby/simple-agentic-roadmap-skill/issues/34). A globally installed `roadmap` silently re-runs itself as the copy the repo's package.json pins (`bin/roadmap.js`, `src/handoff.ts`). That keeps everyone in the repo on the version its lockfile names. But the person running it can't tell which copy ran, and has no supported way to run their global one instead, for example to try a newer release against the repo before bumping the pin. An internal `ROADMAP_NO_HANDOFF` variable already skips the handoff, but it exists to stop a handed-off run from handing off again, and it isn't documented.

The GUI needs the same, to show a repo that the person doesn't trust yet ([untrusted-repo](../items/untrusted-repo.md)). For that, skipping the hand-off isn't enough: `export` also asks git for the branch, the changed files and the dates of the last commits, and git follows the repo's own settings. So there has to be a way to run `export` without git too. Its answer can already be `"git": null`.

Done when:
- a handoff prints one line on stderr naming the copy and version it hands off to. It goes on stderr so it never mixes with `list --json` and other output a script reads.
- there is a documented way to skip the handoff, either a flag or that variable, made public. docs/install.md says what it does, and that `check` may then disagree with CI, which runs the pinned version.
- there is a documented way to run `export` without starting git. `git` and each item's `committed` are then null, and docs/json.md says so.
- both work together, and a program can tell from the CLI's version whether it has them.

**2026-12-30: shipped in #81, as planned.** The hand-off is skipped with a variable, `ROADMAP_NO_HANDOFF=1`, and git with a flag, `export --no-git`. Every release that hands off already honours the variable, while an older global CLI would hand off before it read a new flag. A CLI without `--no-git` refuses it and starts no git, where an unknown variable would be ignored. The variable does nothing for `npx --no -- roadmap`, which starts the repo's copy itself. 3.4.0 is the first release with both.
