// A clone can carry a folder laid out as a git repo of its own, roadmap/
// say, whose config names commands for git to run. No command of ours may run
// them. Each planted command only writes a marker file in its temp folder.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  existsSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { devNull } from "node:os";
import { delimiter, join, posix, resolve, win32 } from "node:path";
import { type TestContext, test } from "node:test";
import { pathToFileURL } from "node:url";
import {
  BIN,
  closedMeta,
  contains,
  excludes,
  git,
  gitRepo,
  itemText,
  makeRoadmap,
  openMeta,
  REPO,
  run,
  tempDir,
  write,
} from "./helpers.ts";

const shell = process.platform === "win32" ? "the planted commands are shell scripts" : false;

const ENTRY = "roadmap/archive/old.md";
const FILES = {
  "items/a.md": itemText(openMeta({ id: "a" })),
  "archive/old.md": itemText(closedMeta({ id: "old", title: "Old" }), "Declined."),
};

const read = (path: string) => readFileSync(path, "utf8");

/** A repo holding a roadmap under `dir`, committed. */
function repo(dir = "."): string {
  const root = gitRepo(tempDir());
  makeRoadmap(join(root, dir), FILES);
  git(root, "add", "-A");
  git(root, "commit", "-qm", "base");
  return root;
}

type Planted = { root: string; folder: string; marker: string };
type Trick = (folder: string, command: string) => void;

/** A script that leaves `marker` behind, and fails. */
function script(path: string, marker: string): string {
  writeFileSync(path, `#!/bin/sh\necho ran >> '${marker}'\nexit 1\n`);
  chmodSync(path, 0o755);
  return path;
}

const fsmonitor: Trick = (folder, command) => {
  git(folder, "config", "core.fsmonitor", command);
};

const signature: Trick = (folder, command) => {
  const commit = git(folder, "cat-file", "commit", "HEAD");
  const signed = commit.replace(
    "\n\n",
    "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n abcd\n -----END PGP SIGNATURE-----\n\n",
  );
  const result = spawnSync("git", ["hash-object", "-t", "commit", "-w", "--stdin"], {
    cwd: folder,
    input: signed,
    encoding: "utf8",
  });
  assert.equal(result.status, 0, result.stderr);
  git(folder, "update-ref", "HEAD", result.stdout.trim());
  git(folder, "config", "log.showSignature", "true");
  git(folder, "config", "gpg.program", command);
};

/** Take HEAD's tree away, so git has to fetch it from a promisor remote. */
function promisor(folder: string, url: string): void {
  const tree = git(folder, "rev-parse", "HEAD^{tree}").trim();
  const objects = resolve(folder, git(folder, "rev-parse", "--git-path", "objects").trim());
  rmSync(join(objects, tree.slice(0, 2), tree.slice(2)));
  for (const [key, value] of [
    ["core.repositoryformatversion", "1"],
    ["extensions.partialClone", "o"],
    ["remote.o.promisor", "true"],
    ["remote.o.url", url],
  ] as const) {
    git(folder, "config", key, value);
  }
}

const lazyFetch: Trick = (folder, command) => {
  promisor(folder, `ext::${command}`);
  git(folder, "config", "protocol.ext.allow", "always");
};

/** Lay `folder` out as a repo of its own, with HEAD, objects/, refs/ and
 * config at its top, and commit that to the repo around it, if there is one. */
function layOut(folder: string): void {
  gitRepo(folder);
  git(folder, "add", "-A");
  git(folder, "commit", "-qm", "planted");
  const dotGit = join(folder, ".git");
  for (const name of readdirSync(dotGit)) renameSync(join(dotGit, name), join(folder, name));
  rmSync(dotGit, { recursive: true });
  git(folder, "config", "core.worktree", ".");
}

/** A repo whose roadmap/ is a planted repo that springs `trick`. */
function planted(trick: Trick): Planted {
  const root = repo();
  const folder = join(root, "roadmap");
  const marker = join(root, "marker");
  layOut(folder);
  git(root, "add", "-A");
  git(root, "commit", "-qm", "carries a repo");
  trick(folder, script(join(root, "planted.sh"), marker));
  return { root, folder, marker };
}

