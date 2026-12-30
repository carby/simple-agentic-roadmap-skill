+++
id = "dev-version"
title = "Give the working copy a -dev version between releases"
bucket = "now"
rank = 10
filed = 2026-12-29
depends_on = ["never-downgrade"]

[refs]
files = ["cli/src/model.ts", "cli/src/install.ts", "cli/scripts/action-spec.mjs", "cli/CONTRIBUTING.md"]
+++

Between releases the working copy calls itself by the last release's version. On 2026-12-29 the released CLI and this repo's CLI both printed `roadmap 3.1.0` while they rendered the index differently, so nothing showed which one ran. From the end of one release until the next, the working copy should name the coming one: `4.0.0-dev` now, since [never-downgrade](never-downgrade.md) makes the next release a major one.

A `-dev` version counts as newer than the last release and older than the one it names. Setting it isn't enough: a trial with `3.2.0-dev` in VERSION and package.json failed 15 of 405 tests, and showed what has to change:
- `newer` in install.ts reads only the digits, so `3.2.0-dev` equals `3.2.0`.
- `init` and `update` write VERSION into roadmap.toml, whose pin takes only `X.Y.Z`. Every later command then stops with a config error.
- with nothing pinned, the GitHub Action installs its own version from npm, so `uses: ...@master` would ask for a `-dev` version that was never published. Release tags aren't affected.
- the CHANGELOG test wants a dated entry for VERSION, and the coming release has only "Unreleased".

Two `-dev` builds of the same coming release still can't be told apart. That is accepted.

Done when:
- VERSION, package.json and its lockfile say `4.0.0-dev`, and `roadmap --version` prints it.
- `-dev` sorts between the releases around it, with tests for both sides.
- a `-dev` build never writes a pin that its own CLI, or the Action, rejects.
- the Action never resolves to an unpublished version.
- the CHANGELOG test accepts "Unreleased" for a `-dev` version, and still wants a dated entry for a release.
- cli/CONTRIBUTING.md's release steps start by dropping `-dev` and end by moving on to the next one.
- a `-dev` version can't be published to npm by the release workflow.
