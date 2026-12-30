---
tags: [roadmap-skill, scripting]
aliases: [JSON, export, Scripting]
---

# JSON output

`roadmap export` prints the whole roadmap as one JSON document. It is built
for a GUI, and scripts and agents can use it too. `roadmap list --json`
prints the open items in the same kind of document, `roadmap check --json`
every problem, and the write commands (`new`, `move`, `split`, `close`,
`decide`) with `--json` what they changed, or why they refused. Read and
edit the roadmap through these documents rather than by parsing the
Markdown: the files' layout belongs to the CLI, but the documents carry a
schema number.

```bash
roadmap export > snapshot.json
roadmap list --json --bucket now
roadmap move cache-tokens --above split-app --dry-run --json
roadmap check --json
```

## The contract

With `--json`, and always with `export`:

1. stdout holds exactly one JSON document, whether the command succeeds,
   fails on a bad argument, or finds no roadmap. Every document carries
   `schema`, `ok` and `warnings`. A failure also carries `rule` and
   `message`.
2. `--json` is spotted before the other arguments are parsed, so a bad
   argument still gets a JSON answer.
3. Warnings that would otherwise go to stderr, such as roadmap.toml pinning
   another release, go into `warnings`.
4. The exit code agrees with `ok`: 0 when it is true, and non-zero otherwise.
5. It never prompts.
6. stderr is only for a crash, which prints a stack trace there, next to a
   `crash` document on stdout. The exception is the line a global
   `roadmap` writes when it [hands off](install.md#the-hand-off) to the
   repo's copy. So don't merge stderr into stdout, or take any stderr as a
   failure.

`--help` and `--version` are the exception to all of this: they print text,
as they do without `--json`.

## Failures

| `rule` | Exit | When |
|---|---|---|
| `usage` | 2 | A bad argument, an option the command doesn't take (`index --json`), or a command that can't run as asked |
| `refused` | 2 | A write command whose result would break the roadmap. See [Refusals](#refusals) |
| `check` | 1 | `check --json` found problems. See [`check --json`](#check---json) |
| `config` | 2 | roadmap.toml doesn't parse, or declares something wrong |
| `no-roadmap` | 2 | `--dir` (default `roadmap`) is not a directory with an `items/` folder |
| `frontmatter` | 1 | `list --json` only: a file that won't parse. `problems` lists each one as `{path, id, rule, message, line, ids}`, with `path` as the command was given it |
| `crash` | 1 | A bug in the CLI. The stack trace is on stderr |

These are not `check`'s [rule tags](rule-tags.md), which each problem
carries in its own `rule`.

## Paths

`export`, `check --json` and the write commands give paths relative to the
roadmap directory (`items/a.md`), so they match each other. `list --json`,
older, gives them relative to where you ran the command
(`roadmap/items/a.md`), and so does the text a write command prints, which
its document keeps in `lines`.

## `export`

```json
{
  "schema": 1,
  "ok": true,
  "warnings": [],
  "version": "2.2.0",
  "dir": "/home/me/src/app/roadmap",
  "git": { "branch": "main", "clean": true },
  "milestones": [
    { "id": "beta", "title": "Public beta", "date": "2026-12-01", "reached": null,
      "due": ["cache-tokens"], "waiting": ["split-app"] }
  ],
  "items": [
    { "id": "cache-tokens", "path": "items/cache-tokens.md", "archived": false,
      "frontmatter": { "id": "cache-tokens", "title": "Cache auth tokens", "bucket": "now", "rank": 1,
                       "filed": "2026-08-01", "milestone": ["beta"] },
      "body": "\nLogins are slow.\n",
      "committed": "2026-08-02",
      "depends_on": [], "due": ["beta"], "dependents": ["split-app"],
      "state": "ready", "waits_on": { "items": [], "milestones": [] } }
  ],
  "archived": [],
  "unreadable": []
}
```

The top level:

- `version`: the CLI's release.
- `dir`: the roadmap directory, as an absolute path. Item `path`s are
  relative to it.
- `git`: `branch` (null on a detached HEAD) and `clean` (whether the whole
  working tree has no changes, untracked files included). It is null outside
  a git repository, and with [`--no-git`](#a-repo-you-dont-trust).
- `milestones`: those roadmap.toml declares, by date, then id. Each has
  `date` and `reached` (null until someone marks it met), plus:
  - `due`: the items due for it, open and archived.
  - `waiting`: the items whose `depends_on` names it.
- `items`: the open items, in queue order (bucket, then rank). An item whose
  bucket or rank is invalid comes last.
- `archived`: the closed items, newest first, as done.md lists them.
- `unreadable`: files that won't parse, as `{path, message}`. They are left
  out of `items` and `archived`, and each gets a warning. One broken file
  doesn't fail the export.

Each item, open or archived:

- `frontmatter`: exactly as the file has it. Dates are `YYYY-MM-DD` strings.
  A non-finite float such as `nan` is written as the string TOML spells it.
- `frontmatter_raw`: the frontmatter's TOML exactly as written, between the
  fences: without the `+++` lines and without the newline before the closing
  one.
- `body`: the prose after the closing `+++`, untrimmed.
- `committed`: the author date of the last commit that changed the file. It
  is null when git doesn't track the file, outside git, and with `--no-git`.
- `depends_on` and `due`: the item's dependencies and the milestones it is
  due for, always as lists. They are empty when the frontmatter field is
  missing or malformed. An archived item's older `milestone = "beta"` comes
  out as `["beta"]`.
- `dependents`: the items, open and archived, whose `depends_on` names this
  one.

Each archived item also has:

- `reason`: why it closed, as `close --reason` takes it: `completed`,
  `as-planned` or `changed` for shipped, `rejected`, `not-worth-it`,
  `superseded` or `obsolete` for declined. An entry that names none has its
  outcome's default (`completed`, `rejected`), so readers never need a
  fallback of their own. It is null when the frontmatter's `outcome` or
  `reason` is invalid, which `check` reports. New reasons may be added under
  schema 1, so a reader should keep a fallback for a value it doesn't know.

Each open item also has:

- `state`: `ready`, `waiting`, `later`, or null for an invalid bucket. An
  item is ready when it isn't in Later and waits on no open item and no
  unreached milestone.
- `waits_on`: what holds a waiting item. `items` are its open dependencies,
  and `milestones` are the milestones it depends on that nobody has marked
  reached.

## A repo you don't trust

A global `roadmap` runs the copy the repo's package.json pins, and `export`
asks git, which follows the repo's own settings. To read a repo without
either, use both of these:

```bash
ROADMAP_NO_HANDOFF=1 roadmap --version          # 3.4.0 or later?
ROADMAP_NO_HANDOFF=1 roadmap export --no-git
```

- `ROADMAP_NO_HANDOFF` skips the [hand-off](install.md#the-hand-off). Any
  non-empty value does.
- `export --no-git` starts no git. `git` and every item's `committed` are
  null, and all else is the same, under the same schema. Only `export` takes
  it.

With both, an installed `roadmap`, started directly, starts neither the
repo's copy nor git. `npx --no -- roadmap` starts the repo's copy itself, so
the variable does nothing there. `--no-git` without the variable still hands
off.

A program should check the version first, with the variable set. That prints
the global CLI's own version and starts neither the repo's copy nor git.
3.4.0 and later have `--no-git`. An older CLI starts no git when given it:
3.0.0 to 3.3.0 answer with a JSON `usage` failure, and 2.x releases, which
have no `export`, print usage text on stderr, nothing on stdout, and exit 2.

## `list --json`

```json
{ "schema": 1, "ok": true, "warnings": [],
  "items": [ { "path": "roadmap/items/cache-tokens.md", "id": "cache-tokens", "...": "..." } ] }
```

`items` holds the open items in queue order, filtered by `--bucket`. Each one
is its frontmatter plus `path`, which is relative to where you ran the
command. Before 3.0.0, `list --json` printed the bare array that is now
`items`.

## Write commands

`new`, `move`, `split`, `close` and `decide` take `--json`:

```json
{ "schema": 1, "ok": true, "warnings": [], "command": "move", "id": "a", "dry_run": false,
  "lines": ["Moved roadmap/items/a.md to 'now' at rank 2.", "Shifted b down a rank, below it."],
  "changes": [
    { "id": "a", "change": "moved", "path": "items/a.md",
      "before": { "bucket": "next", "rank": 4 }, "after": { "bucket": "now", "rank": 2 }, "unblocked": false },
    { "id": "b", "change": "shifted", "path": "items/b.md",
      "before": { "bucket": "now", "rank": 2 }, "after": { "bucket": "now", "rank": 3 } }
  ],
  "written": ["items/a.md", "items/b.md", "README.md"],
  "removed": [] }
```

- `command`, and `id`: the item the command was about, which for `new` and
  `split` is the new one. It is null for `decide`.
- `lines`: what the command prints without `--json`, word for word.
- `changes`: every item the command changed. Each has `id`, `change`,
  `path`, `before` and `after`, where a place is `{bucket, rank}` or null:

| `change` | From | `before` | `after` | Also |
|---|---|---|---|---|
| `created` | `new`, `split` | null | its place | `placeholder`: whether the body is still the placeholder `check` rejects |
| `moved` | `move` | its place | its place | `unblocked`: true when it left Later and lost `blocked_on` |
| `shifted` | `move`, `split` | its place | its place | |
| `closed` | `close` | its place | null | `outcome`, `reason`, `shipped_as` (null without `--as`), `superseded_by` and `continued_in` (null when unused), `paragraph` (the closing paragraph appended to the item, so `--dry-run` previews it; null for an `--outcome` close without `--note`, which appends none), `date`. `path` is the archive file |
| `decided` | `decide` | null | null | `date`, `title`. `id` is null, and `path` is `decisions.md` |

- `written`: every file written, once each: item files, the files whose
  links `close` rewrote, `decisions.md`, and the generated README.md and
  done.md.
- `removed`: the open item file `close` removed.

`close` without `--as` also puts its note about it in `warnings`.

### `--dry-run`

The same five commands take `--dry-run`: every check runs, the command
reports the change or the refusal, and nothing is written. The document is
the one the real run would give, with `dry_run: true`, except that
`written` leaves out README.md and done.md, which are only regenerated
from what is on disk. Without `--json`, the text ends with `Dry run:
nothing was written.`

A GUI can ask whether an edit is allowed before offering it: `move x
--above y --dry-run --json` is `ok` exactly when the move would be.

### Refusals

A write command refuses an edit whose result would break the roadmap,
and writes nothing:

```json
{ "schema": 1, "ok": false, "warnings": [], "rule": "refused", "command": "move", "id": "a",
  "message": "moving a would break the roadmap",
  "problems": [
    { "path": "items/b.md", "id": "b", "rule": "depends", "line": null,
      "message": "depends on 'a' ('next', rank 4), which must come first: in an earlier bucket, or higher in 'now'",
      "ids": ["a"] }
  ] }
```

`problems` are the problems the edit would add, shaped as `check --json`'s
are. The item that blocks the edit is in each problem's `id` or `ids`:
take those, less the `id` of the edited item. Above, moving `a` is blocked
by `b`. Moving `b` above `a` would give the same problem, blocked by `a`.

Other mistakes, such as no such item, an id already taken or a bad flag,
are `usage` failures.

A CLI before 3.1.0 doesn't know `--json` on these commands, so it answers
with a JSON `usage` failure and writes nothing.

## `check --json`

```json
{ "schema": 1, "ok": false, "warnings": [], "rule": "check", "message": "2 roadmap problem(s)",
  "open": 7, "archived": 12,
  "problems": [
    { "path": "items/f.md", "id": "f", "rule": "links", "line": 9,
      "message": "links to 'nope.md', which does not exist", "ids": [] },
    { "path": "README.md", "id": null, "rule": "generated", "line": null,
      "message": "…", "ids": [] }
  ] }
```

With no problems, `ok` is true, `problems` is empty, and there is no `rule`
or `message`. The exit code is 1 with problems, as without `--json`, and
`--base` works the same.

Each problem:

- `path`: the file it sits on.
- `id`: the item that file holds (its file name, for a file in `items/` or
  `archive/`), or null for README.md, done.md, decisions.md and
  roadmap.toml. Match problems to items by `path`; `id` is a convenience.
  A problem with a null `id`, or on a file that is no longer there (such as
  an archive entry deleted against `--base`), belongs to no item.
- `rule`: the [rule tag](rule-tags.md).
- `line`: the line in the file, or null.
- `ids`: the other items and milestones the message names. An item and a
  milestone can't share an id, so one list is enough.

## The schema number

`schema` moves when a field is removed or renamed, or its type changes.
Adding a field keeps it, so a reader should ignore fields it doesn't know,
and refuse a `schema` it doesn't know. A program that needs `export` should
also expect an older CLI without it. A global `roadmap` hands off to the
version the repo pins, and that version may predate `export`: it then fails
with a usage error and no JSON on stdout.
