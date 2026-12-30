---
name: roadmap
description: Keep a Now/Next/Later project roadmap as one Markdown file per item, with closed items archived and indexed in done.md, and every rule checked in CI. Use when the user asks what to work on next or what has gone stale, wants to file, reprioritise or close a roadmap item, records a decision that cuts across items, asks what has to land before a milestone or release (e.g. "what's left for beta?"), links items to OpenSpec specs or changes, proposes a cleanup or refactor (check done.md and decisions.md first: it may already have been declined or ruled out), or wants to set up a roadmap in a repo.
license: MIT
metadata:
  author: Tommy Derngren <tommy.derngren@hiq.se>
---

# Roadmap

A simple roadmap, built **KISS style**: Markdown files in three buckets, with
`depends_on` to say which items must come first, and milestones (named dates
in `roadmap.toml`) that items are due for or wait on. Don't add structure the
roadmap doesn't have, such as epics, estimates or schedules. If one of those seems necessary,
file it as a roadmap item instead of improvising it in the files.

## When invoked as `/roadmap [arguments]`

| Arguments | Do |
|---|---|
| none | Read `roadmap/README.md` and run `review`. Summarise Now, Next and Later in a few lines, mention what `review` found, and suggest what to pick up. |
| `init` | Set up a roadmap (see Workflows). |
| `new <description>` | Choose an id and title. **Suggest a bucket, give the reason in one line, and wait for the user to confirm or change it.** Then run `new`, write the prose (what is wrong, why it matters, what done looks like), and run `check`. |
| `move <id> <bucket>` | Run `move`. For `later`, ask what decision it is blocked on. |
| `move <id> <rank>` or `move <id> above <other>` | Run `move --rank` or `move --above`. |
| `split <id>` | Agree the new part's id and title with the user. Run `split`, write the new item's prose, narrow the original's prose to the part it keeps, then run `check`. |
| `close <id> [reason]` | Agree with the user which reason it closed for (see Workflows), whether part of it continues in another open item (`--rest`), and what the reason needs. Pass the reasoning as `--note`, even with the defaults: `close` appends it to the prose with the date and outcome, and after that the entry is append-only. Then run `check`. |
| `decide <decision>` | Draft a one-line title and the reasoning (why, and what it rules out), and confirm them with the user. Then run `decide` and `check`. A decision about a single item goes in that item's prose instead. |
| `review` | Run `review` and report what it found. Suggest a fix for each (a `move`, a new milestone date, marking a milestone `reached`, a `close`), but make none unasked. |
| `check` | Run `check`. Fix what can be fixed (run `index` for `[generated]`), and report the rest. |
| anything else | Treat it as a question. Answer from the roadmap, searching `done.md` and `decisions.md` first. |

## Layout

A roadmap directory (default `roadmap/`) holds:

- `items/<id>.md`: one open item per file. TOML frontmatter between `+++`
  fences, then the prose argument.
- `archive/<id>.md`: closed items (shipped or declined). Same format, and
  **append-only**.
- `README.md`: conventions plus a **generated** index of the open items.
- `done.md`: a **generated** one-line-per-item index of the archive, newest first.
- `decisions.md`: dated decisions that belong to no single item, oldest first.
  Written by `decide`. Its entries are **append-only** like the archive; the
  intro above them is not.
- `roadmap.toml`: optional; declares extra ref kinds (e.g. openspec specs),
  milestones, and the `version` a repo without a package.json pin runs.

All commands go through the `roadmap` CLI from the npm package
`simple-agentic-roadmap-skill`. Run them from the repo root, and pass `--dir`
if the roadmap is somewhere other than `roadmap/`. Before the first command in
a session, find out how this repo runs it:

1. Run `roadmap --version`. If it prints `roadmap <x.y.z>`, the CLI is
   installed globally: run commands as `roadmap ...`, as written below. A
   global CLI hands off to the repo's own copy when package.json pins one, so
   it always runs the version the repo pins. It then says so in one line on
   stderr, `roadmap: handing off to ...`, which is normal. Don't set
   `ROADMAP_NO_HANDOFF` to skip it unless the user asks.
2. Otherwise run `npx --no -- roadmap --version`. If that works, the repo pins
   the package as a dev dependency: run every command below as
   `npx --no -- roadmap ...` instead. The `--no --` matters: an unrelated
   package called `roadmap` is on npm, and without it npx in a non-interactive
   shell installs and runs that one when this package is missing.
