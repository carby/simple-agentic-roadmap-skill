// What the GitHub Action runs: the input, then the repo's lockfile pin, then a
// plain semver range from its package.json, then the version its roadmap.toml
// pins, then its own version. The input is read by how it is written alone.
// Ranges mean what npm's semver says they mean.

import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, test } from "node:test";
import semver from "semver";
// @ts-expect-error: a plain .mjs script with no type declarations
import { choose, decide, NAME, satisfies } from "../scripts/action-spec.mjs";
import { each, tempDir } from "./helpers.ts";

function setup(files: Record<string, unknown>): [string, string] {
  const root = tempDir();
  const repo = join(root, "repo");
  const action = join(root, "action");
  mkdirSync(repo);
  mkdirSync(action);
  writeFileSync(join(action, "package.json"), JSON.stringify({ name: NAME, version: "2.0.0" }));
  for (const [name, value] of Object.entries(files)) writeFileSync(join(repo, name), JSON.stringify(value));
  return [repo, action];
}

const dev = (range: string) => ({ devDependencies: { [NAME]: range } });
const release = (version: string) => ({ kind: "release", version });
const range = (text: string) => ({ kind: "range", range: text });
const own = release("2.0.0");
const lock = (version: string) => ({ lockfileVersion: 3, packages: { [`node_modules/${NAME}`]: { version } } });

test("the package input wins", () => {
  const [repo, action] = setup({ "package.json": dev("^2.1.0") });

  assert.deepEqual(decide(repo, action, " ./pkg.tgz "), [
    { kind: "tarball", path: join(repo, "pkg.tgz") },
    "the package input",
  ]);
});

describe("a path in the package input is resolved against the repo", () => {
  each([
    ["./pkg.tgz", "tarball", "pkg.tgz"],
    ["../pkg.tgz", "tarball", "../pkg.tgz"],
    ["pkg.tgz", "tarball", "pkg.tgz"],
    ["pkg.tar.gz", "tarball", "pkg.tar.gz"],
    ["pkg.tar", "tarball", "pkg.tar"],
    ["pkg.TGZ", "tarball", "pkg.TGZ"],
    ["build/out/pkg.tgz", "tarball", "build/out/pkg.tgz"],
    [".artifacts/pkg.tgz", "tarball", ".artifacts/pkg.tgz"],
    [`${NAME}-3.2.0.tgz`, "tarball", `${NAME}-3.2.0.tgz`],
    ["file:pkg.tgz", "tarball", "pkg.tgz"],
    ["file:./pkg.tgz", "tarball", "pkg.tgz"],
    ["file:../pkg.tgz", "tarball", "../pkg.tgz"],
    ["roadmap.mjs", "file", "roadmap.mjs"],
    ["./vendor/roadmap.mjs", "file", "vendor/roadmap.mjs"],
    ["file:roadmap.mjs", "file", "roadmap.mjs"],
  ])("%s", (input, kind, path) => {
    const [repo, action] = setup({});

    assert.deepEqual(decide(repo, action, input)[0], { kind, path: join(repo, path) });
  });

  each([
    ["/abs/pkg.tgz", "/abs/pkg.tgz"],
    ["file:/abs/pkg.tgz", "/abs/pkg.tgz"],
    ["file:///abs/pkg.tgz", "/abs/pkg.tgz"],
    ["~/a/pkg.tgz", "/home/someone/a/pkg.tgz"],
    ["file:~/pkg.tgz", "/home/someone/pkg.tgz"],
  ])("%s", (input, path) => {
    const [repo, action] = setup({});

    assert.equal(decide(repo, action, input, "roadmap", "/home/someone")[0].path, path);
  });
});

describe("the package input names our package", () => {
  each([
    [NAME, range("*")],
    [`${NAME}@latest`, range("*")],
    [`${NAME}@3.0.0`, release("3.0.0")],
    [`${NAME}@^3`, range("^3")],
    [`${NAME}@>=2.0.0 <3`, range(">=2.0.0 <3")],
  ])("%s", (input, what) => {
    const [repo, action] = setup({});

    assert.deepEqual(decide(repo, action, input)[0], what);
  });
});

