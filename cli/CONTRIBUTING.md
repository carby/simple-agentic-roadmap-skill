# Contributing

This file is for working on the skill itself. To *use* the skill in your
repo, see the [README](README.md).

The repo is a monorepo: the CLI and the skill are in `cli/`, a GUI is coming
in `gui/`, and `action.yml` and the roadmap stay at the root. Run the npm
commands below in `cli/`.

The skill's own plans are in [`roadmap/`](../roadmap/), at the repo root. The same rule applies here as everywhere: the maintainer is the
product owner. Pitch an idea in an issue before filing it as an item.
`npm run dogfood` symlinks the root's `.claude/skills/roadmap` to this working copy, so
an agent session in this repo runs `/roadmap` with the rules as you are editing
them. `.claude/skills/` is gitignored, so run it once per clone.
`.gitattributes` merges `roadmap/README.md` and `done.md` with the skill's own
merge driver. Git runs it from the repo root, so turn it on in your clone with
a command that finds the CLI on either side of the move into `cli/`, and run
`npm run build` first:

```bash
git config merge.roadmap.driver 'sh -c '\''f=cli/bin/roadmap.js; [ -f "$f" ] || f=bin/roadmap.js; exec node "$f" merge-driver "$@"'\'' -- %O %A %B %P'
```

## Running the tests

The test suite tests the CLI, the template, SKILL.md and the docs. It never
runs in a client's CI. Clients only run `check`, as described in
[Checking your roadmap](docs/checking.md).

It runs on Node's own test runner, `node:test`, with `node:assert`: no test
framework to install. The test files are TypeScript, which Node runs directly
from 22.18, so working on the skill needs Node 22.18 or later, though the CLI
itself runs on 22.0.

```bash
npm ci
npx biome ci . && npx tsc --noEmit
npm test                               # the full suite; it builds dist/ first
npm run build && node --test --test-name-pattern bucket test/rules.test.ts   # one rule's cases
```

Most tests run the built `bin/roadmap.js` as a subprocess, the way CI and
agents do, which is why `npm test` builds `dist/` first (`pretest`). Set
`ROADMAP_TEST_NODE` to another `node` binary to run those subprocesses on it.
Assertions come from `node:assert/strict`, plus `contains`, `excludes`,
`throwsWith` and `each` in `test/helpers.ts`. Code that writes to stdout is
tested in-process with `capture(t)`, called first in the test body, never in
a hook. A test that runs git checks its state or exit status, never its
messages: git translates them, so a check for `CONFLICT` fails in a Swedish
locale.

| File | Covers |
|---|---|
| `test/rules.test.ts` | one failing case per rule tag, plus what the rules deliberately allow. "every rule has a failing case" fails if a tag in `RULES` has no case. |
| `test/render.test.ts` | the generated index and done.md: order, grouping, splicing, and the golden fixture rendered in-process |
| `test/cli.test.ts` | the CLI as a subprocess: exit codes, stderr, `--dir`, usage errors, `new`, `move`, `close`, `decide`, `index --renumber` |
| `test/list-split.test.ts` | `list` and `split` |
| `test/workflow.test.ts` | `init → new → move → close` in a fresh repo, with `check` required to pass after every step, and link rewriting |
| `test/install.test.ts` | `init --tools` and `update`: the skill copies and their version stamp |
| `test/append-only.test.ts` | `check --base` against a real temporary git repo |
| `test/git-safety.test.ts` | a repo that plants git settings runs nothing, and git still answers in worktrees, submodules, subfolders and partial clones |
| `test/merge.test.ts` | two branches merged, with and without the merge driver |
| `test/review.test.ts` | `review`: passed milestones and stale items |
| `test/docs.test.ts` | SKILL.md, README.md, the `docs/` vault and this file: they name real commands and Action inputs, document every rule tag, and every relative link resolves |
| `test/py.test.ts` | the Python-compatible helpers the output depends on, with expected values printed by CPython |
| `test/action-spec.test.ts` | what the GitHub Action runs: each form of its `package` input, the lockfile pin, the `package.json` range, its own version |
| `test/action-fetch.test.ts` | the Action's download, against a local registry: checksum, signature, mirrors and their tokens, tarballs that must be refused |
| `test/action.test.ts` | the Action's entry as a whole: the file it runs, and the environment it gives it |
| `test/action-releases.test.ts` | every release the Action carries, on a valid roadmap, a broken one, an edited archive, and with a planted `node_modules` copy and git folder, with the results in `test/fixtures/action-releases.json` |

