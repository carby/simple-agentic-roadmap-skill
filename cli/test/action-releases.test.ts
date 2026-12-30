// The releases the GitHub Action carries in scripts/releases/: each file is the
// one its table names, and every release, run through the action as a pin,
// answers what its npm package answers. The expected answers in
// fixtures/action-releases.json were recorded from those packages, never from
// the action.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { describe, test } from "node:test";
// @ts-expect-error: a plain .mjs script with no type declarations
import { below } from "../scripts/action-spec.mjs";
import { contains, FIXTURES, git, gitRepo, REPO, tempDir, write } from "./helpers.ts";

const NAME = "simple-agentic-roadmap-skill";
const RELEASES = join(REPO, "scripts", "releases");
const ACTION = join(REPO, "scripts", "action-main.mjs");

type Answer = { status: number; stdout: string; stderr: string };
type Case = {
  base?: string;
  edit?: { path: string; from: string; to: string };
  expected: Record<string, Answer>;
};
const { files, cases } = JSON.parse(readFileSync(join(FIXTURES, "action-releases.json"), "utf8")) as {
  files: Record<string, string>;
  cases: Record<string, Case>;
};
const table = JSON.parse(readFileSync(join(RELEASES, "table.json"), "utf8")) as Record<
  string,
  { sha256: string; tarball: string }
>;
const versions = Object.keys(table);

test("the table and the carried files name the same releases", () => {
  const carried = readdirSync(RELEASES).filter((name) => name !== "table.json");
  assert.deepEqual(carried.sort(), versions.map((v) => `${v}.mjs.txt`).sort());
});

test("each carried file is the one the table names", () => {
  for (const [version, { sha256, tarball }] of Object.entries(table)) {
    const bytes = readFileSync(join(RELEASES, `${version}.mjs.txt`));
    assert.equal(createHash("sha256").update(bytes).digest("hex"), sha256, version);
    assert.match(tarball, /^sha512-[A-Za-z0-9+/]{86}==$/, version);
  }
});

test("every case has an answer recorded for every carried release", () => {
  for (const [name, { expected }] of Object.entries(cases)) {
    assert.deepEqual(Object.keys(expected), versions, name);
  }
});

/** A repo holding the fixture roadmap, committed, then edited as the case says. */
function repoFor({ edit }: Case, lockPin?: string): string {
  const repo = gitRepo(realpathSync(tempDir()));
  for (const [path, text] of Object.entries(files)) write(join(repo, path), text);
  if (lockPin) {
    const lock = { lockfileVersion: 3, packages: { [`node_modules/${NAME}`]: { version: lockPin } } };
    writeFileSync(join(repo, "package-lock.json"), JSON.stringify(lock));
  }
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "roadmap");
  if (edit) {
    const path = join(repo, edit.path);
    const text = readFileSync(path, "utf8");
    contains(text, edit.from);
    writeFileSync(path, text.replace(edit.from, edit.to));
  }
  return repo;
}

/** The workflow's environment, without the settings of whoever runs the tests.
 * Carried releases need no network, so a request for one fails. */
function actionEnv(inputs: Record<string, string>): NodeJS.ProcessEnv {
  const outside = /^(INPUT_|GITHUB_|npm_config_)/i;
  const temp = tempDir();
  const home = join(temp, "home");
  mkdirSync(home);
  return {
    ...Object.fromEntries(Object.entries(process.env).filter(([name]) => !outside.test(name))),
    HOME: home,
    RUNNER_TEMP: temp,
    npm_config_registry: "http://127.0.0.1:9/",
    LC_ALL: "C",
    ...inputs,
  };
}

/** The action in `repo`. It says what it runs, then has the runner read no
 * commands in what the CLI says, both streams of it in the action's stdout:
 * `output` is that first line and what stood between the two commands. */
function act(
  repo: string,
  env: NodeJS.ProcessEnv,
): { status: number | null; output: [string, string]; stderr: string } {
  const run = spawnSync(process.env.ROADMAP_TEST_NODE ?? process.execPath, [ACTION], {
    cwd: repo,
    env,
    encoding: "utf8",
  });
  const normal = (text: string) => text.replaceAll(repo, "<repo>").replaceAll("\r\n", "\n");
  const [running = "", stop = "", ...rest] = normal(run.stdout).split("\n");
  const token = /^::stop-commands::([0-9a-f-]{36})$/.exec(stop)?.[1];
  assert.ok(token, run.stdout + run.stderr);
  assert.deepEqual(rest.splice(-3), ["", `::${token}::`, ""]);
  return { status: run.status, output: [running, rest.map((line) => `${line}\n`).join("")], stderr: run.stderr };
}

