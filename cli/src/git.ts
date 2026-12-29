/** Everything that asks git, and the only place that starts it: `check
 * --base`'s append-only rule, the last commit to each item, which `review`
 * counts as a touch, the searches `init` and `update` make, and the merge
 * driver's merge.
 *
 * A clone can carry a folder laid out as a git repo of its own, whose config
 * names commands for git to run. So git never looks for a repo from the
 * folder asked about, and is started with most of the settings that run
 * commands turned off. */

import { type SpawnSyncReturns, spawnSync } from "node:child_process";
import { existsSync, realpathSync, statSync } from "node:fs";
import { devNull } from "node:os";
import * as path from "node:path";
import { entriesStart, type Item, Problem, type Roadmap, UsageError } from "./model.ts";
import { exists, join, relpath, resolve } from "./pathlib.ts";
import { Day, readText, splitlines, universal } from "./py.ts";

/** On every call. `-c` beats whatever a repo's config says. */
const HARDENING = [
  "safe.bareRepository=explicit",
  "core.fsmonitor=",
  `core.hooksPath=${devNull}`,
  "log.showSignature=false",
].flatMap((setting) => ["-c", setting]);

/** What `check --base` may fetch over. Never `ext::`, which runs a command. */
const FETCH_PROTOCOLS = ["https", "http", "ssh", "git", "file"];

const isFile = (file: string): boolean => {
  try {
    return statSync(file).isFile();
  } catch {
    return false;
  }
};

/** The git to start. Windows looks for a bare `git` in the current folder
 * first, so there it is the full path of the first one on PATH, skipping
 * empty and relative entries. Only .com and .exe files: Node can't start a
 * script without a shell. Null when there is none. */
export function findGit(
  paths: string | undefined,
  pathext: string | undefined,
  platform: NodeJS.Platform = process.platform,
  exists: (file: string) => boolean = isFile,
): string | null {
  if (platform !== "win32") return "git";
  const extensions = (pathext || ".COM;.EXE").split(";").filter((e) => /^\.(com|exe)$/i.test(e));
  for (const entry of (paths ?? "").split(";")) {
    const dir = entry.replaceAll('"', "");
    // A drive and a root, or a share: `\bin` and `C:bin` depend on where we are.
    if (!/^([a-z]:[\\/]|[\\/]{2})/i.test(dir)) continue;
    const found = extensions.map((e) => path.win32.join(dir, `git${e}`)).find(exists);
    if (found) return found;
  }
  return null;
}

/** The first folder with a `.git`, a folder or a file, walking up from
 * `from`, an absolute path with symlinks followed. */
export function repoRoot(
  from: string,
  { dirname, join }: Pick<typeof path, "dirname" | "join"> = path,
  exists: (file: string) => boolean = existsSync,
): string | null {
  for (let dir = from; ; dir = dirname(dir)) {
    if (exists(join(dir, ".git"))) return dir;
    if (dirname(dir) === dir) return null;
  }
}

/** Where to start git for a question about `folder`: the root of its repo,
 * or null if there is none, the folder to run in, and options to add. */
function place(folder: string): { root: string | null; cwd: string; options: string[] } {
  const asIs = { root: null, cwd: folder, options: [] };
  let real: string;
  try {
    real = realpathSync(folder);
  } catch {
    return asIs; // no such folder: starting git there fails
  }
  const root = repoRoot(real);
  // Also under GIT_DIR: git sets it, alone, in a linked worktree's hooks, and
  // would then take the folder it starts in for the top of the work tree.
  if (root !== null) return { root, cwd: root, options: [] };
  // With no `.git` above, GIT_DIR names the repo. Without it git is told
  // there is none, rather than left to find one.
  if (process.env.GIT_DIR !== undefined) return asIs;
  return { ...asIs, options: [`--git-dir=${devNull}`] };
}

/** Start git. Nothing is fetched unless `fetch`, which `check --base` needs
 * in a partial clone, and then only over what the user's own
 * GIT_ALLOW_PROTOCOL allows too. */
function start(
  args: string[],
  { cwd, fetch = false, repo = {} }: { cwd?: string; fetch?: boolean; repo?: NodeJS.ProcessEnv } = {},
): SpawnSyncReturns<string> {
  const program = findGit(process.env.PATH, process.env.PATHEXT);
  if (program === null) {
    const error = Object.assign(new Error("spawnSync git ENOENT"), { code: "ENOENT" });
    return { error, status: null, signal: null, pid: 0, output: [], stdout: "", stderr: null as unknown as string };
  }
  const theirs = process.env.GIT_ALLOW_PROTOCOL?.split(":");
  const protocols = fetch ? FETCH_PROTOCOLS.filter((p) => theirs?.includes(p) ?? true).join(":") : "";
  const env: NodeJS.ProcessEnv = {
    ...process.env,
    ...repo,
    GIT_ALLOW_PROTOCOL: protocols || "none",
    GIT_OPTIONAL_LOCKS: "0",
  };
  if (!fetch) env.GIT_NO_LAZY_FETCH = "1";
  return spawnSync(program, [...HARDENING, ...args], { cwd, env, encoding: "utf8" });
}

