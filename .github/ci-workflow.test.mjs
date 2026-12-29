// What ci.yml itself decides: the `ci` gate, when each job runs, which tests
// it runs, what the append-only check compares with, and what the jobs with a
// sparse checkout get to see. Run from the repo root. The YAML is read as text, and
// anything not found where it is looked for fails.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, describe, test } from "node:test";

const workflow = readFileSync(".github/workflows/ci.yml", "utf8").split("\n");
const scratch = mkdtempSync(join(tmpdir(), "ci-workflow-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const indent = (line) => line.length - line.trimStart().length;

// The lines under lines[at] that are indented more than it, blank ones too.
function under(lines, at) {
  const rest = lines.slice(at + 1);
  const end = rest.findIndex((line) => line.trim() && indent(line) <= indent(lines[at]));
  return end < 0 ? rest : rest.slice(0, end);
}

// The block under the one line that matches.
function block(lines, pattern) {
  const found = lines.flatMap((line, i) => (pattern.test(line) ? [i] : []));
  assert.equal(found.length, 1, `ci.yml: ${found.length} lines match ${pattern}`);
  const body = under(lines, found[0]);
  assert.ok(
    body.some((line) => line.trim()),
    `ci.yml: nothing under ${pattern}`,
  );
  return body;
}

// A block scalar's text, without its indentation.
function text(lines) {
  const width = Math.min(...lines.filter((line) => line.trim()).map(indent));
  return lines.map((line) => line.slice(width)).join("\n");
}

const job = (name) => block(block(workflow, /^jobs:$/), new RegExp(`^  ${name}:$`));

// The steps of a job, each from its `- ` line to the next one.
function step(name, pattern) {
  const steps = [];
  for (const line of block(job(name), /^    steps:$/)) {
    if (/^      - /.test(line)) steps.push([]);
    steps.at(-1)?.push(line);
  }
  const found = steps.filter((lines) => lines.some((line) => pattern.test(line)));
  assert.equal(found.length, 1, `ci.yml: ${found.length} steps of ${name} match ${pattern}`);
  return found[0];
}

// A script the way Actions runs one with `shell: bash`.
function bash(script, env, cwd = scratch) {
  const file = join(scratch, "step.sh");
  writeFileSync(file, script);
  return spawnSync("bash", ["--noprofile", "--norc", "-e", "-o", "pipefail", file], { env, cwd, encoding: "utf8" });
}

describe("the ci gate", () => {
  const gate = job("ci");
  const script = text(block(gate, /^ +run: \|$/));
  const env = block(gate, /^ +env:$/)
    .filter((line) => line.trim())
    .map((line) => {
      const found = /^ +(\w+): \$\{\{ needs\.(\S+) \}\}$/.exec(line);
      assert.ok(found, `ci.yml: the gate's env has a line that isn't from needs: ${line}`);
      return [found[1], found[2]];
    });

  test("needs every job it judges, and always runs", () => {
    assert.ok(gate.includes("    needs: [changes, quick, cli, gui, action]"), "the gate's needs");
    assert.ok(gate.includes("    if: always()"), "the gate's if");
    assert.ok(!script.includes("${{"), "values reach the script through env, never pasted into it");
  });

  // What Actions would hand the step: `results` per job, `areas` from changes.
  function run(results, areas) {
    const values = {};
    for (const [name, path] of env) {
      const [id, kind, output] = path.split(".");
      const known = kind === "result" ? results : areas;
      const key = kind === "result" ? id : output;
      assert.ok(Object.hasOwn(known, key), `ci.yml: the gate reads needs.${path}`);
      values[name] = known[key];
    }
    return bash(script, { PATH: process.env.PATH, ...values });
  }

  const passed = { changes: "success", quick: "success", cli: "success", gui: "success", action: "success" };
  const all = { cli: "true", gui: "true", action: "true" };
  const none = { cli: "false", gui: "false", action: "false" };
  const skipped = { ...passed, cli: "skipped", gui: "skipped", action: "skipped" };

  const table = [
    ["everything needed, everything passed", passed, all, true],
    ["nothing needed, everything skipped", skipped, none, true],
    ["one area needed", { ...skipped, gui: "success" }, { ...none, gui: "true" }, true],
    ["changes failed", { ...skipped, changes: "failure" }, { cli: "", gui: "", action: "" }, false],
    ["changes failed, its outputs written", { ...passed, changes: "failure" }, all, false],
    ["quick failed", { ...passed, quick: "failure" }, all, false],
    ["quick skipped", { ...passed, quick: "skipped" }, all, false],
  ];
  for (const area of ["cli", "gui", "action"]) {
    table.push(
      [`${area} needed but skipped`, { ...passed, [area]: "skipped" }, all, false],
      [`${area} failed`, { ...passed, [area]: "failure" }, all, false],
      [`${area} cancelled`, { ...passed, [area]: "cancelled" }, all, false],
      [`${area} failed though not needed`, { ...skipped, [area]: "failure" }, none, false],
      [`${area} skipped, its area empty`, { ...passed, [area]: "skipped" }, { ...all, [area]: "" }, false],
      [`${area} passed, its area empty`, passed, { ...all, [area]: "" }, false],
    );
  }

  for (const [name, results, areas, ok] of table) {
    test(`${ok ? "passes" : "fails"}: ${name}`, () => {
      const { status, stdout, stderr } = run(results, areas);
      assert.equal(status, ok ? 0 : 1, stdout + stderr);
      for (const id of Object.keys(passed)) assert.match(stdout, new RegExp(`^(::error::)?${id}: `, "m"));
    });
  }
});

// The gate doesn't judge the platforms, so a typo here would switch them off
// with everything green.
describe("when each job runs", () => {
  test("changes hands on every answer of ci-changes.sh", () => {
    const outputs = block(job("changes"), /^    outputs:$/).map((line) => line.trim());
    assert.deepEqual(
      outputs.filter(Boolean),
      ["cli", "gui", "platforms", "action", "green"].map((o) => `${o}: \${{ steps.areas.outputs.${o} }}`),
    );
    const areas = step("changes", /^      - id: areas$/).map((line) => line.trim());
    assert.ok(areas.includes("run: .github/ci-changes.sh"));
  });

  // Without them the lookup fails on every push, and everything runs.
  test("changes can look up the last green run", () => {
    const lines = job("changes").map((line) => line.trim());
    for (const line of ["actions: read", "contents: read", "fetch-depth: 0", "GH_TOKEN: ${{ github.token }}"]) {
      assert.ok(lines.includes(line), `ci.yml: changes has no '${line}'`);
    }
  });

  for (const [name, area] of [
    ["cli", "cli"],
    ["gui", "gui"],
    ["gui-platforms", "platforms"],
    ["action", "action"],
  ]) {
    test(`${name} runs when its area does`, () => {
      const lines = job(name);
      assert.ok(lines.includes("    needs: changes"));
      assert.ok(lines.includes(`    if: needs.changes.outputs.${area} == 'true'`));
    });
  }

  test("gui-delivery runs with the platforms, on master or by hand", () => {
    const lines = job("gui-delivery");
    assert.ok(lines.includes("    needs: [changes, gui, gui-platforms]"));
    const condition = block(lines, /^    if: >-$/).map((line) => line.trim());
    assert.equal(
      condition.join(" ").trim(),
      "needs.changes.outputs.platforms == 'true' && " +
        "((github.event_name == 'push' && github.ref == 'refs/heads/master') || github.event_name == 'workflow_dispatch')",
    );
  });

  test("quick always runs", () => {
    assert.deepEqual(
      job("quick").filter((line) => /^    (if|needs):/.test(line)),
      [],
    );
  });
});

describe("every test file runs", () => {
  test("cli runs all but docs.test.ts, which quick runs", () => {
    const script = text(block(step("cli", /test\/!\(docs\)/), /^ +run: \|$/));
    // A `node` that only prints the files it is given.
    const { status, stdout, stderr } = bash(
      `node() { printf '%s\\n' "$@"; }\n${script}`,
      { PATH: process.env.PATH },
      resolve("cli"),
    );
    assert.equal(status, 0, stderr);
    const ran = stdout.split("\n").filter((line) => line.startsWith("test/"));
    const quick = step("quick", /test\/docs\.test\.ts/).join("\n");
    assert.match(quick, /run: node --test --test-reporter=spec test\/docs\.test\.ts$/m);
    const files = readdirSync("cli/test", { recursive: true }).filter((file) => file.endsWith(".test.ts"));
    assert.deepEqual([...ran, "test/docs.test.ts"].sort(), files.map((file) => `test/${file}`).sort());
  });

  test("quick names every test in .github/", () => {
    const named = step("quick", /name: The tests of CI itself$/)
      .map((line) => line.trim())
      .filter((line) => line.startsWith(".github/"));
    const files = readdirSync(".github").filter((file) => /\.test\./.test(file));
    assert.deepEqual(named.sort(), files.map((file) => `.github/${file}`).sort());
  });
});

// No pull request can show this one: there it compares with the pull
// request's own base.
describe("what the append-only check compares with", () => {
  const pick = step("action", /^ +id: base$/);
  const script = text(block(pick, /^ +run: \|$/));

  test("it gets the pull request's base and the last green run, and the check gets its answer", () => {
    const env = block(pick, /^ +env:$/).map((line) => line.trim());
    assert.ok(env.includes("PR_BASE: ${{ github.event.pull_request.base.sha }}"));
    assert.ok(env.includes("GREEN: ${{ needs.changes.outputs.green }}"));
    const dogfood = step("action", /name: Dogfood roadmap via the action$/).map((line) => line.trim());
    assert.ok(dogfood.includes("base: ${{ steps.base.outputs.ref }}"));
  });

  for (const [name, base, green, ref] of [
    ["a pull request: its base", "abc", "def", "abc"],
    ["a pull request whose lookup failed: its base", "abc", "error", "abc"],
    ["master: the last green run", "", "def", "def"],
    ["no green run: the commit before", "", "none", "HEAD~1"],
    ["a failed lookup: fails", "", "error", null],
    ["no answer: fails", "", "", null],
  ]) {
    test(name, () => {
      const output = join(scratch, "output");
      writeFileSync(output, "");
      const env = { PATH: process.env.PATH, PR_BASE: base, GREEN: green, GITHUB_OUTPUT: output };
      const { status, stdout, stderr } = bash(script, env);
      assert.equal(status, ref === null ? 1 : 0, stdout + stderr);
      assert.equal(readFileSync(output, "utf8"), ref === null ? "" : `ref=${ref}\n`);
    });
  }
});

describe("the sparse checkouts agree with ci-areas.sh", () => {
  const git = (...args) => execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  const tracked = git("ls-files", "-z").split("\0").filter(Boolean);

  const map = new Map();
  function areas(path) {
    if (!map.has(path)) {
      const out = execFileSync(resolve(".github/ci-areas.sh"), {
        input: `${path}\n`,
        encoding: "utf8",
        stdio: ["pipe", "pipe", "ignore"],
      });
      const found = Object.fromEntries(out.trim().split("\n").map((line) => line.split("=")));
      for (const area of ["cli", "gui", "platforms", "action"]) {
        assert.match(found[area] ?? "", /^(true|false)$/, `ci-areas.sh, ${path}: ${area}`);
      }
      map.set(path, found);
    }
    return map.get(path);
  }

  // Kept although the map says the job isn't for them.
  const kept = {
    // platforms' tests read it. A change to it runs the gui job, which does too.
    platforms: ["cli/test/fixtures/json-schema-1.json"],
  };

  // Outside cli/ and gui/, what runs everything does so because the map can't
  // tell what it affects, or because it is CI itself. These jobs don't read
  // it, so their checkouts leave it out.
  const unread = (path) => !/^(cli|gui)\//.test(path) && Object.values(areas(path)).every((v) => v === "true");

  for (const [name, area] of [
    ["cli", "cli"],
    ["gui", "gui"],
    ["gui-platforms", "platforms"],
  ]) {
    test(`${name} has a file if and only if the map says so`, () => {
      const steps = job(name);
      const patterns = block(steps, /^ +sparse-checkout: \|$/)
        .map((line) => line.trim())
        .filter(Boolean);
      assert.ok(
        steps.some((line) => line.trim() === "sparse-checkout-cone-mode: false"),
        `ci.yml: ${name} checks out in cone mode`,
      );

      const clone = join(scratch, name);
      git("clone", "-q", "--no-checkout", ".", clone);
      git("-C", clone, "sparse-checkout", "set", "--no-cone", ...patterns);
      git("-C", clone, "checkout", "-q");
      // The clone has what is committed, so only that can be compared.
      const committed = new Set(git("-C", clone, "ls-files", "-z").split("\0"));
      const files = tracked.filter((path) => committed.has(path));
      assert.ok(files.length > 0, "nothing to compare");

      const exceptions = kept[area] ?? [];
      for (const path of exceptions) assert.ok(files.includes(path), `${path}, an exception, isn't tracked`);
      const wrong = files.flatMap((path) => {
        const wanted = exceptions.includes(path) || (!unread(path) && areas(path)[area] === "true");
        if (existsSync(join(clone, path)) === wanted) return [];
        return [`${path}: ${wanted ? "left out, but the job runs for it" : "checked out, but the job doesn't run for it"}`];
      });
      assert.deepEqual(wrong, []);
    });
  }
});