3. If neither works, the CLI isn't installed. Tell the user to run
   `npm install -g simple-agentic-roadmap-skill`, or `npm install` if the
   repo's package.json already lists it.

If the roadmap is only readable, e.g. synced into a Claude app Project, answer
from it as usual. For a change, copy `roadmap/` into your working directory
and run the CLI bundled with this skill there, as
`node <skill>/scripts/roadmap.mjs <command>`, where `<skill>` is the directory
this SKILL.md was loaded from. Then give the user the changed files to commit,
since you can't write to their repo.

This SKILL.md's frontmatter names the release it was installed from
(`metadata.version`). Compare it with the version that `roadmap --version`
printed, and with the `version` that roadmap.toml pins, if it has one:

- **Skill older than the CLI:** someone upgraded the CLI without refreshing
  the skill, so you are following older rules than `check` enforces. Offer to
  run `roadmap update`, which copies the CLI's skill into every tool directory
  that has one and moves roadmap.toml's pin. Don't run it unasked.
- **Skill newer than the CLI:** the skill came from somewhere else. Tell the
  user, and follow the CLI's rules: rely on `check`, and ask before any change
  the newer rules might get wrong.
- **CLI other than roadmap.toml's pin:** every command warns about it. Tell
  the user: CI runs the pinned version, so `check` here may disagree with it.
  Installing that version, or `roadmap update` to move the pin, fixes it.

## Before proposing work

Search done.md and decisions.md first. Then open only the matching
`archive/<id>.md`. Don't read the whole archive.

```bash
grep -i "<keyword>" roadmap/done.md roadmap/decisions.md
```

If a matching entry says **declined**, or a decision rules the idea out, don't
propose the same thing again without new evidence. Explain what has changed
since then. If the user wants it filed, file it with `--supersedes
<declined-id>`, and say in its prose what changed. The index and done.md then
link the two attempts.

## Workflows