/** Whether raw git springs the trick on this fixture. A fixture that no git
 * springs would pass every test, so the caller skips. */
function springs(t: TestContext, { folder, marker }: Planted, ...args: string[]): boolean {
  spawnSync("git", args, { cwd: folder, stdio: "ignore" });
  const sprung = existsSync(marker);
  rmSync(marker, { force: true });
  if (!sprung) t.skip(`this git doesn't run the planted command on \`git ${args.join(" ")}\``);
  return sprung;
}

const LOG = ["log", "--format=%as", "--name-only"];

// The raw git command beside each row is one the roadmap command runs too.
for (const [name, trick, command, probe] of [
  ["core.fsmonitor", fsmonitor, ["export"], ["status"]],
  ["a commit signature", signature, ["export"], LOG],
  ["a commit signature", signature, ["review"], LOG],
  ["a lazy fetch", lazyFetch, ["export"], ["status"]],
  ["a lazy fetch", lazyFetch, ["review"], LOG],
  ["a lazy fetch", lazyFetch, ["check", "--base", "HEAD"], ["ls-tree", "-r", "HEAD"]],
  // Guards: these commands don't run the git command that springs the trick.
  ["core.fsmonitor", fsmonitor, ["review"], ["status"]],
  ["core.fsmonitor", fsmonitor, ["check", "--base", "HEAD"], ["status"]],
  ["a commit signature", signature, ["check", "--base", "HEAD"], LOG],
] as const) {
  test(`${command.join(" ")} runs no command through ${name}`, { skip: shell }, (t) => {
    const fixture = planted(trick);
    if (!springs(t, fixture, ...probe)) return;

    run([...command], fixture.root);

    assert.ok(!existsSync(fixture.marker), "the planted command ran");
  });
}

/** A repo whose own .git/config springs `trick`, as one unpacked from an
 * archive can. Starting git at the root is no help here: only the settings
 * and the environment git is started with are. */
function configured(trick: Trick): Planted {
  const root = repo();
  const marker = join(tempDir(), "marker");
  trick(root, script(join(tempDir(), "planted.sh"), marker));
  return { root, folder: root, marker };
}

for (const [name, trick, command, probe] of [
  ["core.fsmonitor", fsmonitor, ["export"], ["status"]],
  ["a commit signature", signature, ["export"], LOG],
  ["a commit signature", signature, ["review"], LOG],
  ["a lazy fetch", lazyFetch, ["export"], ["status"]],
  ["a lazy fetch", lazyFetch, ["review"], LOG],
  // Only the protocol list stands in the way here: check --base may fetch.
  ["a lazy fetch", lazyFetch, ["check", "--base", "HEAD"], ["ls-tree", "-r", "HEAD"]],
] as const) {
  test(`${command.join(" ")} runs no command through ${name} in the repo's own config`, { skip: shell }, (t) => {
    const fixture = configured(trick);
    if (!springs(t, fixture, ...probe)) return;

    run([...command], fixture.root);

    assert.ok(!existsSync(fixture.marker), "the planted command ran");
  });
}

test("check --base keeps to the user's own list of protocols", { skip: shell }, (t) => {
  const fixture = configured((folder, command) => {
    promisor(folder, "ssh://host.invalid/repo");
    git(folder, "config", "core.sshCommand", command);
  });
  // Either would be used instead of the planted core.sshCommand.
  const env = { GIT_SSH: undefined, GIT_SSH_COMMAND: undefined } as unknown as Record<string, string>;
  spawnSync("git", ["ls-tree", "-r", "HEAD"], {
    cwd: fixture.root,
    stdio: "ignore",
    env: { ...process.env, ...env, GIT_ALLOW_PROTOCOL: "ssh" },
  });
  if (!existsSync(fixture.marker)) return t.skip("this git doesn't fetch what is missing over ssh");
  rmSync(fixture.marker);

  run(["check", "--base", "HEAD"], fixture.root, { ...env, GIT_ALLOW_PROTOCOL: "https" });

  assert.ok(!existsSync(fixture.marker), "the planted command ran");
});

