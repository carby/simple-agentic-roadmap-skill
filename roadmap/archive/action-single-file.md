+++
id = "action-single-file"
title = "Run the CLI as a single file in the GitHub Action, without npm"
filed = 2026-12-29
closed = 2026-12-30
outcome = "shipped"
shipped_as = "#80"
reason = "changed"

[refs]
files = ["action.yml", "cli/scripts/action-spec.mjs", "cli/scripts/stage-zip.mjs", ".github/workflows/release.yml", "cli/docs/ci.md"]
+++

The GitHub Action installs the CLI with npm every time it runs, in a job that checks files from a pull request. npm takes settings, packages and commands from many places, among them the folder it starts in. 3.1.2 closed the ways that we know of for a pull request to use that. Each new feature in npm can open another.

The Action doesn't need npm. The CLI already builds into one file that needs only Node: every release since 2.0.0 has it in roadmap.zip, as `scripts/roadmap.mjs`, for the Claude app. Tried on 2026-12-29: in every release from 2.0.0 to 3.1.1, the file on its own gives the same answers as the npm package, for `check` and `check --base`.

The Action should download the file of the version that the repo pins, check that it is genuine, and run it with Node. The 2026-12-29 decision in [decisions.md](../decisions.md) says why. The GUI may follow: see [untrusted-repo](../items/untrusted-repo.md).

To settle in the design:
- **Where the file comes from, and how it is checked.** npm never changes a published version, but a file on a GitHub release can be replaced afterwards. The options:
  - from the GitHub release, with signed build attestations or immutable releases. Both only work for new releases, and the zip has to be built before the release is published, which [ci-breakdown](../items/ci-breakdown.md) looks at too.
  - inside the npm package, fetched without npm. That keeps npm's fixed versions and works with private mirrors, also only for new releases.
  - carried by the Action itself, 120 to 180 KB per release. Nothing is downloaded, but a release newer than the Action isn't there.

  For releases that are already out, the Action can carry checksums. Rebuilding 2.0.0 and 3.1.1 from their tags gave exactly the released files, so the checksums can be confirmed.
- **Ranges.** With pnpm or yarn, the Action takes a range from package.json, and npm finds the newest release in it. Without npm, the Action has to do that itself, or ask for an exact version.
- **No access to GitHub's downloads**, on GitHub Enterprise Server or with only a private npm mirror. Suggested: a file that the workflow provides, through the `package` input.
- **The `package` input** takes anything npm can install today: a tarball, a fork, a git address. This repo's own CI passes a tarball. Dropping some of that may have to wait for a major release.
- **A zip or the file itself**, if it comes from the release. Attaching `roadmap.mjs` to the release as well saves unpacking, but older releases only have the zip.
- **Setting up Node.** The Action runs actions/setup-node when the runner has no Node 22, and that step looks at the repo's files too, and starts npm and yarn itself.

[standalone-binary](../items/standalone-binary.md) is a different question, whether people can use the CLI without having Node at all, and stays where it is.

Done when:
- the Action's own steps never start npm or npx. The checked repo chooses which release runs, never what code.
- the hand-off to a repo's own copy stays off, and 3.1.2's git protections stay, also for older pins. The file by itself still hands off.
- it works without a token, or says what is missing.
- a file that isn't the released one is refused, with a message that says so.
- every release from 2.0.0 on works as a pin, with the same results as before.
- a repo with a range, a private mirror or its own `package` works, or gets a message that says what to do instead. The changelog says what changed.
- docs/ci.md says where the file comes from and how it is checked.
- `.github/ci-areas.sh`, its test and the table in cli/CONTRIBUTING.md run CI's `action` job for every file it reads. If it starts to build with `stage-zip.mjs`, that adds `cli/SKILL.md`, `cli/references/`, `cli/assets/` and `cli/LICENSE`, which don't run it since [ci-test-areas](../archive/ci-test-areas.md).

## Test plan

- [x] the planted steps in CI's `action` job still pass, and an `npm` and `npx` that only leave a mark, first on PATH, are never started by the Action's own steps (automated)
- [x] a planted copy in node_modules and a planted git folder, with each release as the pin (automated)
- [x] a changed file, a wrong checksum and a failed download each stop the run with a clear message (automated)
- [x] each release from 2.0.0 on, against a valid and a broken roadmap, and an edited archive with `base` (automated)
- [x] a lockfile pin, a range, a `roadmap.toml` pin and no pin at all (automated)
- [x] each kind of `package` input, this repo's own tarball included, and a private mirror (automated)
- [x] a runner without Node 22 (automated)

**2026-12-30: shipped in #80, changed from the plan.** The Action is a JavaScript action on the runner's own Node, so setup-node went along with npm. It carries the files of 2.0.0 to 3.2.0, rebuilt from their tags and byte-identical to the released ones. A newer release is downloaded from npm's registry, checked against its sha512 and npm's signature for exactly that version; the npm package carries the single file for that. The carried files are named .mjs.txt so that CodeQL doesn't scan them: they repeat two alerts that are open on src/rules.ts and src/py.ts, and can't be changed. Two things differ from the text above. On Windows, `base` is refused with a pin older than 3.1.1, since those releases start git by name and Windows may look for it in the repo first. And `package` no longer takes git addresses, URLs, folders or forks, already in a minor release, 3.3.0: with a major one, everyone on @v3 would have stayed on npm. CI's action job doesn't build with stage-zip.mjs, so its map is unchanged. Passed on GitHub's Linux runners in the pull request. The mirror was tested as a local registry, and Windows with a faked platform. The first real download of a release newer than 3.2.0 is a new release step, before v3 moves.
