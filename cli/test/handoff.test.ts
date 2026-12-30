// A global `roadmap` hands off to the copy the repo's package.json pins, and
// to nothing else: not without a pin, not to a copy above the repo or its git
// root, not to itself, and never twice.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { closeSync, existsSync, mkdirSync, openSync, realpathSync, rmSync, writeFileSync, writeSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { handoffNotice, localInstall, NO_HANDOFF } from "../src/handoff.ts";
import { VERSION } from "../src/model.ts";
import { PACKAGE_NAME } from "../src/package.ts";
import { BIN, contains, excludes, REPO, run, tempDir } from "./helpers.ts";

/** A repo whose package.json lists the package if `pin`, with a fake local
 * copy in node_modules that prints a marker and exits 7. */
function repo(pin = true): string {
  const root = tempDir();
  const deps = pin ? { devDependencies: { [PACKAGE_NAME]: "^2.0.0" } } : {};
  writeFileSync(join(root, "package.json"), JSON.stringify({ name: "x", ...deps }));
  const bin = join(root, "node_modules", PACKAGE_NAME, "bin");
  mkdirSync(bin, { recursive: true });
  writeFileSync(
    join(bin, "roadmap.js"),
    `console.log("local copy", process.argv.slice(2).join(" "), process.env.${NO_HANDOFF}); process.exitCode = 7;\n`,
  );
  return root;
}

/** Empty, so a test that expects a hand-off gets one even when the suite runs
 * with the variable set. */
const HAND_OFF = { [NO_HANDOFF]: "" };

const copy = (root: string) => join(realpathSync(root), "node_modules", PACKAGE_NAME);

const notice = (root: string, version: string) =>
  `roadmap: handing off to ${PACKAGE_NAME} ${version} in ${copy(root)}, which package.json pins\n`;

test("a pinned local copy runs instead, with the same arguments and exit code", () => {
  const root = repo();
  mkdirSync(join(root, "sub"));
  const result = run(["--version"], join(root, "sub"), HAND_OFF);
  assert.equal(result.status, 7);
  contains(result.stdout, "local copy --version 1");
});

test("no hand-off when the environment says so", () => {
  const result = run(["--version"], repo(), { [NO_HANDOFF]: "1" });
  assert.equal(result.status, 0);
  excludes(result.stdout, "local copy");
});

test("no hand-off when package.json doesn't list the package", () => {
  const result = run(["--version"], repo(false), HAND_OFF);
  assert.equal(result.status, 0);
  excludes(result.stdout, "local copy");
});

test("no hand-off to a copy above the nearest package.json", () => {
  const outer = repo();
  const inner = join(outer, "app");
  mkdirSync(inner);
  writeFileSync(join(inner, "package.json"), JSON.stringify({ name: "app" }));
  assert.equal(localInstall(inner), null);
  excludes(run(["--version"], inner, HAND_OFF).stdout, "local copy");
});

test("no hand-off to a copy above the git root", () => {
  // A monorepo whose package.json sits in a subfolder, inside a home directory
  // that pins the package: running at the repo's root must not find the home's.
  const outer = repo();
  const inner = join(outer, "monorepo");
  mkdirSync(join(inner, ".git"), { recursive: true });
  mkdirSync(join(inner, "docs"));
  assert.equal(localInstall(inner), null);
  assert.equal(localInstall(join(inner, "docs")), null);
  excludes(run(["--version"], inner, HAND_OFF).stdout, "local copy");
});

test("no hand-off to this package itself", () => {
  assert.equal(localInstall(REPO, REPO), null);
  const root = repo();
  assert.equal(localInstall(root, join(root, "node_modules", PACKAGE_NAME)), null);
  assert.equal(localInstall(root), join(root, "node_modules", PACKAGE_NAME, "bin", "roadmap.js"));
});

