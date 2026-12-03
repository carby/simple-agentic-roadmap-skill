+++
id = "ci-build-avoidance"
title = "CI runs only the jobs a change touches, and once per push"
filed = 2026-12-03
closed = 2026-12-03
outcome = "shipped"
shipped_as = "#58"
reason = "as-planned"
+++

Every change runs every job in `ci.yml`, and a push to a branch with an open PR runs all of them twice, once for `push` and once for `pull_request`. On #56 that was two full runs. A roadmap-only commit, such as closing an item, builds the GUI on Linux, macOS and Windows and runs the CLI on both Node versions, when only `action`'s dogfood check (17 s) reads what it changed.

What each part needs:
- `cli/`: the `cli` jobs, plus `gui`, whose tests run the CLI just built, and `action`, which packs it.
- `gui/`: `gui` and `gui-platforms`.
- `roadmap/` and `action.yml`: `action`.
- `.github/workflows/`: everything.

The master ruleset requires `cli (latest)`, `cli (floor)`, `action`, `gui` and `CodeQL`. A workflow skipped through `on.paths` never reports those checks, and the PR waits on them forever. A skipped job counts as passed, so the skipping has to happen per job: a first job diffs against the PR's base and says which areas changed, and each job's `if:` reads that. CodeQL is GitHub's default setup, configured in the repo's settings, and stays out of scope.

Done when:
- `push` runs CI only on master, so a PR gets one run.
- On a PR, a job runs only when its area changed, and a change to `cli/` still runs `gui` and `action`.
- A push to master and a run started by hand still run everything, so delivery and the Rust cache on master are unchanged.
- A PR that skips required jobs can still merge: the skipped checks count as passed.

**2026-12-03: shipped in #58, as planned.** push runs only on master and a new push to a pull request cancels the run it replaces. A changes job reads the merge commit's diff against its first parent through .github/ci-areas.sh, and each job runs only for its area. roadmap/ changes run the Linux gui job too, since some GUI tests assert on the real items. A ci gate job (if: always()) replaces cli (latest), cli (floor), gui and action as the required checks, because a skipped matrix job reports under its unexpanded name; gui-platforms stays out of it so a missing macOS runner can't block a merge. The ruleset switch and the skip-and-merge trial come right after the merge.
