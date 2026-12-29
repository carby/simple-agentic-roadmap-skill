+++
id = "ci-test-areas"
title = "CI skips every test a change can't affect, on master too"
filed = 2026-12-29
milestone = ["shared-ci"]
depends_on = ["gui-test-fixture"]
closed = 2026-12-29
outcome = "shipped"
shipped_as = "#72"
reason = "as-planned"

[refs]
files = [".github/ci-areas.sh", ".github/workflows/ci.yml", "cli/CONTRIBUTING.md"]
+++

Since [ci-build-avoidance](../archive/ci-build-avoidance.md), a pull request skips whole jobs by the paths it changes (`.github/ci-areas.sh`). Three gaps are left:
- **Master runs everything**, the GUI's release builds included, even for a push that only touches `roadmap/`. Some of those runs went red only because no macOS runner came.
- **The areas are coarse.** A typo in `cli/docs/` runs the GUI job, about 55 s, and the action job.
- **The skipping can fail open, and has no tests.** `git diff` is piped into the script without `pipefail`, so if the diff fails, every job is skipped and the gate is green. It is rare on a pull request, but comparing pushes on master would make it easy to hit.

It matters because a run should test what the change can break: less waiting, fewer red runs that mean nothing, and no green run that tested nothing.

The tests fall into five categories:
- **quick**, new, runs on every pull request and every push to master: `docs.test.ts`, which reads files from almost every area, a table test of `ci-areas.sh`, actionlint and shellcheck.
- **cli**: lint, types, every test except `docs.test.ts` on both Node versions, and the bundle, checked against the fixture only.
- **gui**: format, lint and tests on Linux, with the real CLI.
- **platforms**: the GUI's tests on macOS and Windows and, on master, its release builds.
- **action**: the GitHub Action on fixtures, and the check of this repo's roadmap.

What a change runs, besides quick:
- `cli/`, unless listed below: cli, gui, action.
- `cli/SKILL.md`, `cli/references/`, `cli/assets/` (`init` installs them) and `biome.json`: cli.
- `cli/docs/`, `cli/README.md`, `cli/CHANGELOG.md`, `cli/CONTRIBUTING.md`, `cli/LICENSE`, `LICENSE`, `CLAUDE.md`: nothing more.
- `gui/`, its Markdown fixtures included: gui, platforms. `gui/README.md`: nothing more.
- `roadmap/`, `action.yml`: action.
- `release.yml`, `gui-release.yml`, `README.md`, `.gitignore`, `.gitattributes`, `.claude/`: nothing more.
- `ci.yml`, `ci-areas.sh`, a path not listed, an empty diff, or a run started by hand: everything.

Decided while planning it, with a devops and a tester review:
- **No finer jobs.** Splitting the GUI's unit tests from its real-CLI tests, or the action from the roadmap check, costs more in setup than it saves.
- **Master compares with its last green run**, not with the previous push. Otherwise a push that breaks the GUI is hidden by a green push after it that only touches the roadmap. Green means the whole run, platforms and release builds included, from a push to master or a run started by hand there, on an ancestor of the commit. So when no macOS runner comes for a GUI change, the pushes after it run the GUI's jobs again until one is green. That is accepted: counting only the required gate would hide a real macOS or Windows failure.
- **The append-only check compares with the last green run too**, on master. It compared with the commit before, so a push that rewrote the archive went red once and the next push hid it. Now master stays red until the rewrite is undone.
- **No weekly full run.** A run started by hand still runs everything.

If [action-single-file](../items/action-single-file.md) ships first, check which files the action job's build reads: `stage-zip.mjs` reads `cli/SKILL.md`, `cli/references/`, `cli/assets/` and `cli/LICENSE`, which don't run action above.

[gui-test-fixture](../archive/gui-test-fixture.md) comes first: it gives the GUI's tests a roadmap of their own, so that a change to `roadmap/` no longer runs them. This item comes before [ci-breakdown](../items/ci-breakdown.md), which plans the pipeline that replaces this one: the map and its tests carry over.

Done when:
- pull requests and master use the map above. On master, if no green run is found, or looking it up fails, everything runs.
- the `ci` gate, which the master ruleset requires, needs quick too.
- a failed diff fails the gate, and an empty one runs everything.
- the cli, gui and platforms jobs check out the repo without the paths that the map says they don't read, as the gui job does for `roadmap/`, so a test that starts reading another area fails in the pull request that adds it. Platforms keeps `cli/test/fixtures/json-schema-1.json`, whose changes the Linux gui job covers. The action job checks out everything: the roadmap check looks up files that items name all over the repo, and quick runs that check on every change.
- on master, the append-only check covers everything since the last green run.
- cli/CONTRIBUTING.md has the new map.

## Test plan

- [x] The table test covers every line of the map, a path that isn't listed, several paths at once, an empty diff, and a Markdown file in the GUI's fixtures (automated)
- [x] A diff against a commit that doesn't exist fails the `changes` job's script, and a failed `changes` fails the gate (automated)
- [x] The choice of what master compares with is tested for: no green run, a red run in between, and a run from another branch (automated)
- [x] A trial pull request per area runs the jobs the map says, and one where only quick fails can't be merged (by hand)
- [ ] After the merge, so after this item closes: on master, a push that only touches `roadmap/`, after a green run, runs only quick and action (by hand)

**2026-12-29: shipped in #72, as planned.** The map, what master compares with, the gate and the sparse checkouts are tested by quick on every run. Five trial pull requests ran the jobs the map says (docs, SKILL.md, the GUI, roadmap/, and a CLI test that reads action.yml, which failed as it should), and a sixth, against master, where only quick failed, was blocked. Still to see after the merge: a push to master that only touches roadmap/ running only quick and action. Until a run on master is green as a whole, macOS release build included, its pushes run more than they need.