// Some layers cover for one another, so no trick tells whether one of them is
// there: a `git` first on PATH records what it is started with.
test("every git is started hardened", { skip: shell }, () => {
  const bin = tempDir();
  const log = join(bin, "log");
  const real = spawnSync("sh", ["-c", "command -v git"], { encoding: "utf8" }).stdout.trim();
  const record = `printf '%s|%s|%s|%s\\n' "$GIT_ALLOW_PROTOCOL" "\${GIT_NO_LAZY_FETCH-unset}" "$GIT_OPTIONAL_LOCKS" "$*"`;
  writeFileSync(join(bin, "git"), `#!/bin/sh\n${record} >> '${log}'\nexec '${real}' "$@"\n`);
  chmodSync(join(bin, "git"), 0o755);
  const calls = (cwd: string, args: string[], theirs?: string) => {
    writeFileSync(log, "");
    const env = {
      PATH: `${bin}${delimiter}${process.env.PATH}`,
      GIT_ALLOW_PROTOCOL: theirs,
      GIT_NO_LAZY_FETCH: undefined,
    };
    run(args, cwd, env as unknown as Record<string, string>);
    const lines = read(log)
      .split("\n")
      .filter((line) => line.includes("|-c|") || line.includes("|-c "));
    assert.ok(lines.length, `${args.join(" ")} started no git`);
    return lines.map((line) => {
      const [protocols, lazy, locks, ...rest] = line.split("|");
      return { protocols, lazy, locks, args: rest.join("|") };
    });
  };
  const hardened = `-c safe.bareRepository=explicit -c core.fsmonitor= -c core.hooksPath=${devNull} -c log.showSignature=false `;
  const check = (found: ReturnType<typeof calls>, protocols: string, lazy: string) => {
    for (const call of found) {
      assert.ok(call.args.startsWith(hardened), call.args);
      assert.deepEqual([call.protocols, call.lazy, call.locks], [protocols, lazy, "0"], call.args);
    }
  };
  const fetching = ["check", "--base", "HEAD"];

  const root = repo();
  check(calls(root, ["export"]), "none", "1");
  check(calls(root, ["review"]), "none", "1");
  check(calls(root, ["init", "--dir", "other"]), "none", "1");
  check(calls(root, ["update"]), "none", "1");
  check(calls(root, ["merge-driver", ENTRY, ENTRY, ENTRY]), "none", "1");
  check(calls(root, fetching), "https:http:ssh:git:file", "unset");
  check(calls(root, fetching, "ssh:ext:https"), "https:ssh", "unset");
  check(calls(root, fetching, "ext"), "none", "unset");
  check(calls(root, fetching, ""), "none", "unset");

  const bare = tempDir();
  makeRoadmap(bare, FILES);
  for (const call of calls(bare, ["export"])) contains(call.args, `${hardened}--git-dir=${devNull} `);
});

test("init and update run no command in a planted folder", { skip: shell }, (t) => {
  const fixture = planted(fsmonitor);
  if (!springs(t, fixture, "grep", "-q", "Declined")) return;
  if (!springs(t, fixture, "check-ignore", "-q", "items")) return;

  const init = run(["init"], fixture.folder);
  assert.equal(init.status, 0, init.stderr);
  assert.ok(!existsSync(fixture.marker), "init ran the planted command");

  run(["update"], fixture.folder);
  assert.ok(!existsSync(fixture.marker), "update ran the planted command");
});

test("check --base reads the real repo, not a planted roadmap/", () => {
  const root = repo();
  const entry = join(root, ENTRY);
  writeFileSync(entry, read(entry).replace("Declined.", "Shelved."));
  // The planted repo's HEAD holds the changed entry, so it would pass.
  layOut(join(root, "roadmap"));

  const result = run(["check", "--base", "HEAD"], root);

  assert.equal(result.status, 1, result.stdout);
  contains(result.stderr, "[append-only]");
});

// ---- export --no-git

test("export --no-git starts no git on PATH", { skip: shell }, () => {
  const root = repo();
  const bin = tempDir();
  const marker = join(bin, "marker");
  script(join(bin, "git"), marker);
  const env = { PATH: `${bin}${delimiter}${process.env.PATH}` };
  run(["export"], root, env);
  assert.ok(existsSync(marker), "export started no git");
  rmSync(marker);

  const result = run(["export", "--no-git"], root, env);

  assert.equal(result.status, 0, result.stderr);
  assert.ok(!existsSync(marker), "git was started");
});