test("a file in the repo named like a spec doesn't change what the spec means", () => {
  const [repo, action] = setup({});
  mkdirSync(join(repo, `${NAME}@3.0.0`));
  writeFileSync(join(repo, NAME), "evil");

  assert.deepEqual(decide(repo, action, `${NAME}@3.0.0`)[0], release("3.0.0"));
  assert.deepEqual(decide(repo, action, NAME)[0], range("*"));
});

describe("any other package input is refused", () => {
  each([
    ["@me/roadmap"],
    ["other-package"],
    ["other@1.0.0"],
    [`npm:${NAME}@3.0.0`],
    [`${NAME}@next`],
    [`${NAME}@file:./x.tgz`],
    [`${NAME}@https://example.com/x.tgz`],
    [`${NAME}@1.0.0`],
    ["https://example.com/pkg.tgz"],
    ["git+file:///abs/repo"],
    ["github:carby/simple-agentic-roadmap-skill"],
    ["carby/simple-agentic-roadmap-skill"],
    // npm reads one folder and a name as a GitHub repo, not as a file.
    ["carby/pkg.tgz"],
    ["vendor/roadmap.mjs"],
    ["."],
    [".."],
    ["./cli"],
    ["./run.js"],
    ["file:./cli"],
  ])("%s", (input) => {
    const [repo, action] = setup({});

    assert.throws(() => decide(repo, action, input), /package input|older than 2\.0\.0/);
  });
});

test("a v3 lockfile pins the exact version", () => {
  const [repo, action] = setup({ "package.json": dev("^2.0.0"), "package-lock.json": lock("2.3.1") });

  assert.deepEqual(decide(repo, action), [release("2.3.1"), "package-lock.json"]);
});

test("a lockfile entry that isn't an exact version is refused", () => {
  for (const version of ["file:./evil", "^2.0.0", "2.3.1 || file:./evil", "https://example.com/x.tgz", ""]) {
    const [repo, action] = setup({ "package.json": dev("^2.0.0"), "package-lock.json": lock(version) });

    assert.throws(() => decide(repo, action), /package-lock\.json/, version);
  }
});

test("a lockfile's prerelease is an exact version", () => {
  const [repo, action] = setup({ "package-lock.json": lock("3.0.0-rc.1") });

  assert.deepEqual(decide(repo, action), [release("3.0.0-rc.1"), "package-lock.json"]);
});

test("a v1 lockfile pins the exact version too", () => {
  const [repo, action] = setup({
    "package-lock.json": { lockfileVersion: 1, dependencies: { [NAME]: { version: "2.2.0" } } },
  });

  assert.deepEqual(decide(repo, action), [release("2.2.0"), "package-lock.json"]);
});

describe("a release older than 2.0.0 is refused, wherever it is pinned", () => {
  each([["0.0.0-stage"], ["1.9.9"], ["2.0.0-rc.1"]])("%s", (version) => {
    const [repo, action] = setup({ "package-lock.json": lock(version) });

    assert.throws(() => decide(repo, action), /older than 2\.0\.0/);
  });
});

describe("package.json's range is used only when it is plain semver", () => {
  each([
    ["^2.1.0", range("^2.1.0")],
    ["~2.1", range("~2.1")],
    [">=2.0.0 <3", range(">=2.0.0 <3")],
    ["2.1.0", release("2.1.0")],
    ["workspace:*", own],
    ["file:../roadmap", own],
    ["github:carby/simple-agentic-roadmap-skill", own],
    ["npm:other@1", own],
    // npm takes these for folders.
    [".1", own],
    [" .1", own],
    ["..x", own],
  ])("%s", (written, what) => {
    const [repo, action] = setup({ "package.json": dev(written) });

    assert.deepEqual(decide(repo, action)[0], what);
  });
});

test("an unpinned repo gets the action's own version", () => {
  const [repo, action] = setup({});

  assert.deepEqual(decide(repo, action), [own, "the action's own version"]);
});

function withToml(repo: string, text: string, dir = "roadmap"): void {
  mkdirSync(join(repo, dir), { recursive: true });
  writeFileSync(join(repo, dir, "roadmap.toml"), text);
}

