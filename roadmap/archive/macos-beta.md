+++
id = "macos-beta"
title = "Make macOS a beta in the GUI, built only for releases"
filed = 2026-12-30
milestone = ["shared-ci"]
closed = 2026-12-30
outcome = "shipped"
shipped_as = "#79"
reason = "as-planned"

[refs]
files = [".github/workflows/ci.yml", ".github/workflows/gui-release.yml", ".github/ci-areas.sh", "README.md", "gui/README.md", "cli/CONTRIBUTING.md"]
+++

GitHub often has no macOS runner for us. A job that doesn't get one is cancelled after 15 minutes without running a step, and the whole CI run is red. On 2026-12-29 that happened to master after both #71 and #72, with nothing wrong in the code.

It matters because a red master should mean that something is broken. It also undoes much of [ci-test-areas](../archive/ci-test-areas.md): master compares with its last fully green run, so until one is green, its pushes run more than they need to. A GUI release waits for the macOS build too, and publishes nothing without it.

macOS becomes a beta: tested and built for a GUI release, or when someone starts it by hand, and nothing waits for it. Only the GUI is affected. The CLI has no macOS jobs or builds.

- **CI:** `ci.yml` has no macOS jobs. Linux, Windows and the `ci` gate stay as they are.
- **GUI releases:** they are published with Linux and Windows. macOS is tested and built alongside, and its archive and checksum are added if that passes. If no runner came, it can be started again: as a re-run within 30 days, or by hand for the tag after that.
- **Docs:** macOS is called a beta, for Apple Silicon only, and a release may come without it or get it later.

This reverses two earlier choices, for macOS only: [gui-ci-builds](../archive/gui-ci-builds.md) tests it on every GUI change, and [gui-release](../archive/gui-release.md) releases nothing until all three binaries are built.

The price: a macOS bug shows up at release time, not in the pull request. The released commit can still get a red cross when its macOS run finds no runner.

Considered, and not chosen:
- **A workflow of its own that runs for every GUI change.** GitHub sums up every workflow on a commit, so master's commit would still get a red cross.
- **Making the merge wait for macOS.** Merges would stop whenever there is no runner, and master could still go red afterwards.
- **Dropping macOS.** Its binaries are hardly downloaded, once for each release up to 0.3.0, the same as Windows, but a beta costs little.

To settle in the plan:
- how `SHA256SUMS` gets the late archive's line, so that it is never wrong for the files already there.

Done when:
- no pull request and no push to master starts a macOS job.
- a GUI release is published with Linux and Windows without waiting for macOS. The macOS archive can be added later, only after its tests pass, with `SHA256SUMS` right before and after.
- the macOS tests and build can be started by hand for a branch, without a release.
- README.md, gui/README.md (its install table, notes and "Builds from CI"), the release notes and cli/CONTRIBUTING.md ("CI" and "A GUI release") say the same.

## Test plan

- [x] The tests in `.github/` check that no job in `ci.yml` asks for a macOS runner (automated)
- [x] A pull request that runs the GUI's jobs gets a green CI run and no macOS job (by hand)
- [ ] After the merge, so after this item closes: master's CI run is green, with no macOS job (by hand)
- [x] A trial release (`gui-vX.Y.Z-rc.N`) is published without macOS, then gets the archive, and `sha256sum -c` passes both times (by hand)
- [x] A macOS build that fails leaves the published release as it was (by hand)

**2026-12-30: shipped in #79, as planned.** macOS gets a checksum file of its own, SHA256SUMS-macos, so SHA256SUMS never changes after publishing. Two trial releases, deleted since, showed it on GitHub: one was published while no macOS runner came; a macOS test made to fail left the release as it was; a deleted macOS archive came back when the workflow was started by hand for the tag; and another build of an archive that was already up was refused (the script run from a developer's machine, not in Actions). gui-release.yml started by hand on a branch released nothing. Still to see after the merge: a green CI run on master with no macOS job.