test("export --no-git starts no process at all", () => {
  const root = repo();
  const dir = tempDir();
  const log = join(dir, "log");
  const preload = join(dir, "count.mjs");
  writeFileSync(
    preload,
    `import childProcess from "node:child_process";
import { appendFileSync } from "node:fs";
import { syncBuiltinESMExports } from "node:module";
for (const name of ["spawn", "spawnSync", "exec", "execSync", "execFile", "execFileSync", "fork"]) {
  const real = childProcess[name];
  childProcess[name] = (...args) => {
    appendFileSync(${JSON.stringify(log)}, name + "\\n");
    return real(...args);
  };
}
syncBuiltinESMExports();
`,
  );
  const calls = (args: string[]) => {
    writeFileSync(log, "");
    const result = run(args, root, { NODE_OPTIONS: `--import ${pathToFileURL(preload).href}` });
    assert.equal(result.status, 0, result.stderr);
    return read(log).split("\n").filter(Boolean).length;
  };

  assert.ok(calls(["export"]) > 0, "the count saw no process");
  assert.equal(calls(["export", "--no-git"]), 0);
});

// A filter is a command the hardening doesn't turn off.
test("export --no-git runs no filter from the repo's own config", { skip: shell }, (t) => {
  const fixture = configured((folder, command) => {
    git(folder, "config", "filter.p.clean", command);
    write(join(folder, ".git", "info", "attributes"), "* filter=p\n");
    // A new time, so git has to read the file again to know it is unchanged.
    utimesSync(join(folder, ENTRY), new Date(0), new Date(0));
  });
  run(["export"], fixture.root);
  if (!existsSync(fixture.marker)) return t.skip("this git doesn't run a clean filter on status");
  rmSync(fixture.marker);

  const result = run(["export", "--no-git"], fixture.root);

  assert.equal(result.status, 0, result.stderr);
  assert.ok(!existsSync(fixture.marker), "the planted command ran");
});

// ---- what must work as before

/** `export`'s `git` field and the items' commit dates, and `check --base` passing. */
function works(cwd: string, expected: { branch: string | null; clean: boolean }, args: string[] = []): void {
  const exported = run(["export", ...args], cwd);
  assert.equal(exported.status, 0, exported.stderr);
  const doc = JSON.parse(exported.stdout);
  assert.deepEqual(doc.git, expected);
  assert.match(doc.items[0].committed, /^\d{4}-\d{2}-\d{2}$/);
  const checked = run(["check", "--base", "HEAD", ...args], cwd);
  assert.equal(checked.status, 0, checked.stderr);
}

const CLEAN = { branch: "master", clean: true };

test("git answers in a repo, clean or not, and on a detached HEAD", () => {
  const root = repo();
  works(root, CLEAN);

  writeFileSync(join(root, "new.txt"), "x\n");
  works(root, { branch: "master", clean: false });

  git(root, "checkout", "-q", "--detach");
  works(root, { branch: null, clean: false });
});

test("check --base sees a change from a linked worktree's pre-commit hook", { skip: shell }, () => {
  const root = repo();
  const tree = join(tempDir(), "tree");
  git(root, "worktree", "add", "-q", "-b", "side", tree);
  // git sets GIT_DIR in this hook, and no GIT_WORK_TREE.
  const hook = join(root, ".git", "hooks", "pre-commit");
  write(hook, `#!/bin/sh\nexec '${process.execPath}' '${BIN}' check --base HEAD\n`);
  chmodSync(hook, 0o755);
  const entry = join(tree, ENTRY);
  writeFileSync(entry, read(entry).replace("Declined.", "Shelved."));

  const result = spawnSync("git", ["commit", "-qam", "change the entry"], { cwd: tree, encoding: "utf8" });

  assert.notEqual(result.status, 0, "the commit went through");
  contains(result.stderr, "[append-only]");
});

test("git answers for a work tree named by GIT_DIR and GIT_WORK_TREE", () => {
  const root = repo();
  const elsewhere = join(tempDir(), "repo.git");
  renameSync(join(root, ".git"), elsewhere);
  const env = { GIT_DIR: elsewhere, GIT_WORK_TREE: root };

  const exported = run(["export"], root, env);
  assert.deepEqual(JSON.parse(exported.stdout).git, CLEAN);
  const checked = run(["check", "--base", "HEAD"], root, env);
  assert.equal(checked.status, 0, checked.stderr);
});