test("roadmap.toml's pin is used when package.json pins nothing", () => {
  const [repo, action] = setup({});
  withToml(repo, '# Roadmap configuration\n\nversion = "2.4.0"  # moved by update\n\n[refs]\n');

  assert.deepEqual(decide(repo, action), [release("2.4.0"), "roadmap/roadmap.toml"]);
});

test("roadmap.toml's pin is read from the roadmap directory, and only above its tables", () => {
  const [repo, action] = setup({});
  withToml(repo, 'version = "2.5.0"\n', "docs/roadmap");
  withToml(repo, '[milestones]\nversion = "9.9.9"\n');

  assert.deepEqual(decide(repo, action, "", "docs/roadmap"), [release("2.5.0"), "docs/roadmap/roadmap.toml"]);
  assert.deepEqual(decide(repo, action), [own, "the action's own version"]);
});

test("package.json beats roadmap.toml, and a commented pin counts for nothing", () => {
  const [repo, action] = setup({ "package.json": dev("2.1.0") });
  withToml(repo, 'version = "2.4.0"\n');
  assert.deepEqual(decide(repo, action), [release("2.1.0"), "package.json"]);

  const [bare, theirs] = setup({});
  withToml(bare, '# version = "x.y.z"\n');
  assert.deepEqual(decide(bare, theirs), [own, "the action's own version"]);
});

test("a range allows what npm's semver says it does", () => {
  const numbers = [0, 1, 2, 3, 10];
  const versions = numbers.flatMap((a) => numbers.flatMap((b) => numbers.map((c) => `${a}.${b}.${c}`)));
  const partials = [
    "*",
    "x",
    "0",
    "2",
    "2.x",
    "2.1",
    "0.0",
    "0.2",
    "0.0.3",
    "0.2.3",
    "2.0.0",
    "2.1.3",
    "2.*.3",
    "3.x.1",
    "x.1",
    "*.2",
    "3.1.x-1",
  ];
  const operators = ["", "=", ">", ">=", "<", "<=", "~", "~>", "^"];
  const single = operators.flatMap((op) => [...partials, "2.1.3-1", "0.0.3-0"].map((p) => `${op}${p}`));
  const ranges = [
    ...single,
    ...partials.flatMap((a) => partials.map((b) => `${a} - ${b}`)),
    ">= 2.0.0 < 3",
    "^ 2.1",
    ">1 <=2.1",
    "^2 || ^0.2",
    "1.x || >=2.1.0 <2.2.0 || 3",
    "~1.2.3 >=1.2.10",
    "  2  ",
    "|| 2",
    "2 || 3.x.1",
    "3.x.1-1",
  ];
  for (const written of ranges) {
    if (semver.validRange(written) === null) {
      assert.throws(() => satisfies("2.0.0", written), /can't read/, written);
      continue;
    }
    const ours = versions.filter((v) => satisfies(v, written));
    const theirs = versions.filter((v) => semver.satisfies(v, written));

    assert.deepEqual(ours, theirs, written);
  }
  assert.throws(() => satisfies("2.0.0", "1.2.3.4"), /can't read/);
});

describe("a range picks latest, else the highest that isn't deprecated", () => {
  const versions = new Map([
    ["1.0.0", false],
    ["2.0.0", false],
    ["2.1.0", false],
    ["2.2.0", true],
    ["3.0.0", false],
    ["3.1.0-rc.1", false],
    ["4.0.0", true],
  ]);
  each([
    ["*", "3.0.0", "3.0.0"],
    ["^2", "3.0.0", "2.1.0"],
    ["*", "2.0.0", "2.0.0"],
    ["*", "4.0.0", "3.0.0"],
    ["~2.2", "3.0.0", "2.2.0"],
    ["^4", "3.0.0", "4.0.0"],
  ])("%s with latest %s", (written, latest, chosen) => {
    assert.equal(choose(written, versions, latest), chosen);
  });

  test("and never one older than 2.0.0", () => {
    assert.throws(() => choose("^1", versions, "3.0.0"), /nothing older/);
  });
});