| Want to | Run |
|---|---|
| Set up a roadmap in a repo | `npm install -g simple-agentic-roadmap-skill` (or `npm install -D` in a Node repo whose lockfile should pin it), then `roadmap init [--tools claude,agents]`. It writes `roadmap/`, pins the version in roadmap.toml when package.json doesn't, and installs the skill into each tool's skills directory, which should be gitignored. For CI setup, point the user at this skill's README. |
| File an item | `roadmap new <id> --title "..." --bucket now [--gate "..."] [--depends-on <id>] [--milestone <id>] [--supersedes <declined-id>] [--ref files:path]`, then replace the placeholder body with the argument. `--depends-on` and `--milestone` repeat: an item can be due for several milestones |
| File an undecided item | `roadmap new <id> --title "..." --bucket later --blocked-on "the open question"` |
| Reprioritise an item | `roadmap move <id> --bucket next` (add `--blocked-on "..."` for `later`). It lands just above the items there that depend on it, shifting them down, or else at the bottom. To place it elsewhere, or to re-rank it within its bucket, add `--rank <n>` or `--above <other-id>` (which also takes the other item's bucket); the items it passes shift a rank. It refuses a move that would put an item ahead of its dependencies. A move to another bucket sets `updated`. |
| Close shipped work | `roadmap close <id> --reason completed\|as-planned\|changed --as <pr-or-change> --note "..."`, **in the same branch as the code**, so it moves to done.md when that merges. Always pass `--as`: the archive is append-only, so it can't be added later. `changed` (it shipped, but differently) needs the note |
| Close declined work | `roadmap close <id> --reason rejected\|not-worth-it\|obsolete --note "why"`, or `--reason superseded --by <id>` when another item does it now. Every declined reason should carry a note saying why |
| Hand the rest of an item on | add `--rest <open-id>` to any close: that item carries on what this one didn't cover |
| Record a decision that belongs to no single item | `roadmap decide --title "..." --body "why, and what it rules out"`. A decision about one item goes in that item's prose. To reverse a decision, record a new one that says so. |
| Regenerate the indexes after a hand edit | `roadmap index` |
| Resolve a merge of two roadmap branches | For a conflict in a generated block, take either side and run `index`. For `[rank]` (both branches filed into the same bucket), run `index --renumber`. A `merge-driver` can take the generated blocks automatically; see references/conventions.md. |
| Split an item that turned out to be two pieces of work | `roadmap split <id> <new-id> --title "..." [--body "..."]`. The new item copies the bucket, gate, blocked_on, depends_on, milestone and refs, and lands directly below the original. The original keeps one part, so narrow its prose. |
| Read the queue without README.md, or script against it | `roadmap list [--bucket now] [--json]`. `--json` prints one document, `{schema, ok, warnings, items}` |
| Read the whole roadmap at once: open and archived items with their prose, milestones, edges both ways, readiness, git dates | `roadmap export`, one JSON document. Its fields are documented in docs/json.md in the CLI's repository |
| Script an edit, or see whether one would be refused | `new`, `move`, `split`, `close` and `decide` take `--dry-run` (check and report, write nothing) and `--json` (one document: what changed, or why it was refused). `check --json` lists every problem. See docs/json.md |
| Verify | `roadmap check` |
| Mark a milestone met, once the user says it is | Add `reached = <date>` to it in roadmap.toml, e.g. `beta = { title = "Public beta", date = 2026-12-01, reached = 2026-12-03 }`, then run `index` and `check`. It is now satisfied, like a shipped item. **Leave it in the `depends_on` of the items that wait on it**: that is history, never something to clean up. |
| Spot upkeep: passed milestones, stale Now/Next items | `roadmap review [--days 60]`. It uses today's date and git history, so it is never for CI, and it always exits 0. |
| Refresh the skill after a CLI upgrade, once the user says yes | `roadmap update`. It copies the CLI's skill into every tool directory that already has one, moves roadmap.toml's `version` pin to the CLI's release, migrates text an older template wrote into `roadmap/`, regenerates the index if the new version renders it differently, and runs `check`. `--dry-run` shows all of that without writing. Fix or report what the new rules reject. |

**Always finish a roadmap edit with `roadmap check`,** and fix
every problem it reports. Each problem ends with a rule tag in brackets, such
as `[bucket]`. references/conventions.md explains every tag.

Editing prose is a plain file edit. Run `index` and `check` afterwards.

## Hard rules

0. **The human is the product owner.** Never file, move or close an item,
   mark a milestone reached, or record a decision, on your own initiative. If you spot something worth tracking, **pitch it**:
   - a title,
   - a few lines on what is wrong and why it matters,
   - a suggested bucket.

   Then wait for a yes. Only a yes lets you run `new`, `move`, `close` or
   `decide`. An explicit request (`/roadmap new ...`, "close this") counts as
   that yes for the item or decision it names, and nothing else.
1. **Never hand-edit the generated blocks** in README.md or done.md. Edit the
   item files and run `index`.
2. **The human decides the bucket.** Suggest one, ask, and then file it.
   Suggest in dependency order. An item goes no earlier than what it depends
   on: if its dependencies are in `now`, suggest `next`, and record them with
   `--depends-on`. An unmade decision means `later`, with `blocked_on` naming
   that decision; an item waiting on a `later` item's decision may rely on its
   `depends_on` instead. An item that waits on a milestone (`--depends-on
   <milestone>`) goes after every item due for it; if the milestone is still
   ahead, that usually means Next rather than Now, but the human decides. The
   bucket reflects priority and blockers, not size.
3. **`now` is the top priority, not "in progress".** Think of it as the
   planned sprint. Don't record who is working on what or when work started:
   that is a commit per status change. The item stays put until its work
   merges.
4. **Scaffolding is not closing.** Writing a design doc or spec for an item
   leaves the item open. Instead, edit the item in place:
   - split it (`split`),
   - restate its `gate` as what the work still has to clear,
   - record what the analysis corrected.
5. **Close only when the work is implemented or declined.** Close shipped work
   in the same branch as the code, not in a separate commit. The prose of a
   declined item should say *why*, with measurements if there were any. That
   reasoning is the reason the archive exists.
6. **Never edit an archived entry or a logged decision.** The only exception
   is to add new lines: a dated annotation such as `**2026-10-01:** this claim
   was falsified by ...`, or a new decision. `check --base` fails on any
   changed or removed line.
7. **Fix roadmap mistakes forward.** Never `reset`, `amend` or rebase to tidy
   a roadmap commit, because other agents may be committing to the same files.
   Commit the correction on top.
8. **Ids are never reused**, including ids of closed items.

See [references/conventions.md](references/conventions.md) for the
frontmatter schema, the rule tags and the reasoning behind each rule.