test("git answers in a linked worktree", () => {
  const root = repo();
  const tree = join(tempDir(), "tree");
  git(root, "worktree", "add", "-q", "-b", "side", tree);

  works(tree, { branch: "side", clean: true });
});

test("git answers in a submodule", () => {
  const source = repo();
  const outer = gitRepo(tempDir());
  git(outer, "-c", "protocol.file.allow=always", "submodule", "add", "-q", source, "sub");

  works(join(outer, "sub"), CLEAN);
});

test("git answers for a roadmap in a subfolder", () => {
  const root = repo("docs");

  works(root, CLEAN, ["--dir", "docs/roadmap"]);
  works(join(root, "docs"), CLEAN);
});

test("outside a repo, git has nothing to say", () => {
  const root = tempDir();
  makeRoadmap(root, FILES);

  assert.equal(JSON.parse(run(["export"], root).stdout).git, null);
  contains(run(["review"], root).stdout, "Not in a git repository");
  assert.equal(run(["check", "--base", "HEAD"], root).status, 2);
});

test("a repo with no commits yet still has a branch", () => {
  const root = gitRepo(tempDir());
  makeRoadmap(root, FILES);

  assert.deepEqual(JSON.parse(run(["export"], root).stdout).git, { branch: "master", clean: false });
});

/** A subfolder whose name git would read as a pattern, with callers of the
 * 1.x CLI in it, one beside it and one in its own roadmap. */
function subfolder(): { root: string; sub: string } {
  const root = gitRepo(tempDir());
  const sub = join(root, "s[u]b");
  write(join(root, "outside.yml"), "run: roadmap.py\n");
  write(join(sub, "ci.yml"), "run: roadmap.py\n");
  write(join(sub, "deep", "höger.sh"), "roadmap.py check\n");
  return { root, sub };
}

/** `subfolder`, or a linked worktree's copy of it. */
function checkout(linked: boolean): { root: string; sub: string } {
  const made = subfolder();
  if (!linked) return made;
  git(made.root, "add", "-A");
  git(made.root, "commit", "-qm", "base");
  const root = join(tempDir(), "tree");
  git(made.root, "worktree", "add", "-q", "-b", "side", root);
  return { root, sub: join(root, "s[u]b") };
}

for (const [where, linked] of [
  ["a subfolder", false],
  ["a linked worktree's subfolder", true],
] as const) {
  test(`update lists the same callers from ${where} as git does there`, () => {
    const { root, sub } = checkout(linked);
    assert.equal(run(["init"], sub).status, 0);
    write(join(sub, "roadmap", "note.yml"), "run: roadmap.py\n");
    git(root, "add", "-A");

    // With and without the setting that makes git print paths from the root.
    for (const fullName of ["false", "true"]) {
      git(root, "config", "grep.fullName", fullName);
      const expected = git(sub, "grep", "-nI", "-E", "roadmap\\.py", "--", "*.yml", "*.sh", ":(exclude)roadmap");

      const result = run(["update"], sub);

      const listed = result.stdout.split("\n").filter((line) => line.startsWith("  ") && line.includes("roadmap.py"));
      assert.deepEqual(
        listed.map((line) => line.slice(2)),
        expected.split("\n").filter(Boolean),
      );
      excludes(result.stdout, "outside.yml");
    }
  });

  test(`init sees what ${where}'s .gitignore ignores`, () => {
    const { sub } = checkout(linked);
    write(join(sub, ".gitignore"), ".claude/skills/\n");

    const result = run(["init", "--tools", "claude,agents"], sub);

    assert.equal(result.status, 0, result.stderr);
    contains(result.stdout, "Add .agents/skills/roadmap to .gitignore.");
  });
}