function ask(folder: string, args: string[], fetch = false): string {
  const { cwd, options } = place(folder);
  const result = start([...options, ...args], { cwd, fetch });
  const error = result.error as NodeJS.ErrnoException | undefined;
  if (error?.code === "ENOENT") throw new UsageError("--base needs git on PATH");
  if (error || result.status !== 0) {
    throw new UsageError(`git ${args.join(" ")} failed: ${String(result.stderr ?? "").trim()}`);
  }
  return universal(result.stdout);
}

export function git(cwd: string, ...args: string[]): string {
  return ask(cwd, args);
}

/** `git`, for `check --base`, which may have to fetch what it compares. */
function fetchingGit(cwd: string, ...args: string[]): string {
  return ask(cwd, args, true);
}

/** `git merge-file`, which needs no repo. */
export function mergeFile(paths: string[]): SpawnSyncReturns<string> {
  return start(["merge-file", ...paths]);
}

/** Start git in the current folder, for paths relative to it. The repo is
 * found from its root, where git still refuses one it doesn't trust, and then
 * named, so that git looks for none from here. */
function here(args: string[]): SpawnSyncReturns<string> {
  const { root, options } = place(".");
  if (root === null) return start([...options, ...args]);
  const found = start(["rev-parse", "--absolute-git-dir"], { cwd: root });
  if (found.status !== 0) return found;
  return start(args, { repo: { GIT_DIR: found.stdout.replace(/\r?\n$/, ""), GIT_WORK_TREE: root } });
}

/** Whether git ignores `file`. Outside a repo, or without git, it doesn't. */
export function ignored(file: string): boolean {
  return here(["check-ignore", "-q", file]).status === 0;
}

/** `git grep -nI -E` under the current folder, outside `exclude`, as
 * `path:line: text`. Outside git, or without it, none. */
export function grep(pattern: string, pathspecs: string[], exclude: string): string[] {
  const result = here(["grep", "-nI", "-E", pattern, "--", ...pathspecs, `:(exclude)${exclude}`]);
  return result.status === 0 ? result.stdout.split("\n").filter(Boolean) : [];
}

const ARCHIVE_RULE = "archived entries only take added lines (dated annotations)";
const ARCHIVE_KEPT = "archived entries are never deleted or moved";
const DECISIONS_RULE = "decisions.md's entries only take added lines (new entries, dated annotations)";

/** Every archived entry that existed at `base` must still exist, and it may
 * only have gained lines. That leaves room for a dated annotation added under
 * a claim that later events falsified, and for nothing else. decisions.md's
 * entries are held to the same rule, so a decision is reversed by a new
 * entry. Its intro, above the first entry, is not: a release may reword it. */
export function appendOnlyProblems(rm: Roadmap, base: string): Problem[] {
  const top = fetchingGit(rm.dir, "rev-parse", "--show-toplevel").trim();
  const archive = relpath(resolve(rm.archiveDir), top);
  const decisions = relpath(resolve(rm.decisions), top);
  const problems: Problem[] = [];
  for (const rel of splitlines(fetchingGit(top, "ls-tree", "-r", "--name-only", base, "--", archive, decisions))) {
    let shown: string;
    let rule: string;
    let kept: string;
    if (rel === decisions) {
      [shown, rule, kept] = [rm.decisions, DECISIONS_RULE, "a decision is reversed by a new entry"];
    } else if (rel.endsWith(".md")) {
      [shown, rule, kept] = [join(rm.archiveDir, relpath(rel, archive)), ARCHIVE_RULE, ARCHIVE_KEPT];
    } else continue;
    problems.push(...lostLines(top, rel, base, shown, rule, kept, rel === decisions));
  }
  return problems;
}

/** The first change to `rel` since `base` that isn't an added line, if any. */
function lostLines(
  top: string,
  rel: string,
  base: string,
  shown: string,
  rule: string,
  whyKept: string,
  entriesOnly = false,
): Problem[] {
  if (!exists(join(top, rel))) return [new Problem(shown, "append-only", `existed at ${base} and is gone; ${whyKept}`)];
  const [was, is] = [fetchingGit(top, "show", `${base}:${rel}`), readText(join(top, rel))];
  // For decisions.md, compare only the entries, and number lines as in the base.
  const [from, to] = entriesOnly ? [entriesStart(was), entriesStart(is)] : [0, 0];
  const offset = splitlines(was.slice(0, from)).length;
  const old = splitlines(was.slice(from));
  const now = splitlines(is.slice(to));
  for (const [tag, j1, j2] of opcodes(old, now)) {
    if (tag === "replace" || tag === "delete") {
      const [i1, i2] = [j1 + offset, j2 + offset];
      const lines = i2 - i1 === 1 ? `line ${i1 + 1}` : `lines ${i1 + 1}-${i2}`;
      return [new Problem(shown, "append-only", `changes ${lines} as of ${base}; ${rule}`, i1 + 1)];
    }
  }
  return [];
}

type Opcode = ["replace" | "delete" | "insert" | "equal", number, number, number, number];