`test/fixtures/valid/` is a complete example roadmap. Its README.md and
done.md are the golden output of the renderer. If you change the rendering on
purpose, regenerate them with:

```bash
npm run build && node bin/roadmap.js index --dir test/fixtures/valid/roadmap
```

## Adding a rule

1. Add its tag to `RULES` in `src/model.ts`.
2. Implement it in `src/rules.ts`.
3. Add a failing case to `CASES` in `test/rules.test.ts`.
4. Add a row to the rule-tag table in `references/conventions.md`.

The tests fail until all four are done.

## CI

`.github/workflows/ci.yml` runs on pull requests, on pushes to master and by
hand. It has these jobs:
- `changes`: decides which of the others run, and finds the last green run.
- `quick`, on every run: `docs.test.ts`, which reads files from almost every
  area, the tests of CI's own scripts and workflows (`.github/*.test.mjs`),
  actionlint, and shellcheck on `.github/*.sh`.
- `cli`: lint, types and every test but `docs.test.ts`, then the CLI bundled
  the way `roadmap.zip` and the npm package carry it, run against the fixture. It runs twice:
  `latest` on the newest Node 22, and `floor`, where the tests that run the CLI
  as a subprocess, and the bundle, run on Node 22.0.0, the oldest that
  `engines` allows.
- `gui`: the GUI's format, lint, build and tests on Linux, with the CLI built
  from the same commit, the tests that need it included (`--include-ignored`).
- `gui-platforms`: the GUI's tests on Windows, without the real CLI.
- `action`: runs the client-side check the way a consuming repo does, through
  `uses: ./`, with this commit packed into a tarball and passed as the action's
  `package` input. It checks the fixture, and it checks this repo's own
  `roadmap/` with `--base`. It runs one check with no `node` on PATH. In
  between, it plants files at the workspace root and a git repo inside a
  roadmap folder that the action must not run, and removes them again. It puts
  an `npm`, `npx` and `yarn` that only leave a mark first on PATH, and springs
  each trap once by hand, so a trap that can't fire fails the job. It also
  checks 3.2.0's metadata, fetched from npm, with the key that the action
  carries.
- `gui-delivery`: the GUI's Linux and Windows binaries, on master and on a run
  started by hand, when `gui-platforms` ran and it and `gui` passed.
- `ci`: the gate. `changes` and `quick` must pass, and `cli`, `gui` and
  `action` must pass when their paths changed and be skipped when they didn't.
  Besides CodeQL, it is the only check the master ruleset requires.
  `gui-platforms` isn't part of it.

