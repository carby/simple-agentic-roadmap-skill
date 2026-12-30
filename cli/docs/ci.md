---
tags: [roadmap-skill, checking]
aliases: [Continuous integration, GitHub Action]
---

# CI

Run `check` (see [Checking your roadmap](checking.md)) on every push or PR.
Pick one of these.

## GitHub Actions, using this repo's action

It runs the version your repo pins, so CI checks with the same rules as
everyone else: the exact version in `package-lock.json`, else a plain semver
range in `package.json`, else the `version` in `roadmap.toml` (in the `dir` you
pass), and only then the action's own version.
It reads only npm's lockfile; with pnpm or yarn it uses the range in
`package.json`, and takes the newest release in it, not the one installed in
`node_modules`.

The action is JavaScript and runs on the Node that the runner has for actions.
It doesn't start npm, and it doesn't set up Node: the `node-version` input is
deprecated and does nothing. See [Where the CLI comes from](#where-the-cli-comes-from).

```yaml
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0                       # only needed for `base`
      - uses: carby/simple-agentic-roadmap-skill@v3
        with:
          dir: roadmap
          base: origin/${{ github.base_ref }}  # PRs only: holds archive/ append-only
```

Run it on `pull_request`, not `pull_request_target`, and give the workflow
`permissions: contents: read`. A pull request can change the pin, and so the
rules it is checked with: review changes to the pin, or set `package:` to an
exact version in the workflow.

The floating `@v3` tag follows new 3.x releases of the action (`@v2` stays
on 2.2.0); the rules it
checks with still come from your pin. See [Upgrading](upgrading.md).

### Where the CLI comes from

The CLI is one file, `roadmap.mjs`, that needs only Node. The action gets the
one for your pinned release in one of two ways:

- **2.0.0 to 3.2.0 are in the action itself.** Each file is the
  `scripts/roadmap.mjs` of that release's `roadmap.zip`, and the action checks
  its sha256 before every run. An exact pin on one of these needs no network
  and no token.
- **A newer release is downloaded from npm's registry** over HTTPS, and only
  that file is unpacked from the package. The package must match the sha512
  checksum in the registry's metadata, and npm's signature over that name,
  version and checksum must be valid for the key that the action carries.
  Anything else stops the run. If npm changes its key, update the action, or
  pass a `roadmap.mjs` of your own (below).

Releases below 2.0.0 can't run.

The signature covers one version, not the list of versions. For a range, the
action trusts the registry's list of what exists, so a range needs the
registry, also when the release it picks is one the action carries. An exact
version is safer. Pin one in your lockfile or `roadmap.toml`, or set
`package:`.

### The `package` input

It takes these, and nothing else that npm would:

| `package:` | What runs |
|---|---|
| `simple-agentic-roadmap-skill`, or with `@<version>`, `@<range>` or `@latest` | that release, found as above |
| a path to a `.tgz`, `.tar.gz` or `.tar` file, or `file:` and the path | the `build/roadmap.mjs` in it, or, for a released tarball from 2.0.0 to 3.2.0, the action's copy of that release |
| a path to a `.mjs` file | that file |

Write a relative path one folder down with `./`, as `./dist/roadmap.mjs`:
without it, it reads as a GitHub `owner/repo`.

A git address, a GitHub `owner/repo`, a URL, a folder or another package's name
is refused. To run a fork, build it (`npm run bundle` in `cli/`) and pass the
`.mjs`.

A local file runs as it is: the action has no signature to check it against.
**A path inside your checkout is code that the pull request controls.** Keep the
file outside it, for instance in `${{ runner.temp }}`.

### A private npm mirror

Set the mirror in the workflow: with `npm_config_registry` in the step's `env`,
or with `actions/setup-node`'s `registry-url` before the action. A mirror that
needs a login takes `registry-url`, with its token in `NODE_AUTH_TOKEN` in the
action step's `env`.

The action reads `npm_config_registry`, then the user's npmrc
(`NPM_CONFIG_USERCONFIG`, or `~/.npmrc`): `registry`, `_authToken`, `_auth`,
`cafile` and `${VAR}` in them. It never reads the repo's `.npmrc`. It doesn't
read npm's global npmrc. An npmrc or `cafile` that lies inside the repo is
ignored, with a warning. The action also doesn't use `username` with `_password`,
`proxy`, `strict-ssl` or `ca`: set `_authToken` or `_auth`, `HTTPS_PROXY` in
the step's `env`, or `cafile` instead.

The mirror must pass on npm's checksums and signatures as they are. A release
without them is refused.

### Offline, or on GitHub Enterprise Server

An exact pin from 2.0.0 to 3.2.0 needs no download. For a newer release without
access to npm or a mirror of it, take `scripts/roadmap.mjs` from the release's
`roadmap.zip`, keep it where your runners can reach it, and pass its path:

```yaml
      - run: unzip -p /opt/roadmap/roadmap.zip roadmap/scripts/roadmap.mjs > "$RUNNER_TEMP/roadmap.mjs"
      - uses: carby/simple-agentic-roadmap-skill@v3
        with:
          package: ${{ runner.temp }}/roadmap.mjs
```

You then move that file yourself when your repo's pin moves.

### Platforms

- The runner must be able to run `node24` actions.
- Alpine containers on arm64 aren't supported.
- On Windows, `base` with a pin below 3.1.1 is refused: those releases start
  `git` by name, and Windows may look for it in the repo first.
- With a pin older than 3.1.1, the runner needs git 2.38 or newer for the
  action to keep git away from a repo planted in one of your folders.

## GitHub Actions without the action, or any other CI

The `npx` commands below run inside your repo and trust what is in it, such as
its `.npmrc` and `node_modules`. The action doesn't.

In a repo that pins the package as a dev dependency, after `npm ci`:

```yaml
      - run: npx --no -- roadmap check
```

The `--no --` keeps npx from installing the unrelated `roadmap` package on npm
if this one is missing.

In a repo that pins it in `roadmap.toml`, name the same version:

```yaml
      - run: npx --yes --package=simple-agentic-roadmap-skill@2.1.0 -- roadmap check
```

`roadmap update` moves the pin in `roadmap.toml` but doesn't touch CI files,
so bump the version here in the same commit.

### When the CI image has no Node

A Python or other non-Node image can't run `npx`. Run the check as its own
job or step on a `node:22` image (or with your CI's Node setup step), so the
rest of the pipeline keeps its image:

```yaml
# GitLab CI; the same shape works in Bitbucket Pipelines
roadmap:
  image: node:22
  script:
    - npm ci
    - npx --no -- roadmap check
```

If the repo has no `package.json`, drop `npm ci` and run the version
`roadmap.toml` pins with `npx --yes --package=simple-agentic-roadmap-skill@<version> -- roadmap check`,
as above.

## GitLab CI

```yaml
roadmap:
  image: node:22
  script:
    - npm ci
    - npx --no -- roadmap check
```

## pre-commit

In `.pre-commit-config.yaml`:

```yaml
  - repo: local
    hooks:
      - id: roadmap
        name: roadmap check
        entry: npx --no -- roadmap check
        language: system
        pass_filenames: false
        files: ^roadmap/
```

---

Related: [Checking your roadmap](checking.md) · [Rule tags](rule-tags.md) · [Home](index.md)
