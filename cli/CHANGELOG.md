# Changelog

Each release has a fixed `vX.Y.Z` tag, and is published to npm as
`simple-agentic-roadmap-skill` with the same version. Your lockfile pins it
(see [Install](docs/install.md)), so read this before bumping it. **Upgrade
notes** say what you have to do after `update`. Where a release changes the
rules `check` enforces, it says so there, because a stricter rule can turn a
passing `check` red.

## 3.4.0 — 2026-12-30

- A global `roadmap` that [hands off](docs/install.md#the-hand-off) to the
  repo's pinned copy now says so, in one line on stderr.
- `ROADMAP_NO_HANDOFF=1` is now a documented way to skip the hand-off.
- `export --no-git` prints the roadmap without starting git. See
  [JSON output](docs/json.md#a-repo-you-dont-trust).

### Upgrade notes

A script that treats any output on stderr as a failure now fails where a
global `roadmap` hands off. Go by the exit code instead. This applies once the
global CLI is 3.4.0, whichever version the repo pins.

## 3.3.0 — 2026-12-30

- **The GitHub Action no longer uses npm.** It is a JavaScript action that runs
  the CLI's single file with Node, so npm's settings, packages and commands have
  no part in the run, and neither does `actions/setup-node`.
- Releases 2.0.0 to 3.2.0 are carried by the action and need no network. A
  newer release is downloaded from npm's registry, and runs only if its
  checksum and npm's signature match.
- A pull request can no longer add GitHub annotations or other workflow commands
  through what `check` prints.
- The npm package now carries the single file, `build/roadmap.mjs`.
- The CLI's commands and rules are unchanged.

### Upgrade notes

A repo on `@v3` gets this without changing anything. Check these:

- The `package` input takes a release of `simple-agentic-roadmap-skill`, a
  local tarball or a local `.mjs`. A git address, a GitHub `owner/repo`, a URL,
  a folder or another package's name is now refused. A tarball must hold
  `build/roadmap.mjs`, unless it is a released one.
- `node-version` does nothing. It is still accepted; remove it when you like.
- The action reads less of npm's settings than npm does: `npm_config_registry`
  and the user's npmrc (`registry`, `_authToken`, `_auth`, `cafile`). The
  global npmrc and `username` with `_password` aren't read. See
  [CI](docs/ci.md#a-private-npm-mirror).
- A mirror must pass on npm's signatures, or releases after 3.2.0 are refused.
- The runner must be able to run `node24` actions. Alpine containers on arm64
  aren't supported.
- On Windows, `base` with a pin below 3.1.1 is refused. Raise the pin.

## 3.2.0 — 2026-12-29

- **The index drops its Mermaid chart.** `roadmap/README.md` lists the open
  items as plain text only, opening straight at Now. The chart repeated the
  list as boxes, and keeping it drawable cost label escaping, ids that collide
  with Mermaid keywords, and a layout nobody controlled. The GUI shows the
  dependency chain both ways instead.
- Includes the security fixes of 3.1.1 and 3.1.2, below.

### Upgrade notes

- `check` still accepts a README with the old chart, so upgrading, or an
  action that moves to this release by itself, doesn't turn it red. The chart
  goes the next time the index is written, by `update`, `index` or a command
  that changes an item. Until then `check` doesn't compare the chart with the
  items, only the list.
- A README without the chart fails `[generated]` on an older CLI, which still
  expects it. Upgrade everyone, CI and the merge driver included, before you
  commit the regenerated README.

## 3.1.2 — 2026-12-29

- **Security fix: the GitHub Action could run code that the checked repo
  brought with it,** and still pass. It now installs the package in a folder of
  its own, outside the repo, and runs nothing that the repo brings.
- 3.1.1 said the action runs only an exact version from `package-lock.json`.
  It also accepts a range from `package.json`, and files in the repo could
  replace the package.
- A relative path in the action's `package` input still means a path in your
  repo. The action also works when its own path has a space or a symlink.
- The CLI is unchanged.

### Upgrade notes

- Run the action at `@v3` or `@v3.1.2`. A pin on 3.1.1 can stay; raise an
  older one, as 3.1.1 says below. `@v1` and `@v2` aren't fixed.
- With pnpm or yarn, the action now takes the newest release in your range,
  not the one installed in `node_modules`. Set `package:` to an exact version
  to hold it.
- On a self-hosted runner that is reused, delete the runner user's npm cache
  folder once you have upgraded: that doesn't remove what an earlier run left
  there, and `npm cache clean` isn't enough. `npm config get cache`, run outside
  any repo, says where it is.
- A private npm mirror set in the repo's `.npmrc` is no longer read by the
  action. Set it in the workflow; see [CI](docs/ci.md).

## 3.1.1 — 2026-12-29

- **Security fix: a cloned repo could run commands on your machine.** A repo
  made for it could carry its own git settings inside a folder such as
  `roadmap/`, and `export`, `review`, `check --base`, `init` or `update`
  would then run whatever commands it named, with your access. It could also
  make `check --base` pass a changed archive. git now runs only against the
  real repo, with most settings that can run commands turned off.
- **The GitHub Action** runs only an exact version from `package-lock.json`,
  and fails on anything else there, such as a `file:` path.

### Upgrade notes

- Upgrade. A repo that pins the package raises its pin, in `package.json` and
  the lockfile or in `roadmap.toml`; a pinned version doesn't move by itself.
- 2.x isn't fixed.
- Known limit: a repo unpacked from an archive, not cloned, brings its own
  `.git/config`, which can still run commands during `export` and
  `check --base`. Don't run commands in one you don't trust.

## 3.1.0 — 2026-12-02

- **`close` takes a reason.** `--reason` says why an item closed, from a
  fixed set that implies the outcome: `completed`, `as-planned` or `changed`
  for shipped work, `rejected`, `not-worth-it`, `superseded` (`--by <id>`) or
  `obsolete` for declined. `close` appends a dated paragraph saying so,
  followed by `--note`, which a reason needs where it can't speak for
  itself. `--rest <id>` names the open item that carries on what this one
  didn't cover. done.md says why each item closed, and `export` gives every
  archived item its `reason`. `close --json` returns the `paragraph`, so
  `--dry-run --json` previews it. See [Conventions](references/conventions.md#why-an-item-closed).
- **`[reason]`** checks an archived item's `reason`, `superseded_by` and
  `continued_in`.

- **The write commands answer in JSON.** `new`, `move`, `split`, `close`
  and `decide` take `--json`, and print one document saying what changed:
  each item created, moved, shifted, closed or decided, with its place
  before and after, and every file written or removed. A command refused
  because it would break the roadmap answers with `rule: "refused"` and
  each problem, its rule tag, the file it sits on and the items it names.
  See [JSON output](docs/json.md#write-commands).
- **`--dry-run`** on the same five commands runs every check and reports
  the change, or the refusal, without writing anything.
- **`check --json`** prints every problem with its rule tag, file, line,
  and the item it belongs to, if any.
- `list --json`'s `frontmatter` failure gives each problem's `id` and `ids`
  too.

Text output is unchanged.

### Upgrade notes

- `close --outcome shipped|declined` keeps working, with its default reason
  (`completed`, `rejected`), and writes what it wrote before. A bare
  `close <id>` is still an error.
- A non-default reason, `--rest`, writes `reason`, `superseded_by` or
  `continued_in`, which a CLI before this release rejects as unknown fields.
  Upgrade everyone, CI and the merge driver included, before using them.
- An item whose closing paragraph was written by hand before `close`, as
  SKILL.md used to ask, gets a second one if `close` is also given a reason
  or a note.

## 3.0.0 — 2026-12-02

**This is a major release, 3.0.0.** `check` is stricter about `milestone`,
and `list --json` prints a different shape, so it gets a new floating tag:
the action moves to `@v3`, and `@v2` stays on 2.2.0. Read the upgrade notes
below, then change `uses: carby/simple-agentic-roadmap-skill@v2` to `@v3`
when you upgrade.

- **`export`** prints the whole roadmap as one JSON document, for the GUI
  and for scripts. It holds the open items in queue order and the archived
  ones, each with its frontmatter (parsed, and as written) and prose. It also has the milestones,
  the dependencies both ways, each open item's readiness as the index's
  chart computes it, each file's last commit date, and git's branch and
  state. See [JSON output](docs/json.md).
- **Every `--json` keeps one contract**: stdout holds exactly one document,
  even on a bad argument, with `schema`, `ok` and `warnings`. A failure
  adds `rule` and `message`, and the exit code agrees with `ok`. The
  version-pin warning goes into `warnings` rather than stderr.
- **`list --json` prints `{schema, ok, warnings, items}`** instead of a bare
  array.
- **`list --dir` with no roadmap there fails** with exit 2. It used to print
  an empty roadmap and exit 0.
- **Upgrade notes:** a script that reads `list --json` now reads its `items`.

- **An item can be due for several milestones** — `milestone` is now a list,
  `milestone = ["beta", "v3"]`, and `new --milestone` is repeatable. The
  earliest one binds: the item comes before every item waiting on any of
  them, and can't wait on a milestone at or after the earliest. The index,
  the chart, `list` and done.md name every milestone, earliest first, and
  done.md counts the item under each. `review` lists it under each passed,
  unreached one.
- `update` rewrites `milestone = "beta"` into `milestone = ["beta"]` in open
  items, and updates the template's milestone lines in README.md and
  roadmap.toml. Archived items keep the string as history, and stay valid.
- **Rules:** `[schema]` rejects a string `milestone` on an open item, and an
  empty list. `[depends]` rejects a milestone named twice, and checks every
  milestone in the list for being declared and not reached. Releases before
  3.0.0 reject a list with `[schema]`: upgrade everyone, CI and the merge
  driver included, before running `update`.
- **Upgrade notes:** run `update`. Until you do, `check` fails on every open
  item that names a milestone.
- **A global `roadmap` no longer hands off to a copy above the repo** — the
  search for a package.json that pins the package now stops at the git root.
  Before, in a repo with no package.json at its root (a monorepo whose
  package.json sits in a subfolder), it kept walking up and could run a copy
  pinned in your home directory instead.
- This repo is now a monorepo: the CLI and the skill moved into `cli/`, and a
  GUI is in `gui/`, released on its own `gui-v` tags. Nothing changes for
  users: the package and the skill zip work as before, and
  `uses: carby/simple-agentic-roadmap-skill@v2` keeps running 2.x.

## 2.2.0 — 2026-11-14

- **Mark a milestone reached** — a milestone takes an optional `reached`
  date in roadmap.toml (`beta = { title = "Public beta", date = 2026-12-01,
  reached = 2026-12-03 }`), set by a person once it is met, the way an item
  is closed. A reached milestone is satisfied, like a shipped item: it orders
  nothing, makes nothing Later, and the README chart leaves it out, while the
  index notes it as `Public beta (2026-12-01, reached 2026-12-03)`.
- **A passed milestone stays in `depends_on`** — the old convention said to
  drop the `depends_on` entries naming a passed milestone, which rewrote the
  dependency chain because time passed and lost why items waited. They now
  stay as history, like a shipped dependency. `review` lists a passed
  milestone only while it isn't marked reached and open items name it, and
  suggests marking it reached instead of dropping anything.
- `update` adds a line about `reached` to roadmap.toml's milestone comment.
- **Rules:** `[config]` accepts `reached` as a bare date, before or after the
  milestone's `date`. `[depends]` gets one new failure: an open item due for
  a reached milestone (re-target it, or remove `reached`). Neither can turn
  an existing roadmap red, because nothing sets `reached` yet. But releases
  before 2.2.0 reject the key as unknown with `[config]`: upgrade everyone,
  CI and the merge driver included, before setting it.
- **Upgrade notes:** nothing required. If you dropped `depends_on` entries
  under the old convention, you may put them back and mark the milestone
  reached.

## 2.1.0 — 2026-11-06

- **Install the CLI globally** — `npm install -g simple-agentic-roadmap-skill`
  once per machine, then `roadmap init` in each repo, the way OpenSpec is
  installed. A repo no longer needs a `package.json`.
- **roadmap.toml pins the version** — in a repo whose package.json doesn't
  pin the package, `init` writes `version = "x.y.z"` into roadmap.toml and
  names the CLI as `roadmap` in its README. Every command warns on stderr
  when it runs another release, `update` moves the pin (and refuses to move
  it back without `--force`), and the GitHub Action runs the pinned version
  after the lockfile and package.json.
- **A global CLI hands off to the repo's own copy** — in a repo whose
  package.json pins the package, `roadmap` runs the copy in its
  `node_modules`, so it always runs the version the lockfile names.
- `init` no longer hints at `npm install -D`, and `update` no longer warns
  about a missing `package.json`: the roadmap.toml pin covers those repos.
- **`update` migrates the roadmap's files** — when a release changes text
  that `init` writes into `roadmap/`, `update` now rewrites the old text
  instead of leaving it for you to fix by hand, and reports each file it
  migrated. As in OpenSpec, each migration looks for the exact text an older
  template wrote, so lines you edited are left alone and a second run changes
  nothing. `archive/`, `decisions.md` and the generated blocks are never
  touched. The first migration rewrites a 1.x roadmap's `python
  tools/roadmap.py` command lines in README.md and roadmap.toml to `npx --no
  -- roadmap`.
- **`update --dry-run`** prints what `update` would install, migrate and
  regenerate, and writes nothing.
- **More of a 1.x install is migrated** ([#27](https://github.com/carby/simple-agentic-roadmap-skill/issues/27)):
  - README.md sections that a 1.0–1.3 template wrote (Working on this,
    Frontmatter and the others) are replaced with today's when they match
    word for word, keeping your index and guiding principle.
  - decisions.md's intro from 1.4–2.0 is replaced with today's.
  - `update` lists each line in a tracked config file (CI, pre-commit,
    Makefile and the like, outside `roadmap/`) that still calls `roadmap.py`.
  - The docs cover CI images without Node.
- **Rules:** decisions.md's intro, above its first entry, is no longer
  append-only; the entries still are. The rule gets looser, so it can't turn
  `check` red. roadmap.toml takes a new top-level `version` key, which older
  releases reject as an unknown key: upgrade everyone, CI included, before
  adding one by hand.
- **Upgrade notes:** nothing to do for a repo that pins the package as a dev
  dependency. To move one to the global CLI, `npm uninstall -D
  simple-agentic-roadmap-skill`, add `version = "<release>"` to roadmap.toml,
  and run `roadmap update`.

## 2.0.1 — 2026-11-02

- **`init` hints only at steps still to do** — after setting up a roadmap,
  `init` used to tell you to gitignore the tool directories and pin the
  package even when the quick start had already done both. It now names
  only the tool directories git doesn't ignore yet, and asks you to pin the
  package only when `package.json` doesn't list it.

## 2.0.0 — 2026-11-02

The skill and its CLI now ship as an npm package, the way
[OpenSpec](https://github.com/Fission-AI/OpenSpec/) does, and the CLI is
TypeScript. Nothing changes for the roadmap itself: the same rules, the same
frontmatter, and generated blocks byte for byte as 1.5.0 rendered them.

- **Breaking: installed through npm** — `npm install -D
  simple-agentic-roadmap-skill`, then `npx --no -- roadmap init --tools
  claude,agents`. `init` writes `roadmap/` and copies the skill into each AI
  tool's skills directory (`.claude/skills/roadmap`, and
  `.agents/skills/roadmap` for Codex, Amp and others), which you gitignore.
  The lockfile pins the version for developers and CI alike. The git
  submodule install and the vendored `tools/roadmap.py` are gone.
- **Breaking: the CLI is `roadmap`** — run it as `npx --no -- roadmap
  <command>`. The `--no --` keeps npx from installing an unrelated npm package
  called `roadmap` when this one is missing. Usage, `--version` and messages
  say `roadmap`; the generated-block markers still say `roadmap.py`, so
  existing blocks don't change.
- **Breaking: the Action is `@v2`** — `uses:
  carby/simple-agentic-roadmap-skill@v2` runs the version your
  `package-lock.json` pins, and sets up Node if the runner has none. The
  `script` and `python-version` inputs are gone; `package` overrides what it
  runs. `@v1` stays on 1.5.0 and keeps working.
- **Breaking: `upgrade` is now `update`** — it refreshes every installed copy
  of the skill from the package, `--tools` adds one, and like `upgrade` it
  regenerates the index and runs `check`.
- **Needs Node 22 or later**, instead of Python 3.11.
- **Claude app** — `roadmap.zip` carries the CLI bundled into
  `scripts/roadmap.mjs`, run with Node, instead of the Python script.
- **Upgrade notes (from 1.x):**
  1. `npm install -D simple-agentic-roadmap-skill`
  2. `npx --no -- roadmap update`. It sees the submodule and
     `tools/roadmap.py`, changes neither, and prints the commands that remove
     them, gitignore the tool directories, repoint the merge driver and
     install the skill with `update --tools`. Run them.
  3. Switch your workflow to `@v2` and drop its `script:` input.
  4. Update the `CLAUDE.md` note from [Install](docs/install.md), and commit.
  Nothing changes for `check`.

## 1.5.0 — 2026-10-30

- **Milestone history** — A milestone stays in roadmap.toml after its date
  passes, instead of being deleted. done.md lists each milestone the archive
  names, newest first, with how many items shipped or were declined for it,
  and each closed line names its milestone. `review` flags a passed milestone
  only while an open item still names it. An archived item naming a milestone
  roadmap.toml no longer declares shows the bare id, and `check` accepts it.
  **Upgrade notes:** `upgrade` regenerates done.md if the archive names
  milestones. Nothing changes for `check`.

## 1.4.0 — 2026-10-22

- **Chart** — Each item's box in the roadmap chart starts with its rank, and
  titles over 40 characters are shortened at a word break. An item nothing
  holds up (not in Later, waiting on no open item or milestone) gets a thick
  border. A milestone always counts as waiting, so `check` still never reads
  today's date.
- **Upgrade regenerates the index** — When a new version renders README.md's
  index or done.md differently, as this release does, `upgrade` rewrites
  those generated blocks and says so, instead of leaving `check` to report
  them stale. A roadmap the new rules reject is left alone, and `check`
  reports why.
- **Split** — `split <id> <new-id> --title "..."` adds the other part of an
  item that turned out to be two pieces of work, as hard rule 4 asks. The new
  item copies the bucket, gate, blocked_on, depends_on, milestone and refs,
  and lands directly below the original, with the items under it shifting
  down. The original keeps its id, dependents and links, so you only narrow
  its prose.
- **List** — `list [--bucket now] [--json]` prints the open items in queue
  order, so agents and scripts needn't parse README.md. `--json` gives each
  item's frontmatter and path, with dates as ISO strings.
- **Review** — `review` lists milestones that have passed, with the items
  due for or waiting on them, and Now and Next items nobody has touched for 60
  days (`--days` to change). An item's last touch is the latest of `filed`,
  `updated` and the last commit to its file. Unlike `check`, it uses today's
  date, so it is for people and agents, not CI. It always exits 0. Plain
  `/roadmap` runs it too.
- **Supersedes** — `new --supersedes <declined-id>` files a second attempt
  at a declined idea and links it to the first. The new `[supersedes]` rule
  requires the field to name a declined archived item. Follow-up work on a
  shipped item uses `depends_on` instead. The index shows the link on the new
  item, and done.md shows "superseded by" on the declined one. Nothing to do
  after upgrading.
- **SKILL.md** — Hard rule 0 now lists `decide` among the commands that need
  the user's yes.
- **Decisions log** — `roadmap/decisions.md` logs the decisions that belong
  to no single item, such as a convention or something the project doesn't
  do. `decide --title "..." --body "..."` appends a dated entry, and `init`
  writes the file empty. `check --base` holds it append-only like the archive:
  a decision is reversed by a new entry. SKILL.md searches it along with
  done.md before proposing work. **Upgrade notes:** nothing to do for `check`.
  To start a log, run `decide`, which creates the file. Add
  `roadmap/decisions.md merge=union` to `.gitattributes` so two branches'
  decisions merge cleanly.
- **No chart without arrows** — The index leaves out its Mermaid chart when
  no open item depends on another or on a milestone, since it would only
  repeat the list as boxes. One line says so instead.
- **`updated` is set for you** — `move` to another bucket sets the item's
  `updated` to today (or `--date`, which `move` now takes too). A re-rank
  within the bucket leaves it alone, as do the items shifted to make room.
- **`close` asks for `--as`** — closing an item as shipped without `--as`
  still works, but prints a hint, since the append-only archive can't have it
  added later.
- **Small fixes** — The frontmatter examples in the README template now show
  `milestone`, and say that `depends_on` takes milestone ids. SKILL.md's
  description now also triggers on milestone and OpenSpec questions.
- **Re-ranking** — `move <id> --rank <n>` and `move <id> --above <other>`
  re-rank an item within its bucket, or place it in another one, instead of
  renumbering files by hand. The items between the old and new place shift a
  rank to make room. `--above` takes the other item's bucket, and `--bucket`
  is now optional. Like a move between buckets, a re-rank that would put an
  item ahead of its dependencies is refused.
- **Parallel branches** — `index --renumber` numbers each bucket 1, 2, 3...
  in its current order, which fixes the `[rank]` collision two branches cause
  when each files an item into the same bucket. A new `merge-driver` command
  lets git merge README.md and done.md around their generated blocks, so
  closing items on two branches no longer conflicts there; run `index` after
  the merge. Both are documented under "Parallel branches" in the conventions.
- **Docs** — The README is now a short anchor: a quick start, the slash
  commands and a map of the docs. The detail moved into `docs/`, one note per
  topic (install, upgrading, checking, CI, rule tags, configuration), which
  also opens as an Obsidian vault. Links are plain Markdown, so they work on
  GitHub too.
- **Install** — The README now leads with one path: the skill as a git
  submodule pinned to a release tag, then `init`, then a note in `CLAUDE.md`
  saying the skill is required. A global clone and the Claude app zip are
  documented as alternatives, and a plain unpinned clone into `.claude/skills/`
  is called out as not an install. Upgrading has its own section.
- **Agent behaviour** — `SKILL.md` now also tells the agent what to do when the
  skill's copy of `roadmap.py` is *older* than the repo's vendored one. Before,
  only the opposite case was covered.
- No change to the rules `check` enforces.

## 1.3.1 — 2026-10-21

- Publishing a release attaches `roadmap.zip`, the skill packaged for upload
  to the Claude app.
- `SKILL.md` says what to do when the roadmap is only readable, as it is when a
  repo is synced into a Project: run the command on a copy and hand back the
  changed files to commit.

## 1.3.0 — 2026-10-16

- Milestones: named dates declared in `roadmap.toml`. An item is due for one
  (`milestone`) or waits on one (`depends_on`), and `check` keeps them in order
  without ever comparing against today's date.
- **Upgrade notes:** a vendored script older than 1.3.0 rejects the
  `[milestones]` table, so upgrade before declaring one.
- **Rules:** `check` rejects an item that waits on a milestone at or after its
  own, or depends on an item due later than itself. Roadmaps without
  milestones are unaffected.

## 1.2.0 — 2026-10-14

- `upgrade` replaces the vendored script, prints `old → new`, and runs `check`
  with the new version. It refuses a downgrade, an unversioned copy or one with
  local edits unless you pass `--force`.
- The skill's copy warns on stderr when it runs next to an older vendored copy.

## 1.1.0 — 2026-10-13

- `depends_on` between items, held in order by `check`.
- The index in `roadmap/README.md` opens with a generated Mermaid diagram.
- **Upgrade notes:** run `roadmap.py index` once, so the index picks up the
  diagram. Repos whose CI uses the Action without a vendored script get the
  bundled version when `v1` moves, and report `[generated]` until then.

## 1.0.0 — 2026-09-25

- First release: the `/roadmap` skill, the stdlib-only `roadmap.py`
  (`init`, `new`, `move`, `close`, `index`, `check`), and the `check` GitHub
  Action. The floating `v1` tag follows every compatible 1.x release.
