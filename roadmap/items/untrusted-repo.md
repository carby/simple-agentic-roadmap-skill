+++
id = "untrusted-repo"
title = "Ask before the GUI runs anything a repo brings"
bucket = "now"
rank = 7
filed = 2026-12-29
depends_on = ["action-single-file", "handoff-override", "browse-closes-dialog"]
updated = 2026-12-29

[refs]
files = ["cli/src/handoff.ts", "cli/bin/roadmap.js", "gui/src/cli.rs", "gui/src/app.rs", "gui/src/main.rs", "cli/src/git.ts", "cli/src/json.ts", "cli/docs/json.md", "cli/docs/install.md", "gui/README.md", "gui/Cargo.toml"]
+++

Opening a repo in the GUI can run code from that repo. People don't expect that from a program that opens a folder to show what is in it, least of all through Open folder….

There are two ways it happens:
- **The repo's own copy of the CLI.** The GUI runs the `roadmap` on PATH, which hands off to the copy that package.json pins and node_modules holds. With no `roadmap` on PATH it runs `npx --no -- roadmap`, which can run more than that copy: npx looks in several places, and settings in the repo can make it run other commands. Most clones have no node_modules, but a repo can commit one.
- **The repo's own git settings.** `export` asks git for the branch and for changed files. 3.1.1 closed this for clones, where git's settings never come along. A repo unpacked from an archive brings its own `.git/config`, which can still name commands to run.

Running the pinned copy is on purpose, and documented: it keeps everyone in a repo on the same version. VS Code, which also opens folders, asks whether you trust a folder, and until then shows it with everything that could run switched off.

The GUI should ask before it runs anything of the repo's for the first time, and say what would run. It offers to:
- **run the repo's copy**, as today.
- **show the roadmap with the installed `roadmap`**, without the hand-off, and without asking git anything. `export` may already answer `"git": null`; the branch and the dates of the last commits are then missing. This is offered only when a `roadmap` is installed outside the repo that the GUI can work with. The window names both versions when they differ, and editing is off, since another version may write files that the pinned one rejects.
- **open nothing.**

To settle in the design:
- **First: whether the GUI has to run the repo's copy at all.** It could run a genuine copy of the version that the repo pins, fetched and checked, as [action-single-file](../archive/action-single-file.md) does for the Action. The pin then says which version, and never what code. That leaves less to ask about: git, a repo that pins a fork, and a computer without network access. It means that the GUI downloads files and keeps them, which it doesn't do today.
- **Remembering the answer.** Asking once per repo means keeping a list of trusted repos in the person's own settings, never in the repo. The GUI keeps nothing between runs today, by decision, so this needs an entry in [decisions.md](../decisions.md) that makes the exception: a list of trusted folders is not roadmap state. The alternative is to ask at every start.
- **What is trusted**: the folder, or that folder with that copy, so that a changed copy asks again. Suggested: the folder, as in VS Code, since every `git pull` may change what is in it.
- **How the GUI finds out** that something of the repo's would run, without running it. The npx fallback looks in so many places that it may be simpler to always ask before using it.
- **The command line**: whether `roadmap` in a terminal stays as it is. Suggested: yes, as with other tools that use a repo's own copy, with a line in docs/install.md that says so.

The GUI tells the CLI to skip the hand-off and git in the way that [handoff-override](../archive/handoff-override.md) adds, so that item comes first.

`--cli` and `ROADMAP_CLI` choose the program, but don't make it safe: it can still hand off to the repo's copy, be npx, or be a path inside the opened repo. The same question applies.

[browse-closes-dialog](../archive/browse-closes-dialog.md) changes the same Open folder… flow and comes first too.

Done when:
- nothing from a repo runs in the GUI before the person has said yes to it: at start, through Open folder…, on a reload and before an edit.
- each answer works, and the window says which CLI is in use, and that a repo isn't trusted.
- a repo where nothing of its own would run opens with no question.
- the npx fallback, `--cli`, `ROADMAP_CLI` and a repo's own `.git/config` are covered.
- the installed CLI picks up no program from the repo. On Windows the current folder can come before PATH, for `node` as well as for `roadmap` and `npx`.
- gui/README.md and docs/install.md say what runs when a repo is opened. If the list of trusted folders is kept, the GUI's README and gui/Cargo.toml no longer say that it keeps nothing.

## Test plan

- [ ] a repo with a planted copy that writes a file: opening it writes nothing before a yes (automated)
- [ ] the same through npx, with no `roadmap` on PATH, for every place and setting it reads (automated)
- [ ] the same through a planted `.git/config`, with the installed CLI and with `--cli` (automated)
- [ ] `--cli` and `ROADMAP_CLI` naming the installed `roadmap`, npx and a relative path (automated)
- [ ] a copy that appears after the repo was opened, on a reload and before an edit (automated)
- [ ] each answer: run the copy, use the installed CLI, open nothing (automated)
- [ ] the installed CLI isn't offered when there is none, or when it is too old for the GUI (automated)
- [ ] a repo with no copy of its own, and one that pins a version but has no node_modules, open with no question (automated)
- [ ] a copy that changed after a yes is handled as the design says (automated)
- [ ] programs named `roadmap`, `npx` and `node` planted in the repo on Windows (automated, on the Windows runner)
- [ ] the question can be answered with the keyboard and is read by a screen reader (by hand)
