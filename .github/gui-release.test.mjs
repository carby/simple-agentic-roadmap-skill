// What gui-release.yml decides: what starts it, which jobs a run gets, what
// the release holds, and that macOS holds nothing up. And that no other
// workflow asks for a macOS runner. Run from the repo root. The scripts that
// pack and attach have tests of their own.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, describe, test } from "node:test";
import { read, text, under } from "./workflow-text.mjs";

const workflows = ".github/workflows";
const release = read(`${workflows}/gui-release.yml`);
const { lines, block, job, steps, step } = release;
const scratch = mkdtempSync(join(tmpdir(), "gui-release-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const code = (body) => body.map((line) => line.trim()).filter((line) => line && !line.startsWith("#"));

// The names of a workflow's jobs. A job written any other way fails.
function jobNames(workflow) {
  return workflow
    .block(workflow.lines, /^jobs:$/)
    .filter((line) => /^ {0,2}[^ #]/.test(line))
    .map((line) => {
      const found = /^ {2}([\w-]+):$/.exec(line);
      assert.ok(found, `${workflow.name}: an unknown spelling of a job: ${line}`);
      return found[1];
    });
}

// Ubuntu and Windows only. A new label is added here, a macOS one never.
const labels = ["ubuntu-latest", "ubuntu-24.04", "ubuntu-22.04", "windows-latest", "windows-2025", "windows-2022"];

// Every label a job can run on: a literal one, or what its matrix gives.
function runners(workflow, id) {
  const body = workflow.job(id);
  const found = body.filter((line) => /runs-on/.test(line) && !line.trim().startsWith("#"));
  assert.equal(found.length, 1, `${workflow.name}, ${id}: ${found.length} runs-on lines`);
  const value = /^ {4}runs-on: (.+)$/.exec(found[0])?.[1];
  assert.ok(value, `${workflow.name}, ${id}: an unknown spelling: ${found[0]}`);
  const key = /^\$\{\{ matrix\.([\w-]+) \}\}$/.exec(value)?.[1];
  if (!key) return [value];
  const pattern = new RegExp(`^ +(?:- )?${key}:(.*)$`);
  const values = workflow.block(body, /^ {6}matrix:$/).flatMap((line) => {
    const rest = pattern.exec(line)?.[1].trim();
    if (rest === undefined) return [];
    const list = /^\[(.*)\]$/.exec(rest);
    return list ? list[1].split(",").map((item) => item.trim()) : [rest];
  });
  assert.ok(values.length > 0, `${workflow.name}, ${id}: the matrix has no ${key}`);
  return values;
}

describe("runners", () => {
  for (const file of readdirSync(workflows).filter((name) => name !== "gui-release.yml")) {
    test(`${file} asks only for Ubuntu and Windows`, () => {
      const workflow = read(`${workflows}/${file}`);
      for (const id of jobNames(workflow)) {
        for (const label of runners(workflow, id)) assert.ok(labels.includes(label), `${file}, ${id}: runs on '${label}'`);
      }
    });
  }

  test("gui-release.yml asks for macOS in the macos job alone", () => {
    assert.deepEqual(Object.fromEntries(jobNames(release).map((id) => [id, runners(release, id)])), {
      check: ["ubuntu-latest"],
      build: ["ubuntu-22.04", "windows-latest"],
      publish: ["ubuntu-latest"],
      macos: ["macos-latest"],
      "attach-macos": ["ubuntu-latest"],
    });
  });
});

test("starts only on a pushed gui-v tag and by hand", () => {
  assert.deepEqual(code(block(lines, /^on:$/)), ["push:", 'tags: ["gui-v*"]', "workflow_dispatch:"]);
});

function needs(id) {
  const value = job(id)
    .map((line) => /^ {4}needs: (.+)$/.exec(line)?.[1])
    .find(Boolean);
  return value ? value.replace(/[[\]]/g, "").split(",").map((item) => item.trim()) : [];
}

const ancestors = (id) => [...new Set(needs(id).flatMap((need) => [need, ...ancestors(need)]))];

// A job's `if`, on one line or folded, or null.
function condition(id) {
  const body = job(id);
  const at = body.findIndex((line) => /^ {4}if:/.test(line));
  if (at < 0) return null;
  const value = body[at].slice("    if:".length).trim();
  return value === ">-" ? code(under(body, at)).join(" ") : value;
}

// The expression as JavaScript. Only what is listed here is understood.
function translate(expression) {
  const token = /\s*('[^']*'|==|!=|&&|\|\||[!(),]|(?:github|needs)(?:\.[\w-]+)+|cancelled|startsWith)\s*/y;
  let js = "";
  while (token.lastIndex < expression.length) {
    const rest = expression.slice(token.lastIndex);
    const found = token.exec(expression);
    assert.ok(found, `gui-release.yml: can't translate '${rest}'`);
    const [, part] = found;
    if (part === "==" || part === "!=") js += `${part}=`;
    else if (/^(github|needs)\./.test(part)) {
      const [root, ...path] = part.split(".");
      js += root + path.map((key) => `[${JSON.stringify(key)}]`).join("");
    } else js += part;
  }
  return new Function("github", "needs", "cancelled", "startsWith", `return Boolean(${js});`);
}

// Whether Actions would start the job. An `if` with no status function in it
// has `success()` in front: everything upstream must have succeeded.
function starts(id, github, results, stopped = false) {
  const expression = condition(id);
  const succeeded = () => !stopped && ancestors(id).every((need) => results[need] === "success");
  if (expression === null) return succeeded();
  const value = translate(expression)(
    github,
    Object.fromEntries(needs(id).map((need) => [need, { result: results[need] }])),
    () => stopped,
    (string, start) => string.startsWith(start),
  );
  return /\b(success|failure|always|cancelled)\(/.test(expression) ? value : value && succeeded();
}

const context = (event, ref) => ({
  event_name: event,
  ref,
  ref_name: ref.replace(/^refs\/(heads|tags)\//, ""),
  ref_type: ref.startsWith("refs/tags/") ? "tag" : "branch",
  token: "token",
});

const pushed = context("push", "refs/tags/gui-v1.2.3");
const onTag = context("workflow_dispatch", "refs/tags/gui-v1.2.3");
const onBranch = context("workflow_dispatch", "refs/heads/ci/macos-beta");

describe("which jobs a run gets", () => {
  // `outcomes` says how a job ends if it starts: success unless named.
  function run(github, outcomes = {}, stopped = false) {
    const results = {};
    for (const id of ["check", "build", "publish", "macos", "attach-macos"]) {
      results[id] = starts(id, github, results, stopped && id === "attach-macos") ? (outcomes[id] ?? "success") : "skipped";
    }
    return Object.keys(results).filter((id) => results[id] !== "skipped");
  }

  const all = ["check", "build", "publish", "macos", "attach-macos"];
  const table = [
    ["a pushed tag", pushed, {}, all],
    ["a pushed tag, macos failed", pushed, { macos: "failure" }, ["check", "build", "publish", "macos"]],
    ["a pushed tag, no macOS runner", pushed, { macos: "cancelled" }, ["check", "build", "publish", "macos"]],
    ["a pushed tag, publish failed", pushed, { publish: "failure" }, ["check", "build", "publish", "macos"]],
    ["a pushed tag, a build failed", pushed, { build: "failure" }, ["check", "build", "macos"]],
    ["by hand on a tag", onTag, {}, ["check", "macos", "attach-macos"]],
    ["by hand on a tag, macos failed", onTag, { macos: "failure" }, ["check", "macos"]],
    ["by hand on a tag, no macOS runner", onTag, { macos: "cancelled" }, ["check", "macos"]],
    ["by hand on a branch", onBranch, {}, ["check", "macos"]],
    ["by hand on a branch named like a tag", context("workflow_dispatch", "refs/heads/gui-v1.2.3"), {}, ["check", "macos"]],
    ["by hand on a CLI tag", context("workflow_dispatch", "refs/tags/v3.1.0"), {}, ["check", "macos"]],
  ];
  for (const [name, github, outcomes, jobs] of table) {
    test(name, () => assert.deepEqual(run(github, outcomes), jobs));
  }

  test("a cancelled run attaches nothing", () => {
    assert.ok(!run(pushed, {}, true).includes("attach-macos"));
  });

  // Each on its own condition, not only because the job before it was skipped.
  for (const id of ["build", "publish"]) {
    test(`${id} is for a pushed tag, whatever its needs did`, () => {
      const results = { check: "success", build: "success" };
      assert.equal(starts(id, pushed, results), true);
      assert.equal(starts(id, onTag, results), false);
      assert.equal(starts(id, onBranch, results), false);
    });
  }
});

// The `run: |` scripts of a job's steps.
const scripts = (id) =>
  steps(id).flatMap((body) => (body.some((line) => /^ +run: \|$/.test(line)) ? [text(block(body, /^ +run: \|$/))] : []));

// An `env:` block at this depth, its `github` values filled in.
function env(body, depth, values) {
  return Object.fromEntries(
    code(block(body, new RegExp(`^ {${depth}}env:$`))).map((line) => {
      const [, key, expression] = /^(\w+): \$\{\{ (.+) \}\}$/.exec(line) ?? [];
      assert.ok(key && Object.hasOwn(values, expression), `gui-release.yml: an env line the test can't fill in: ${line}`);
      return [key, values[expression]];
    }),
  );
}

// A script the way Actions runs one with no `shell:`.
function bash(script, values, cwd) {
  const file = join(scratch, "step.sh");
  writeFileSync(file, script);
  return spawnSync("bash", ["-e", file], { env: { PATH: process.env.PATH, ...values }, cwd, encoding: "utf8" });
}

describe("check's script", () => {
  const repo = join(scratch, "repo");
  mkdirSync(join(repo, "gui"), { recursive: true });
  writeFileSync(join(repo, "gui/Cargo.toml"), '[package]\nname = "roadmap-gui"\nversion = "1.2.3"\n');
  const [script] = scripts("check");

  for (const [name, event, ref, version, prerelease] of [
    ["a pushed tag", "push", "refs/tags/gui-v1.2.3", "1.2.3", "false"],
    ["a trial tag", "push", "refs/tags/gui-v1.2.3-rc.1", "1.2.3-rc.1", "true"],
    ["a trial tag by hand", "workflow_dispatch", "refs/tags/gui-v1.2.3-rc.1", "1.2.3-rc.1", "true"],
    ["a wrong tag", "push", "refs/tags/gui-v1.2.4", null],
    ["a wrong tag by hand", "workflow_dispatch", "refs/tags/gui-v1.2.4", null],
    ["a branch with a slash", "workflow_dispatch", "refs/heads/ci/macos-beta", "1.2.3", "false"],
    ["a branch named like a tag", "workflow_dispatch", "refs/heads/gui-v9", "1.2.3", "false"],
  ]) {
    test(name, () => {
      const output = join(scratch, "output");
      writeFileSync(output, "");
      const values = Object.fromEntries(Object.entries(context(event, ref)).map(([k, v]) => [`github.${k}`, v]));
      const body = step("check", /^ +- id: check$|^ +id: check$/);
      const { status, stdout, stderr } = bash(script, { ...env(body, 8, values), GITHUB_OUTPUT: output }, repo);
      assert.equal(status, version === null ? 1 : 0, stdout + stderr);
      assert.equal(
        readFileSync(output, "utf8"),
        version === null ? "" : `version=${version}\nbinary_version=1.2.3\nprerelease=${prerelease}\n`,
      );
    });
  }
});

describe("what publish releases", () => {
  const linux = "roadmap-gui-1.2.3-linux-x86_64.tar.gz";
  const windows = "roadmap-gui-1.2.3-windows-x86_64.zip";
  const macos = "roadmap-gui-1.2.3-macos-arm64.tar.gz";
  const [checksums, notes] = scripts("publish");
  const values = {
    "github.token": "token",
    "github.ref_name": "gui-v1.2.3",
    "needs.check.outputs.version": "1.2.3",
    "needs.check.outputs.prerelease": "false",
  };
  const jobEnv = env(job("publish"), 4, values);

  for (const [name, files, ok] of [
    ["the Linux and Windows archives", [linux, windows], true],
    ["a macOS archive too", [linux, windows, macos], false],
    ["only Linux", [linux], false],
    ["only Windows", [windows], false],
    ["nothing", [], false],
    ["a hidden file too", [linux, windows, ".extra"], false],
    ["another version", [linux, windows.replace("1.2.3", "1.2.2")], false],
  ]) {
    test(`${ok ? "takes" : "refuses"} ${name}`, () => {
      const dist = mkdtempSync(join(scratch, "dist-"));
      for (const file of files) writeFileSync(join(dist, file), file);
      const { status, stdout, stderr } = bash(checksums, jobEnv, dist);
      assert.equal(status, ok ? 0 : 1, stdout + stderr);
      if (!ok) return assert.ok(!readdirSync(dist).includes("SHA256SUMS"));
      const sum = (file) => `${createHash("sha256").update(file).digest("hex")}  ${file}\n`;
      assert.equal(readFileSync(join(dist, "SHA256SUMS"), "utf8"), sum(linux) + sum(windows));
    });
  }

  test("the notes call macOS a beta with a checksum file of its own", () => {
    const dir = mkdtempSync(join(scratch, "notes-"));
    const { status, stderr } = bash(notes, { ...jobEnv, GITHUB_REPOSITORY: "o/r" }, dir);
    assert.equal(status, 0, stderr);
    assert.equal(stderr, "", "the heredoc ran a command");
    const written = readFileSync(join(dir, "notes.md"), "utf8");
    assert.match(written, /is a beta/);
    assert.match(written, /SHA256SUMS-macos/);
  });
});

// The one value of `key` in these lines.
function value(body, key) {
  const found = code(body).flatMap((line) => (line.startsWith(`${key}: `) ? [line.slice(key.length + 2)] : []));
  assert.equal(found.length, 1, `gui-release.yml: ${found.length} lines with ${key}`);
  return found[0];
}

describe("macOS holds nothing up", () => {
  test("publish needs neither macOS job, nor does anything upstream of it", () => {
    assert.deepEqual(needs("publish"), ["check", "build"]);
    assert.deepEqual(needs("build"), ["check"]);
    assert.deepEqual(needs("check"), []);
    assert.deepEqual(needs("macos"), ["check"]);
  });

  test("publish downloads the builds and not the macOS artifact", () => {
    const pattern = value(step("publish", /download-artifact/), "pattern");
    const glob = new RegExp(`^${pattern.split("*").map((part) => part.replace(/[.\\+?^${}()|[\]]/g, "\\$&")).join(".*")}$`);
    const beta = value(step("macos", /upload-artifact/), "name");
    assert.equal(beta, "macos-beta");
    assert.doesNotMatch(beta, glob);
    assert.match(value(step("build", /upload-artifact/), "name").replace("${{ matrix.name }}", "linux-x86_64"), glob);
    assert.equal(value(step("attach-macos", /download-artifact/), "name"), beta);
  });

  test("attach-macos runs one at a time per tag, and never cancels", () => {
    assert.deepEqual(code(block(job("attach-macos"), /^ {4}concurrency:$/)), [
      "group: attach-macos-${{ github.ref }}",
      "cancel-in-progress: false",
    ]);
  });

  test("only publish and attach-macos can write", () => {
    assert.deepEqual(code(block(lines, /^permissions:$/)), ["contents: read"]);
    const writers = jobNames(release).filter((id) => job(id).some((line) => /^ +permissions:/.test(line)));
    assert.deepEqual(writers, ["publish", "attach-macos"]);
    for (const id of writers) assert.deepEqual(code(block(job(id), /^ {4}permissions:$/)), ["contents: write"]);
  });

  test("macos has a time limit and saves no cache, as build", () => {
    for (const id of ["build", "macos"]) {
      assert.equal(value(job(id), "timeout-minutes"), "30");
      assert.equal(value(step(id, /rust-cache/), "save-if"), "false");
    }
  });
});

// Without these, an untested build would be attached.
test("macos tests before it builds, and no failure is let through", () => {
  const runs = steps("macos").flatMap((body) => {
    const name = /^ +- name: (.+)$/.exec(body[0])?.[1];
    const run = body.map((line) => /^ +(?:- )?run: (.+)$/.exec(line)?.[1]).find(Boolean);
    return run ? [run === "|" ? name : run] : [];
  });
  assert.deepEqual(runs, [
    "rustup toolchain install",
    "cargo test --locked",
    "cargo build --release --locked",
    "The binary runs and reports the version",
    "../.github/gui-pack.sh",
  ]);
  assert.ok(!code(lines).some((line) => /continue-on-error/.test(line)));
  assert.ok(!steps("macos").flat().some((line) => /^ +(- )?if:/.test(line)), "a step of macos has a condition");
});

test("attach-macos passes on the archive that gui-pack.sh made", () => {
  const dir = mkdtempSync(join(scratch, "attach-"));
  const version = "1.2.3-rc.1";
  const values = {
    "github.token": "token",
    "github.ref_name": `gui-v${version}`,
    "needs.check.outputs.version": version,
    "needs.check.outputs.binary_version": "1.2.3",
  };
  // macos, up to its artifact.
  const macosEnv = Object.fromEntries(
    code(block(job("macos"), /^ {4}env:$/)).map((line) => {
      const [, key, value] = /^(\w+): (.+)$/.exec(line);
      const expression = /^\$\{\{ (.+) \}\}$/.exec(value)?.[1];
      if (expression) assert.ok(Object.hasOwn(values, expression), `gui-release.yml: can't fill in ${line}`);
      return [key, expression ? values[expression] : value];
    }),
  );
  mkdirSync(join(dir, "gui/target/release"), { recursive: true });
  writeFileSync(join(dir, "gui/target/release/roadmap-gui"), "binary");
  writeFileSync(join(dir, "LICENSE"), "licence");
  const packed = spawnSync("bash", [resolve(".github/gui-pack.sh")], {
    env: { PATH: process.env.PATH, RUNNER_OS: "macOS", GITHUB_REPOSITORY: "o/r", ...macosEnv },
    cwd: join(dir, "gui"),
    encoding: "utf8",
  });
  assert.equal(packed.status, 0, packed.stderr);
  const made = readdirSync(join(dir, "gui/dist"));
  assert.equal(made.length, 1);

  const body = step("attach-macos", /gui-attach\.sh/);
  const run = body.map((line) => /^ +run: (.+)$/.exec(line)?.[1]).find(Boolean);
  assert.equal(value(step("attach-macos", /download-artifact/), "path"), "dist");
  assert.equal(value(step("macos", /upload-artifact/), "path"), "gui/dist/*");
  mkdirSync(join(dir, ".github"));
  writeFileSync(join(dir, ".github/gui-attach.sh"), '#!/bin/sh\necho "$TAG $GH_TOKEN $*"\n', { mode: 0o755 });
  const { status, stdout, stderr } = bash(run, env(job("attach-macos"), 4, values), dir);
  assert.equal(status, 0, stderr);
  assert.equal(stdout, `gui-v${version} token dist/${made[0]}\n`);
});

// A GUI release must never become the repo's latest, which serves the CLI's
// roadmap.zip, nor a trial look like a release.
for (const prerelease of ["false", "true"]) {
  test(`publish creates a draft, then publishes it, never as latest (prerelease ${prerelease})`, () => {
    const dir = mkdtempSync(join(scratch, "publish-"));
    mkdirSync(join(dir, "dist"));
    writeFileSync(join(dir, "dist/a"), "");
    const values = {
      "github.token": "token",
      "github.ref_name": "gui-v1.2.3",
      "needs.check.outputs.version": "1.2.3",
      "needs.check.outputs.prerelease": prerelease,
    };
    const script = text(block(step("publish", /name: Create the release/), /^ +run: \|$/));
    const { status, stdout, stderr } = bash(
      `gh() { printf '[%s]' "$@"; echo; }\n${script}`,
      { ...env(job("publish"), 4, values), GITHUB_REPOSITORY: "o/r" },
      dir,
    );
    assert.equal(status, 0, stderr);
    const calls = stdout.trim().split("\n").map((line) => line.slice(1, -1).split("]["));
    assert.equal(calls.length, 2);
    assert.deepEqual(calls[0].slice(0, 4), ["release", "create", "gui-v1.2.3", "dist/a"]);
    for (const flag of ["--draft", "--latest=false", "--verify-tag"]) assert.ok(calls[0].includes(flag), flag);
    assert.equal(calls[0].includes("--prerelease"), prerelease === "true");
    assert.deepEqual(calls[1], ["release", "edit", "gui-v1.2.3", "--repo", "o/r", "--draft=false", "--latest=false"]);
  });
}

test("the scripts keep LF on the Windows runner", () => {
  for (const file of ["gui-pack.sh", "gui-attach.sh"]) {
    const { stdout } = spawnSync("git", ["check-attr", "eol", `.github/${file}`], { encoding: "utf8" });
    assert.equal(stdout, `.github/${file}: eol: lf\n`);
  }
});