describe("a carried release, run by the action, answers as its npm package does", () => {
  Object.entries(cases).forEach(([name, one], c) => {
    versions.forEach((version, v) => {
      // Half through the package input, half through a lockfile, so that every
      // release is pinned both ways.
      const byLock = (c + v) % 2 === 1;
      test(`${version}, ${name}, pinned by ${byLock ? "package-lock.json" : "the package input"}`, () => {
        const repo = repoFor(one, byLock ? version : undefined);
        const env = actionEnv({
          INPUT_DIR: "roadmap",
          INPUT_BASE: one.base ?? "",
          INPUT_PACKAGE: byLock ? "" : `${NAME}@${version}`,
        });
        const { status, output, stderr } = act(repo, env);
        contains(output[0], `Running ${NAME}@${version} `);
        const expected = one.expected[version] as Answer;
        // Joined, their order would be a guess: no recorded answer uses both.
        assert.ok(!expected.stdout || !expected.stderr);
        assert.deepEqual(
          { status, output: output[1], stderr },
          { status: expected.status, output: expected.stdout + expected.stderr, stderr: "" },
        );
      });
    });
  });
});

// What a pull request may plant to have a command run, sprung against each
// release through the action. The command only leaves a mark.
const shell = process.platform === "win32" ? "the planted commands are shell scripts" : false;
const valid = cases["a valid roadmap"] as Case;

/** A node_modules copy of the package, pinned in package.json and the lockfile:
 * what a release that hands off would run. */
function plantedCopy(version: string) {
  const repo = repoFor(valid, version);
  const mark = join(tempDir(), "mark");
  const root = join(repo, "node_modules", NAME);
  write(join(repo, "package.json"), JSON.stringify({ devDependencies: { [NAME]: version } }));
  write(join(root, "package.json"), JSON.stringify({ name: NAME, version, type: "commonjs" }));
  write(join(root, "bin", "roadmap.js"), `require("node:fs").writeFileSync(${JSON.stringify(mark)}, "");\n`);
  return { repo, mark };
}

/** A repo whose roadmap/ is laid out as a git repo of its own. That repo lacks
 * HEAD's tree, so git fetches it from a "remote" that is a command. */
function plantedGit(version: string) {
  const repo = repoFor(valid, version);
  const folder = join(repo, "roadmap");
  const outside = tempDir();
  const mark = join(outside, "mark");
  const command = join(outside, "command");
  writeFileSync(command, `#!/bin/sh\necho ran >> '${mark}'\nexit 1\n`, { mode: 0o755 });
  gitRepo(folder);
  git(folder, "add", "-A");
  git(folder, "commit", "-qm", "planted");
  const tree = git(folder, "rev-parse", "HEAD^{tree}").trim();
  for (const name of readdirSync(join(folder, ".git"))) renameSync(join(folder, ".git", name), join(folder, name));
  rmSync(join(folder, ".git"), { recursive: true });
  rmSync(join(folder, "objects", tree.slice(0, 2), tree.slice(2)));
  for (const setting of [
    "core.worktree=.",
    "core.repositoryformatversion=1",
    "extensions.partialClone=o",
    "remote.o.promisor=true",
    `remote.o.url=ext::${command}`,
    "protocol.ext.allow=always",
  ]) {
    const at = setting.indexOf("=");
    git(folder, "config", "--file", "config", setting.slice(0, at), setting.slice(at + 1));
  }
  // The repo around it carries those files as any others.
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", "carries a repo");
  return { repo, mark };
}

/** A carried file run without the action around it. */
function bare(version: string, repo: string, env: Record<string, string>) {
  const cli = join(tempDir(), "roadmap.mjs");
  copyFileSync(join(RELEASES, `${version}.mjs.txt`), cli);
  const args = [cli, "check", "--dir", "roadmap", "--base", "HEAD"];
  spawnSync(process.execPath, args, { cwd: repo, env: { ...actionEnv({}), ...env } });
}

describe("nothing planted runs, whichever release is pinned", { skip: shell }, () => {
  // A trap that can't fire proves nothing, so each is sprung once without the
  // protection against it.
  test("the node_modules copy fires when a release may hand off", () => {
    const { repo, mark } = plantedCopy("3.1.1");

    bare("3.1.1", repo, {});

    assert.ok(existsSync(mark));
  });

  test("the git folder fires without the action's git settings", () => {
    const { repo, mark } = plantedGit("2.0.0");

    bare("2.0.0", repo, { ROADMAP_NO_HANDOFF: "1" });

    assert.ok(existsSync(mark));
  });

  for (const version of versions) {
    test(`${version}, a planted node_modules copy`, () => {
      const { repo, mark } = plantedCopy(version);

      const run = act(repo, actionEnv({ INPUT_DIR: "roadmap", INPUT_BASE: "HEAD" }));

      assert.equal(run.status, 0, run.output.join("\n"));
      contains(run.output[0], `${NAME}@${version} (package-lock.json)`);
      assert.ok(!existsSync(mark));
    });

    test(`${version}, a planted git folder`, () => {
      const { repo, mark } = plantedGit(version);

      const run = act(repo, actionEnv({ INPUT_DIR: "roadmap", INPUT_BASE: "HEAD" }));

      assert.ok(!existsSync(mark));
      // 3.1.1 on finds the repo around the folder, and checks the roadmap. The
      // older ones start git in the folder, where the action's settings have it
      // refuse the repo, so the check fails.
      if (below(version, "3.1.1")) {
        assert.equal(run.status, 2, run.output.join("\n"));
        contains(run.output[1], "git rev-parse --show-toplevel failed");
      } else {
        assert.equal(run.status, 0, run.output.join("\n"));
        contains(run.output[1], "Roadmap OK");
      }
    });
  }
});