No job here runs on macOS, and a test fails if one asks for it. macOS is a beta
of the GUI only, which `gui-release.yml` tests and builds (see
[A GUI release](#a-gui-release)).

Besides `quick`, a change runs only the jobs its paths need, by the map in
`.github/ci-areas.sh`, which follows what each job reads. The first line that
matches wins:

| A change to | Runs |
|---|---|
| `cli/docs/`, `cli/README.md`, `cli/CHANGELOG.md`, `cli/CONTRIBUTING.md`, `cli/LICENSE`, `LICENSE`, `CLAUDE.md`, `gui/README.md`, `README.md`, `.gitignore`, `.gitattributes`, `.claude/`, `release.yml`, `gui-release.yml` | nothing more |
| `cli/SKILL.md`, `cli/references/`, `cli/assets/`, `biome.json` | `cli` |
| the rest of `cli/` | `cli`, `gui`, `action` |
| `gui/` | `gui`, `gui-platforms` |
| `roadmap/`, `action.yml` | `action` |
| anything else, `ci.yml` and the scripts in `.github/` included, or no path at all | everything |

What the paths are compared with (`.github/ci-changes.sh`):
- A pull request: the branch it merges into, so its own changes.
- A push to master: the last commit of master that a whole run passed, not the
  previous push. Otherwise a push that breaks something is hidden by a green
  one after it that doesn't touch it. If there is no such run, or it can't be
  looked up, everything runs. The append-only check compares with the same
  commit, and fails when the lookup did: re-run all jobs.
- A run started by hand: everything.

When a job starts reading another part of the repo, change all three: the map
in `ci-areas.sh`, the table above, and the job's `sparse-checkout` if it has
one. `cli`, `gui` and `gui-platforms` check out only what the map gives them,
so a test that reads more fails, and `.github/ci-workflow.test.mjs` fails when
a checkout and the map disagree. A new path at the root runs everything until
it is mapped, and `.github/ci-areas.test.mjs` fails until it is mapped or
listed there.

A branch without a pull request gets CI by hand:

```bash
gh workflow run ci.yml --ref <branch>
```

A new push to a pull request cancels the run it replaces.

## Releasing

Releases use two kinds of tag:
- a fixed `vX.Y.Z` tag for each release, which never moves
- a floating major tag, `v3`, which always points at the newest 3.x release.
  `v2` stays on the last 2.x release, and `v1` on the last 1.x.

The tags serve the GitHub Action (`uses: carby/simple-agentic-roadmap-skill@v3`).
They are the CLI's alone: the GUI's releases use `gui-vX.Y.Z` tags, which
release.yml ignores (see [A GUI release](#a-gui-release)), so
`releases/latest` keeps serving the CLI's `roadmap.zip`.
The skill and the CLI are installed from npm, where the repo's lockfile pins
the exact version.

```bash
# 1. In cli/, bump the version: `npm version 3.0.1 --no-git-tag-version` for
#    package.json and its lockfile, and VERSION in src/model.ts (a test fails
#    if those two differ).
#    Rename CHANGELOG.md's "Unreleased" heading to "3.0.1 — <date>" (a test
#    fails if the current version has no entry).
npm test && git commit -am "chore: release 3.0.1"

# 2. Tag the release and push it
git tag v3.0.1
git push origin master v3.0.1

# 3. Publish the GitHub release; the workflow publishes to npm (see below)
gh release create v3.0.1 --title "v3.0.1: <summary>" --notes-file <notes>

# 4. Wait until npm lists the new version, which can take a few minutes after
#    the publish has finished. A 404 until then is normal.
npm view simple-agentic-roadmap-skill@3.0.1 version

#    Then try the tagged action on it, and npm's key (both below). Don't go on
#    if either fails.

# 5. Move the major tag, so a repo that doesn't pin the package never gets a
#    version that isn't on npm yet
git tag -f v3 v3.0.1
git push -f origin v3                  # force: v3 already exists on the remote
```

**Try the tagged action** before moving `v3`. It downloads the new release
from npm as a user's run does, which no test before the publish can. From the
repo root:

```bash
v=3.0.1
tmp="$(mktemp -d)"
git clone -q --depth 1 --branch "v$v" https://github.com/carby/simple-agentic-roadmap-skill "$tmp/action"
cp -r cli/test/fixtures/valid "$tmp/valid"
run() {
  (cd "$tmp/valid" && RUNNER_TEMP="$tmp" INPUT_DIR=roadmap \
    INPUT_PACKAGE="simple-agentic-roadmap-skill@$v" node "$tmp/action/cli/scripts/action-main.mjs")
}
run                                     # must pass
sed -i 's/^bucket = .*/bucket = "someday"/' "$tmp/valid/roadmap/items/rotate-keys.md"
run                                     # must fail, naming [bucket]
rm -rf "$tmp"
```

**Check npm's signing key** is still the one in `scripts/action-fetch.mjs`:

```bash
curl -fsSL https://registry.npmjs.org/-/npm/v1/keys
```

The carried key's `keyid` and `key` must be listed, with `"expires": null`, and
be what signed the new release:
`curl -fsSL https://registry.npmjs.org/simple-agentic-roadmap-skill/3.0.1`
names it under `dist.signatures`. If npm has a new key, the carried one has to
change in a new release, and `v3` moves to that one.

Publishing the GitHub release runs `.github/workflows/release.yml`:
- `npm-publish` publishes the package through npm trusted publishing: no
  token, and npm adds provenance. It skips a version that is already on npm.
- `skill-zip` attaches `roadmap.zip`, the skill packaged for upload to the
  Claude app. `scripts/stage-zip.mjs` lays it out: a stamped `SKILL.md`,
  `LICENSE`, `references/`, `assets/`, and the CLI bundled into
  `scripts/roadmap.mjs` by `npm run bundle`. If the skill gains a directory
  the agent needs, add it there.

**The first publish was by hand,** because npm only lets you set up a trusted
publisher for a package that exists: `npm login && npm publish` (`prepack`
builds `dist/` and `build/roadmap.mjs`), then, on npmjs.com, the package's settings → Trusted
publishing → GitHub Actions, with repository
`carby/simple-agentic-roadmap-skill` and workflow `release.yml`.

Bump the major version, e.g. to `v3.0.0` with a new `v3` tag, for any change
that breaks existing users:
- renaming or removing a command
- changing the frontmatter schema
- turning something `check` accepted into an error
- removing or renaming an Action input

Leave the old major tag on its last release.

`update` runs `check` straight after refreshing the skill, so a rule that
got stricter shows up as soon as someone upgrades. Say what changed about
the rules in CHANGELOG.md, under **Upgrade notes** or **Rules**, and in the
release notes. People read it before they bump the package.

### A GUI release

The GUI in `gui/` is released as prebuilt binaries on `gui-vX.Y.Z` tags,
apart from the CLI. Pushing the tag is the whole release:
`.github/workflows/gui-release.yml` builds Linux x86_64 (on Ubuntu 22.04,
so glibc 2.35) and Windows x86_64, and only once both have built does it
create the release with the archives and `SHA256SUMS`, publish it, and leave
it off "latest".

macOS arm64 is a beta. It is tested and built alongside, and nothing waits for
it: if that passes, its archive and a checksum file of its own,
`SHA256SUMS-macos`, are added to the published release. `SHA256SUMS` is never
touched after publishing. To test and build a branch for macOS without a
release:

```bash
gh workflow run gui-release.yml --ref <branch>
```

To release:

```bash
# 0. A trial first, from the branch or master: the binaries, under a
#    prerelease. Run the hand checks in gui/README.md (Tests) on them, then
#    delete it, tag and all.
git tag gui-v0.2.0-rc.1 && git push origin gui-v0.2.0-rc.1
gh release delete gui-v0.2.0-rc.1 --cleanup-tag --yes

# 1. Bump `version` in gui/Cargo.toml, then the lockfile; the workflow
#    refuses a tag that doesn't match it
(cd gui && cargo update -p roadmap-gui)
git commit -am "chore(gui): release 0.2.0"

# 2. Tag it and push: CI does the rest
git tag gui-v0.2.0
git push origin master gui-v0.2.0
```

- **Never create a GUI release by hand,** in the web UI least of all: "Set
  as latest" is ticked there by default, which would take `releases/latest`
  away from the CLI's `roadmap.zip`.
- **If the Linux or Windows build fails,** nothing is released:
  re-run the failed jobs if it was a hiccup. Otherwise fix it, delete the tag (`git push origin :refs/tags/gui-v0.2.0` and
  `git tag -d gui-v0.2.0`) and push it again.
- **If the macOS build is missing** (no runner came, say), start it again:
  - within 30 days, "Re-run failed jobs" on the release's run. Never "Re-run
    all jobs", which would try to create the release again;
  - or `gh workflow run gui-release.yml --ref <tag>`. Not for tags up to
    `gui-v0.3.0`, which have the old workflow, and their macOS archive.
- **The CLI comes first** when the GUI needs something from it: release
  the CLI, then the GUI, and say in the GUI's README which CLI it needs.