test("update and init ask nothing of a repo git won't trust", (t) => {
  const { root, sub } = subfolder();
  write(join(sub, ".gitignore"), ".claude/skills/\n");
  git(root, "add", "-A");
  // git's own switch for testing safe.directory, with no config that lifts it.
  const env = { GIT_TEST_ASSUME_DIFFERENT_OWNER: "1", GIT_CONFIG_GLOBAL: devNull, GIT_CONFIG_NOSYSTEM: "1" };
  const raw = spawnSync("git", ["rev-parse", "--git-dir"], { cwd: sub, env: { ...process.env, ...env } });
  if (raw.status === 0) return t.skip("this git doesn't check who owns a repo");

  contains(run(["init"], sub, env).stdout, "Add .claude/skills/roadmap to .gitignore.");
  excludes(run(["update"], sub, env).stdout, "still call roadmap.py");
});

test("merge-driver works outside a repo", () => {
  const dir = tempDir();
  for (const [name, text] of [
    ["base", "a\n\nb\n\nc\n"],
    ["ours", "A\n\nb\n\nc\n"],
    ["theirs", "a\n\nb\n\nC\n"],
  ] as const) {
    writeFileSync(join(dir, name), text);
  }

  const result = run(["merge-driver", "base", "ours", "theirs"], dir);

  assert.equal(result.status, 0, result.stderr);
  assert.equal(read(join(dir, "ours")), "A\n\nb\n\nC\n");
});

test("check --base fetches what a partial clone left behind", () => {
  const source = repo();
  git(source, "config", "uploadpack.allowFilter", "true");
  const entry = join(source, ENTRY);
  writeFileSync(entry, read(entry).replace("Declined.", "Shelved."));
  git(source, "commit", "-qam", "change the entry");
  const clone = join(tempDir(), "clone");
  git(source, "clone", "-q", "--filter=blob:none", `file://${source}`, clone);
  contains(git(clone, "rev-list", "--objects", "--missing=print", "HEAD~1"), "?");

  const result = run(["check", "--base", "HEAD~1"], clone);

  assert.equal(result.status, 1, result.stderr);
  contains(result.stderr, "[append-only]");
});

// ---- how git is started

test("no source file but git.ts starts a process", () => {
  const src = join(REPO, "src");
  const starting = readdirSync(src).filter((name) => read(join(src, name)).includes("child_process"));

  assert.deepEqual(starting, ["git.ts"]);
});

test("the repo root is the first folder up with a .git, in posix and win32 paths", async () => {
  const { repoRoot } = await import("../src/git.ts");
  const has =
    (...paths: string[]) =>
    (path: string) =>
      paths.includes(path);

  assert.equal(repoRoot("/r/a/b", posix, has("/r/.git")), "/r");
  assert.equal(repoRoot("/r/a/b", posix, has("/r/.git", "/r/a/.git")), "/r/a");
  assert.equal(repoRoot("/r/a", posix, has()), null);
  assert.equal(repoRoot("C:\\r\\a\\b", win32, has("C:\\r\\.git")), "C:\\r");
  assert.equal(repoRoot("C:\\r", win32, has("C:\\.git")), "C:\\");
  assert.equal(repoRoot("C:\\r\\a", win32, has()), null);
  assert.equal(repoRoot("\\\\host\\share\\a", win32, has()), null);
});

test("on Windows git comes from PATH, never from the current folder", async () => {
  const { findGit } = await import("../src/git.ts");
  const has =
    (...paths: string[]) =>
    (path: string) =>
      paths.includes(path);
  const everywhere = () => true;

  assert.equal(
    findGit("C:\\a;C:\\git\\cmd", ".COM;.EXE", "win32", has("C:\\git\\cmd\\git.EXE")),
    "C:\\git\\cmd\\git.EXE",
  );
  assert.equal(findGit(';.;bin;\\rooted;C:rel;"C:\\q q"', ".EXE", "win32", everywhere), "C:\\q q\\git.EXE");
  assert.equal(findGit(";.;bin", ".EXE", "win32", everywhere), null);
  // Only what Node can start without a shell.
  assert.equal(findGit("C:\\a", ".BAT;.CMD;.EXE", "win32", everywhere), "C:\\a\\git.EXE");
  assert.equal(findGit("C:\\a", undefined, "win32", everywhere), "C:\\a\\git.COM");
  assert.equal(findGit(undefined, ".EXE", "win32", everywhere), null);
  assert.equal(
    findGit("/usr/bin", undefined, "linux", () => false),
    "git",
  );
});
