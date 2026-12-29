// Which package the GitHub Action runs: the input, then the repo's lockfile
// pin, then a plain semver range from its package.json, then the version its
// roadmap.toml pins, then its own version. The action installs it in a folder
// of its own, so a path in the input is resolved against the repo.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, test } from "node:test";
import { fileURLToPath } from "node:url";
// @ts-expect-error: a plain .mjs script with no type declarations
import { NAME, resolveSpec } from "../scripts/action-spec.mjs";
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

test("the package input wins", () => {
  const [repo, action] = setup({ "package.json": dev("^2.1.0") });

  assert.deepEqual(resolveSpec(repo, action, " ./pkg.tgz "), [join(repo, "pkg.tgz"), "the package input"]);
});

describe("a path in the package input is resolved against the repo", () => {
  each([
    ["./pkg.tgz", "pkg.tgz"],
    ["../pkg.tgz", "../pkg.tgz"],
    ["./cli", "cli"],
    [".", "."],
    ["..", ".."],
    ["pkg.tgz", "pkg.tgz"],
    ["pkg.tar.gz", "pkg.tar.gz"],
    ["build/out/pkg.tgz", "build/out/pkg.tgz"],
    [".artifacts/pkg.tgz", ".artifacts/pkg.tgz"],
    ["pkg.TGZ", "pkg.TGZ"],
  ])("%s", (input, path) => {
    const [repo, action] = setup({});

    assert.equal(resolveSpec(repo, action, input)[0], join(repo, path));
  });

  each([
    ["file:pkg.tgz", "pkg.tgz"],
    ["file:./pkg.tgz", "pkg.tgz"],
    ["file:../pkg.tgz", "../pkg.tgz"],
  ])("%s", (input, path) => {
    const [repo, action] = setup({});

    assert.equal(resolveSpec(repo, action, input)[0], `file:${join(repo, path)}`);
  });
});

describe("any other package input is left as it is", () => {
  each([
    [`${NAME}@3.0.0`],
    ["@me/roadmap"],
    ["/abs/pkg.tgz"],
    ["file:/abs/pkg.tgz"],
    ["file:///abs/pkg.tgz"],
    ["~/a/pkg.tgz"],
    ["file:~/pkg.tgz"],
    ["https://example.com/pkg.tgz"],
    ["git+file:///abs/repo"],
    ["github:carby/simple-agentic-roadmap-skill"],
    ["carby/simple-agentic-roadmap-skill"],
    // npm reads one folder and a name as a GitHub repo, not as a file.
    ["carby/pkg.tgz"],
  ])("%s", (input) => {
    const [repo, action] = setup({});

    assert.equal(resolveSpec(repo, action, input)[0], input);
  });
});

test("a v3 lockfile pins the exact version", () => {
  const [repo, action] = setup({
    "package.json": dev("^2.0.0"),
    "package-lock.json": { lockfileVersion: 3, packages: { [`node_modules/${NAME}`]: { version: "2.3.1" } } },
  });

  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@2.3.1`, "package-lock.json"]);
});

test("a lockfile entry that isn't an exact version is refused", () => {
  for (const version of ["file:./evil", "^2.0.0", "2.3.1 || file:./evil", "https://example.com/x.tgz", ""]) {
    const [repo, action] = setup({
      "package.json": dev("^2.0.0"),
      "package-lock.json": { lockfileVersion: 3, packages: { [`node_modules/${NAME}`]: { version } } },
    });

    assert.throws(() => resolveSpec(repo, action), /package-lock\.json/, version);
  }
});

test("a lockfile's prerelease is an exact version", () => {
  const [repo, action] = setup({
    "package-lock.json": { lockfileVersion: 3, packages: { [`node_modules/${NAME}`]: { version: "3.0.0-rc.1" } } },
  });

  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@3.0.0-rc.1`, "package-lock.json"]);
});

test("a v1 lockfile pins the exact version too", () => {
  const [repo, action] = setup({
    "package-lock.json": { lockfileVersion: 1, dependencies: { [NAME]: { version: "2.2.0" } } },
  });

  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@2.2.0`, "package-lock.json"]);
});

describe("package.json's range is used only when it is plain semver", () => {
  each([
    ["^2.1.0", `${NAME}@^2.1.0`],
    ["~2.1", `${NAME}@~2.1`],
    [">=2.0.0 <3", `${NAME}@>=2.0.0 <3`],
    ["workspace:*", `${NAME}@2.0.0`],
    ["file:../roadmap", `${NAME}@2.0.0`],
    ["github:carby/simple-agentic-roadmap-skill", `${NAME}@2.0.0`],
    ["npm:other@1", `${NAME}@2.0.0`],
    // npm takes these for folders.
    [".1", `${NAME}@2.0.0`],
    [" .1", `${NAME}@2.0.0`],
    ["..x", `${NAME}@2.0.0`],
  ])("%s", (range, spec) => {
    const [repo, action] = setup({ "package.json": dev(range) });

    assert.equal(resolveSpec(repo, action)[0], spec);
  });
});

test("an unpinned repo gets the action's own version", () => {
  const [repo, action] = setup({});

  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@2.0.0`, "the action's own version"]);
});

function withToml(repo: string, text: string, dir = "roadmap"): void {
  mkdirSync(join(repo, dir), { recursive: true });
  writeFileSync(join(repo, dir, "roadmap.toml"), text);
}

test("roadmap.toml's pin is used when package.json pins nothing", () => {
  const [repo, action] = setup({});
  withToml(repo, '# Roadmap configuration\n\nversion = "2.4.0"  # moved by update\n\n[refs]\n');

  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@2.4.0`, "roadmap/roadmap.toml"]);
});

test("roadmap.toml's pin is read from the roadmap directory, and only above its tables", () => {
  const [repo, action] = setup({});
  withToml(repo, 'version = "2.5.0"\n', "docs/roadmap");
  withToml(repo, '[milestones]\nversion = "9.9.9"\n');

  assert.deepEqual(resolveSpec(repo, action, "", "docs/roadmap"), [`${NAME}@2.5.0`, "docs/roadmap/roadmap.toml"]);
  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@2.0.0`, "the action's own version"]);
});

test("package.json beats roadmap.toml, and a commented pin counts for nothing", () => {
  const [repo, action] = setup({ "package.json": dev("2.1.0") });
  withToml(repo, 'version = "2.4.0"\n');
  assert.deepEqual(resolveSpec(repo, action), [`${NAME}@2.1.0`, "package.json"]);

  const [bare, own] = setup({});
  withToml(bare, '# version = "x.y.z"\n');
  assert.deepEqual(resolveSpec(bare, own), [`${NAME}@2.0.0`, "the action's own version"]);
});

// Printing nothing and exiting 0 would leave the action with no package to run.
test("the script answers from a path with a space, and through a symlink", () => {
  const [repo, action] = setup({});
  const spaced = join(tempDir(), "a folder");
  mkdirSync(spaced);
  const script = join(spaced, "action-spec.mjs");
  copyFileSync(fileURLToPath(new URL("../scripts/action-spec.mjs", import.meta.url)), script);
  const link = join(spaced, "link.mjs");
  symlinkSync(script, link);

  for (const path of [script, link]) {
    const run = spawnSync(process.execPath, [path, repo, action], { encoding: "utf8" });

    assert.equal(run.stdout.trim(), `${NAME}@2.0.0`, path);
  }
});