test("a hand-off says so in one line on stderr, before the copy's output", () => {
  const root = repo();
  writeFileSync(join(copy(root), "package.json"), JSON.stringify({ version: VERSION }));
  writeFileSync(join(copy(root), "bin", "roadmap.js"), `console.error("copy"); console.log('{"ok":true}');\n`);

  const result = run(["export"], root, HAND_OFF);

  assert.equal(result.stderr, `${notice(root, VERSION)}copy\n`);
  assert.deepEqual(JSON.parse(result.stdout), { ok: true });
});

for (const [name, manifest, version] of [
  ["a pre-release", '{"version":"4.0.0-beta.1"}', "4.0.0-beta.1"],
  ["no package.json", null, "(unknown version)"],
  ["a package.json that won't parse", "{", "(unknown version)"],
  ["a package.json that is null", "null", "(unknown version)"],
  ["no version", "{}", "(unknown version)"],
  ["a version that is no string", '{"version":["3.1.0"]}', "(unknown version)"],
  ["a version with a newline", '{"version":"3.1.0\\n"}', "(unknown version)"],
  ["a very long number", `{"version":"${"9".repeat(60)}.0.0"}`, "(unknown version)"],
  ["a very long version", `{"version":"3.1.0-${"a".repeat(60)}"}`, "(unknown version)"],
] as const) {
  test(`the notice with ${name} names ${version}`, () => {
    const root = repo();
    if (manifest !== null) writeFileSync(join(copy(root), "package.json"), manifest);

    // Not run: Node itself can't load a copy under some of these.
    assert.equal(`${handoffNotice(join(copy(root), "bin", "roadmap.js"))}\n`, notice(root, version));
  });
}

test("control characters in the copy's path stay out of the notice", () => {
  const odd = "a\u001bb\nc\u009bd\u202ee\u2028f\u2029g";
  const line = handoffNotice(join(tempDir(), odd, "bin", "roadmap.js"));

  contains(line, "a?b?c?d?e?f?g");
  assert.doesNotMatch(line, /[\p{C}\p{Zl}\p{Zp}]/u);
});

const full = existsSync("/dev/full") ? false : "needs /dev/full";

test("a notice that can't be written doesn't stop the hand-off", { skip: full }, (t) => {
  const root = repo();
  const stderr = openSync("/dev/full", "w");
  t.after(() => closeSync(stderr));
  assert.throws(() => writeSync(stderr, "x"), /ENOSPC/);

  const result = spawnSync(process.env.ROADMAP_TEST_NODE ?? process.execPath, [BIN, "--version"], {
    cwd: root,
    encoding: "utf8",
    env: { ...process.env, ...HAND_OFF },
    stdio: ["ignore", "pipe", stderr],
  });

  assert.equal(result.status, 7);
  contains(result.stdout, "local copy");
});

test("no notice without a hand-off, and an empty variable skips none", () => {
  assert.equal(run(["--version"], repo(false), HAND_OFF).stderr, "");
  assert.equal(run(["--version"], repo(), { [NO_HANDOFF]: "1" }).stderr, "");
  const empty = run(["--version"], repo(), HAND_OFF);
  contains(empty.stdout, "local copy");
  contains(empty.stderr, "roadmap: handing off to ");
});

test("the variable and export --no-git together run nothing of the repo's copy", () => {
  const root = repo();
  const marker = join(root, "marker");
  writeFileSync(
    join(copy(root), "bin", "roadmap.js"),
    `require("node:fs").writeFileSync(${JSON.stringify(marker)}, "ran");\n`,
  );
  mkdirSync(join(root, "roadmap", "items"), { recursive: true });
  run(["export", "--no-git"], root, HAND_OFF);
  assert.ok(existsSync(marker), "the copy did not run without the variable");
  rmSync(marker);

  const result = run(["export", "--no-git"], root, { [NO_HANDOFF]: "1" });

  assert.equal(result.status, 0, result.stdout);
  assert.equal(result.stderr, "");
  assert.ok(!existsSync(marker), "the copy ran");
});