/** `difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes()`. The
 * line a problem points at is where this diff says the file changed, so the
 * port keeps difflib's matching rather than any other diff. */
export function opcodes(a: string[], b: string[]): Opcode[] {
  const b2j = new Map<string, number[]>();
  b.forEach((line, j) => {
    b2j.set(line, [...(b2j.get(line) ?? []), j]);
  });

  const longest = (alo: number, ahi: number, blo: number, bhi: number): [number, number, number] => {
    let [besti, bestj, bestsize] = [alo, blo, 0];
    let j2len = new Map<number, number>();
    for (let i = alo; i < ahi; i++) {
      const next = new Map<number, number>();
      for (const j of b2j.get(a[i] as string) ?? []) {
        if (j < blo) continue;
        if (j >= bhi) break;
        const k = (j2len.get(j - 1) ?? 0) + 1;
        next.set(j, k);
        if (k > bestsize) [besti, bestj, bestsize] = [i - k + 1, j - k + 1, k];
      }
      j2len = next;
    }
    while (besti > alo && bestj > blo && a[besti - 1] === b[bestj - 1]) {
      besti--;
      bestj--;
      bestsize++;
    }
    while (besti + bestsize < ahi && bestj + bestsize < bhi && a[besti + bestsize] === b[bestj + bestsize]) {
      bestsize++;
    }
    return [besti, bestj, bestsize];
  };

  const queue: [number, number, number, number][] = [[0, a.length, 0, b.length]];
  const blocks: [number, number, number][] = [];
  while (queue.length) {
    const [alo, ahi, blo, bhi] = queue.pop() as [number, number, number, number];
    const [i, j, k] = longest(alo, ahi, blo, bhi);
    if (k) {
      blocks.push([i, j, k]);
      if (alo < i && blo < j) queue.push([alo, i, blo, j]);
      if (i + k < ahi && j + k < bhi) queue.push([i + k, ahi, j + k, bhi]);
    }
  }
  blocks.sort((x, y) => x[0] - y[0] || x[1] - y[1] || x[2] - y[2]);

  const merged: [number, number, number][] = [];
  let [i1, j1, k1] = [0, 0, 0];
  for (const [i2, j2, k2] of blocks) {
    if (i1 + k1 === i2 && j1 + k1 === j2) k1 += k2;
    else {
      if (k1) merged.push([i1, j1, k1]);
      [i1, j1, k1] = [i2, j2, k2];
    }
  }
  if (k1) merged.push([i1, j1, k1]);
  merged.push([a.length, b.length, 0]);

  const answer: Opcode[] = [];
  let [i, j] = [0, 0];
  for (const [ai, bj, size] of merged) {
    const tag = i < ai && j < bj ? "replace" : i < ai ? "delete" : j < bj ? "insert" : null;
    if (tag) answer.push([tag, i, ai, j, bj]);
    [i, j] = [ai + size, bj + size];
    if (size) answer.push(["equal", ai, i, bj, j]);
  }
  return answer;
}

/** The date of the last commit that changed each item file, from one `git
 * log`, and a note when git can't say, in which case only the frontmatter
 * dates count. It is the author date: a rebase or a rebase-merge resets the
 * committer date, but the change is as old as it was. */
export function lastCommits(rm: Roadmap, dirs: string[] = [rm.itemsDir]): [Map<string, Day>, string] {
  let top: string;
  let log: string;
  try {
    top = git(rm.dir, "rev-parse", "--show-toplevel").trim();
    const paths = dirs.map((d) => resolve(d));
    log = git(top, "-c", "core.quotepath=off", "log", "--format=%x00%as", "--name-only", "--", ...paths);
  } catch (exc) {
    if (!(exc instanceof UsageError)) throw exc;
    return [new Map(), "Not in a git repository, so only filed and updated dates count as touches."];
  }
  const committed = new Map<string, Day>();
  let date: Day | null = null;
  for (const line of splitlines(log)) {
    if (line.startsWith("\0")) date = Day.fromIso(line.slice(1));
    else if (line && date) {
      const path = resolve(join(top, line));
      if (!committed.has(path)) committed.set(path, date);
    }
  }
  return [committed, ""];
}

export function committedDate(committed: Map<string, Day>, item: Item): Day | undefined {
  return committed.get(resolve(item.path));
}

/** The branch checked out and whether the working tree is clean, from one
 * `git status`, which also answers on a branch with no commits yet. The
 * branch is null on a detached HEAD; the whole answer is null outside git. */
export function gitStatus(rm: Roadmap): { branch: string | null; clean: boolean } | null {
  let status: string;
  try {
    status = git(rm.dir, "status", "--porcelain=v2", "--branch");
  } catch (exc) {
    if (!(exc instanceof UsageError)) throw exc;
    return null;
  }
  let branch: string | null = null;
  let clean = true;
  for (const line of splitlines(status)) {
    if (line.startsWith("# branch.head ")) {
      const head = line.slice("# branch.head ".length);
      branch = head === "(detached)" ? null : head;
    } else if (line && !line.startsWith("#")) clean = false;
  }
  return { branch, clean };
}
