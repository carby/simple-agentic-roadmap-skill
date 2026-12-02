// The write commands and `check` with --json and --dry-run: what each one
// says it changed, why it refused, and every check problem tied to its file.
// docs/json.md documents the shapes; export.test.ts's shape guard holds them.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import {
  closedMeta,
  git,
  gitRepo,
  itemText,
  makeRoadmap,
  openMeta,
  type Result,
  run,
  snapshot,
  tempDir,
  write,
} from "./helpers.ts";

// biome-ignore lint/suspicious/noExplicitAny: a parsed JSON document, checked field by field
type Doc = Record<string, any>;

const MILESTONES = `[milestones]
beta = { title = "Public beta", date = 2026-12-01, reached = 2026-12-03 }
v3 = { title = "3.0", date = 2027-02-01 }
`;

/** The same roadmap as export.test.ts's: a and b in Now (b depends on a),
 * c and d in Next, e in Later, and an archived item b depends on. */
function rich(extra: Record<string, string> = {}): string {
  const root = tempDir();
  makeRoadmap(root, {
    "roadmap.toml": MILESTONES,
    "items/a.md": itemText(openMeta({ id: "a", title: "A", milestone: ["v3"] })),
    "items/b.md": itemText(openMeta({ id: "b", title: "B", rank: 2, depends_on: ["a", "old"] })),
    "items/c.md": itemText(openMeta({ id: "c", title: "C", bucket: "next", depends_on: ["v3"] })),
    "items/d.md": itemText(openMeta({ id: "d", title: "D", bucket: "next", rank: 2, depends_on: ["beta"] })),
    "items/e.md": itemText(openMeta({ id: "e", title: "E", bucket: "later", blocked_on: "which way" })),
    "archive/old.md": itemText(closedMeta({ id: "old", title: "Old", milestone: "beta", shipped_as: "#1" })),
    ...extra,
  });
  return root;
}

const DATE = ["--date", "2026-12-05"];

function json(args: string[], cwd: string): [Doc, Result] {
  const result = run([...args, ...DATE, "--json"], cwd);
  assert.equal(result.stderr, "", result.stderr);
  return [JSON.parse(result.stdout), result];
}

/** Every command, as one run each on a fresh copy. */
const COMMANDS: { name: string; args: string[] }[] = [
  { name: "new", args: ["new", "f", "--title", "F", "--bucket", "next", "--body", "Why."] },
  { name: "new", args: ["new", "g", "--title", "G", "--bucket", "now"] },
  { name: "move", args: ["move", "d", "--bucket", "now", "--rank", "1"] },
  { name: "move", args: ["move", "e", "--bucket", "next"] },
  { name: "split", args: ["split", "a", "a2", "--title", "A2"] },
  { name: "close", args: ["close", "b", "--outcome", "shipped", "--as", "#7"] },
  { name: "close", args: ["close", "c", "--outcome", "shipped"] },
  { name: "decide", args: ["decide", "--title", "Keep it small", "--body", "Because."] },
];

for (const { name, args } of COMMANDS) {
  test(`${args.join(" ")} --json says what it changed, in the text's own lines`, () => {
    const text = run([...args, ...DATE], rich());
    const [doc, result] = json(args, rich());

    assert.equal(text.status, 0, text.stderr);
    assert.equal(result.status, 0);
    assert.deepEqual([doc.schema, doc.ok, doc.command, doc.dry_run], [1, true, name, false]);
    assert.deepEqual(doc.lines, text.stdout.trimEnd().split("\n"));
    assert.ok(doc.changes.length > 0);
    assert.ok(doc.written.length > 0);
    for (const path of [...doc.written, ...doc.removed, ...doc.changes.map((c: Doc) => c.path)]) {
      assert.doesNotMatch(path, /^roadmap\//, "paths are relative to the roadmap");
    }
  });

  test(`${args.join(" ")} --dry-run writes nothing and says the same`, () => {
    const root = rich();
    const before = snapshot(root);
    const [dry, result] = json([...args, "--dry-run"], root);
    assert.equal(result.status, 0);
    assert.deepEqual(snapshot(root), before);
    assert.equal(dry.dry_run, true);

    const [real] = json(args, rich());
    const { dry_run: _a, written: dryWritten, ...dryRest } = dry;
    const { dry_run: _b, written: realWritten, ...realRest } = real;
    assert.deepEqual(dryRest, realRest);
    for (const path of dryWritten) assert.ok(realWritten.includes(path), path);

    const text = run([...args, ...DATE, "--dry-run"], rich());
    assert.equal(text.stdout, `${dry.lines.join("\n")}\nDry run: nothing was written.\n`);
  });
}

test("a move names the item it moved and every item it shifted", () => {
  const [doc] = json(["move", "d", "--bucket", "now", "--rank", "1"], rich());
  assert.equal(doc.id, "d");
  assert.deepEqual(doc.changes, [
    {
      id: "d",
      change: "moved",
      path: "items/d.md",
      before: { bucket: "next", rank: 2 },
      after: { bucket: "now", rank: 1 },
      unblocked: false,
    },
    {
      id: "a",
      change: "shifted",
      path: "items/a.md",
      before: { bucket: "now", rank: 1 },
      after: { bucket: "now", rank: 2 },
    },
    {
      id: "b",
      change: "shifted",
      path: "items/b.md",
      before: { bucket: "now", rank: 2 },
      after: { bucket: "now", rank: 3 },
    },
  ]);
  assert.deepEqual(doc.written, ["items/d.md", "items/a.md", "items/b.md", "README.md"]);
  assert.deepEqual(doc.removed, []);
});

test("a move out of Later says it was unblocked", () => {
  const [doc] = json(["move", "e", "--bucket", "next"], rich());
  assert.equal(doc.changes[0].unblocked, true);
});

test("new and split say whether the body is still the placeholder", () => {
  const [filed] = json(["new", "f", "--title", "F", "--bucket", "next", "--body", "Why."], rich());
  assert.deepEqual(filed.changes, [
    {
      id: "f",
      change: "created",
      path: "items/f.md",
      before: null,
      after: { bucket: "next", rank: 3 },
      placeholder: false,
    },
  ]);
  const [split] = json(["split", "a", "a2", "--title", "A2"], rich());
  assert.equal(split.id, "a2");
  assert.deepEqual(
    split.changes.map((c: Doc) => [c.id, c.change, c.after, c.placeholder]),
    [
      ["a2", "created", { bucket: "now", rank: 2 }, true],
      ["b", "shifted", { bucket: "now", rank: 3 }, undefined],
    ],
  );
});

test("close names the archive file, what it removed, and the links it rewrote", () => {
  const root = rich({
    "items/f.md": itemText(openMeta({ id: "f", title: "F", bucket: "next", rank: 3 }), "See [b](b.md)."),
  });
  const [doc] = json(["close", "b", "--outcome", "shipped", "--as", "#7"], root);
  assert.deepEqual(doc.changes, [
    {
      id: "b",
      change: "closed",
      path: "archive/b.md",
      before: { bucket: "now", rank: 2 },
      after: null,
      outcome: "shipped",
      reason: "completed",
      shipped_as: "#7",
      superseded_by: null,
      continued_in: null,
      paragraph: null,
      date: "2026-12-05",
    },
  ]);
  assert.deepEqual(doc.removed, ["items/b.md"]);
  assert.deepEqual(doc.written, ["archive/b.md", "items/f.md", "README.md", "done.md"]);
  assert.deepEqual(doc.warnings, []);
});

test("close without --as warns in the document too", () => {
  const [doc] = json(["close", "c", "--outcome", "shipped"], rich());
  assert.equal(doc.changes[0].shipped_as, null);
  assert.match(doc.warnings[0], /^No --as given/);
});

test("decide names decisions.md and the decision", () => {
  const [doc] = json(["decide", "--title", "Keep it small", "--body", "Because."], rich());
  assert.equal(doc.id, null);
  assert.deepEqual(doc.changes, [
    {
      id: null,
      change: "decided",
      path: "decisions.md",
      before: null,
      after: null,
      date: "2026-12-05",
      title: "Keep it small",
    },
  ]);
  assert.deepEqual(doc.written, ["decisions.md"]);
});

test("paths stay relative to the roadmap with an absolute --dir", () => {
  const root = rich();
  const [doc] = json(["move", "d", "--bucket", "now", "--rank", "1", "--dir", join(root, "roadmap")], tempDir());
  assert.deepEqual(doc.written, ["items/d.md", "items/a.md", "items/b.md", "README.md"]);
});

// --- refusals -----------------------------------------------------------------

/** A refused command: its document, after checking it wrote nothing and its
 * text refusal is unchanged. */
function refused(args: string[], root = rich()): Doc {
  const before = snapshot(root);
  const result = run([...args, ...DATE, "--json"], root);
  const doc = JSON.parse(result.stdout);
  assert.equal(result.status, 2);
  assert.deepEqual([doc.ok, doc.rule], [false, "refused"]);
  assert.deepEqual(snapshot(root), before);

  const text = run([...args, ...DATE], root);
  assert.equal(text.status, 2);
  assert.match(text.stderr, /^error: .* would break the roadmap:\n {2}roadmap\/items\//);
  assert.equal(text.stderr.split("\n")[0], `error: ${doc.message}:`);
  return doc;
}

const problem = (doc: Doc) => doc.problems.map((p: Doc) => [p.path, p.id, p.rule, p.ids]);

test("a move below a dependent is refused, naming the dependent", () => {
  const doc = refused(["move", "a", "--bucket", "next"]);
  assert.deepEqual([doc.command, doc.id, doc.message], ["move", "a", "moving a would break the roadmap"]);
  assert.deepEqual(problem(doc), [["items/b.md", "b", "depends", ["a"]]]);
});

test("a move above a dependency is refused, naming the dependency in ids", () => {
  const doc = refused(["move", "b", "--rank", "1"]);
  assert.equal(doc.id, "b");
  assert.deepEqual(problem(doc), [["items/b.md", "b", "depends", ["a"]]]);
});

test("a move above an item due by a milestone it waits on names both", () => {
  const doc = refused(["move", "c", "--bucket", "now", "--rank", "1"]);
  assert.deepEqual(problem(doc), [["items/c.md", "c", "depends", ["v3", "a"]]]);
});

test("new with an unknown dependency is refused, naming it", () => {
  const doc = refused(["new", "f", "--title", "F", "--bucket", "next", "--depends-on", "nope", "--body", "Why."]);
  assert.deepEqual([doc.command, doc.id], ["new", "f"]);
  assert.deepEqual(problem(doc), [["items/f.md", "f", "depends", ["nope"]]]);
});

test("declining an item another depends on is refused, naming the dependent", () => {
  const doc = refused(["close", "a", "--outcome", "declined"]);
  assert.deepEqual(problem(doc), [["items/b.md", "b", "depends", ["a"]]]);
});

test("a refusal is the same with --dry-run", () => {
  const doc = refused(["move", "a", "--bucket", "next", "--dry-run"]);
  assert.deepEqual(problem(doc), [["items/b.md", "b", "depends", ["a"]]]);
});

// --- check --json ---------------------------------------------------------------

test("check --json on a clean roadmap", () => {
  const result = run(["check", "--json"], rich());
  const doc = JSON.parse(result.stdout);
  assert.equal(result.status, 0);
  assert.deepEqual(doc, { schema: 1, ok: true, warnings: [], open: 5, archived: 1, problems: [] });
});

test("check --json ties each problem to its file, or to none", () => {
  const root = rich({
    "items/f.md": itemText(openMeta({ id: "f", title: "F", bucket: "next", rank: 2 }), "See [x](nope.md)."),
  });
  const readme = join(root, "roadmap", "README.md");
  write(readme, readFileSync(readme, "utf8").replace("# Roadmap", "# Roadmap, edited"));
  write(
    join(root, "roadmap", "items", "g.md"),
    itemText(openMeta({ id: "a", title: "G", bucket: "later", rank: 2, blocked_on: "x" })),
  );
  const result = run(["check", "--json"], root);
  const doc = JSON.parse(result.stdout);
  const text = run(["check"], root);

  assert.equal(result.status, 1);
  assert.equal(text.status, 1);
  assert.deepEqual([doc.ok, doc.rule, doc.open, doc.archived], [false, "check", 7, 1]);
  assert.equal(doc.message, (text.stderr.split("\n")[0] as string).replace(/:$/, ""));
  assert.equal(doc.problems.length, text.stderr.trimEnd().split("\n").length - 1);
  const by = (rule: string) => doc.problems.filter((p: Doc) => p.rule === rule);

  assert.deepEqual(
    by("rank").map((p: Doc) => [p.path, p.id, p.ids]),
    [["items/f.md", "f", ["d"]]],
  );
  const [link] = by("links");
  assert.deepEqual([link.path, link.id, typeof link.line], ["items/f.md", "f", "number"]);
  const [dup] = by("ids");
  assert.deepEqual([dup.id, dup.ids], ["g", ["a"]]);
  assert.ok(doc.problems.some((p: Doc) => p.id === null && p.path === "README.md"));
});

test("check --json --base reports an edited archive entry on its file", () => {
  const root = gitRepo(rich());
  git(root, "add", "-A");
  git(root, "commit", "-q", "-m", "roadmap");
  const old = join(root, "roadmap", "archive", "old.md");
  write(old, readFileSync(old, "utf8").replace("Prose.", "Rewritten."));
  const doc = JSON.parse(run(["check", "--json", "--base", "HEAD"], root).stdout);
  assert.ok(doc.problems.some((p: Doc) => p.path === "archive/old.md" && p.id === "old"));
});
