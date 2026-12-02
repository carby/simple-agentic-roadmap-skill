// close takes a reason from a closed set: it implies the outcome, decides
// which flags close needs, and words the paragraph close appends and the
// line done.md gives. --outcome alone keeps working, with its default reason.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { DEFAULT_REASON, OUTCOMES, REASON_SPECS, REASONS, reasonOf } from "../src/model.ts";
import { BIN, closedMeta, itemText, makeRoadmap, openMeta, type Result, run, snapshot, tempDir } from "./helpers.ts";

// biome-ignore lint/suspicious/noExplicitAny: a parsed JSON document, checked field by field
type Doc = Record<string, any>;

const DATE = ["--date", "2026-12-05"];

/** Three open items, a shipped archived one and a declined one. */
function roadmap(): string {
  const root = tempDir();
  makeRoadmap(root, {
    "items/a.md": itemText(openMeta({ id: "a", title: "A" }), "Why A."),
    "items/b.md": itemText(openMeta({ id: "b", title: "B", rank: 2 }), "Why B."),
    "items/c.md": itemText(openMeta({ id: "c", title: "C", rank: 3 }), "Why C."),
    "archive/old.md": itemText(closedMeta({ id: "old", title: "Old", shipped_as: "#1" })),
    "archive/no.md": itemText(closedMeta({ id: "no", title: "No", outcome: "declined" })),
  });
  return root;
}

const archived = (root: string, id: string) => readFileSync(join(root, "roadmap", "archive", `${id}.md`), "utf8");
const done = (root: string) => readFileSync(join(root, "roadmap", "done.md"), "utf8");

function close(root: string, args: string[]): Result {
  return run(["close", ...args, ...DATE], root);
}

// --- the types ------------------------------------------------------------------

test("each reason's flags are needed or taken, never both, and each default fits its outcome", () => {
  for (const reason of REASONS) {
    const { needs, takes } = REASON_SPECS[reason];
    assert.deepEqual(
      needs.filter((f) => (takes as readonly string[]).includes(f)),
      [],
      reason,
    );
  }
  for (const outcome of OUTCOMES) {
    const reason = DEFAULT_REASON[outcome];
    assert.equal(REASON_SPECS[reason].outcome, outcome);
    assert.equal(REASON_SPECS[reason].words, null, `${reason} is a default, so it claims nothing more`);
  }
});

test("an archived entry's reason: its own, its outcome's default, or null when invalid", () => {
  assert.equal(reasonOf({ outcome: "shipped" }), "completed");
  assert.equal(reasonOf({ outcome: "declined" }), "rejected");
  assert.equal(reasonOf({ outcome: "declined", reason: "obsolete" }), "obsolete");
  assert.equal(reasonOf({ outcome: "shipped", reason: "obsolete" }), null);
  assert.equal(reasonOf({ outcome: "lost" }), null);
});

// --- each reason ------------------------------------------------------------------

const REASON_CASES: { args: string[]; frontmatter: string[]; paragraph: string; doneSays: string }[] = [
  {
    args: ["a", "--reason", "completed", "--as", "#9"],
    frontmatter: ['outcome = "shipped"', 'shipped_as = "#9"'],
    paragraph: "**2026-12-05: shipped in #9.**",
    doneSays: "closed 2026-12-05 as `#9`\n",
  },
  {
    args: ["a", "--reason", "as-planned", "--as", "#9", "--note", "Nothing changed."],
    frontmatter: ['outcome = "shipped"', 'reason = "as-planned"'],
    paragraph: "**2026-12-05: shipped in #9, as planned.** Nothing changed.",
    doneSays: "as `#9` — as planned\n",
  },
  {
    args: ["a", "--reason", "changed", "--as", "#9", "--note", "It grew a flag."],
    frontmatter: ['reason = "changed"'],
    paragraph: "**2026-12-05: shipped in #9, changed from the plan.** It grew a flag.",
    doneSays: "— changed from the plan\n",
  },
  {
    args: ["a", "--reason", "rejected", "--note", "Out of scope."],
    frontmatter: ['outcome = "declined"'],
    paragraph: "**2026-12-05: declined.** Out of scope.",
    doneSays: "**declined** [A](archive/a.md) — closed 2026-12-05\n",
  },
  {
    args: ["a", "--reason", "not-worth-it", "--note", "Measured: 2 ms."],
    frontmatter: ['reason = "not-worth-it"'],
    paragraph: "**2026-12-05: declined, not worth it.** Measured: 2 ms.",
    doneSays: "— not worth it\n",
  },
  {
    args: ["a", "--reason", "superseded", "--by", "b"],
    frontmatter: ['reason = "superseded"', 'superseded_by = "b"'],
    paragraph: "**2026-12-05: declined, superseded by `b`.**",
    doneSays: "— superseded by [B](items/b.md)\n",
  },
  {
    args: ["a", "--reason", "obsolete", "--note", "The API went away."],
    frontmatter: ['reason = "obsolete"'],
    paragraph: "**2026-12-05: declined, no longer needed.** The API went away.",
    doneSays: "— no longer needed\n",
  },
];

for (const { args, frontmatter, paragraph, doneSays } of REASON_CASES) {
  test(`close ${args.join(" ")}`, () => {
    const root = roadmap();
    const result = close(root, args);
    assert.equal(result.status, 0, result.stderr);
    const text = archived(root, "a");
    for (const line of frontmatter) assert.ok(text.includes(`${line}\n`), `${line} in:\n${text}`);
    assert.ok(text.endsWith(`Why A.\n\n${paragraph}\n`), text);
    assert.ok(done(root).includes(doneSays), done(root));
    assert.equal(run(["check"], root).status, 0, run(["check"], root).stderr);
  });
}

test("a default reason isn't written, so older CLIs read the entry", () => {
  const root = roadmap();
  close(root, ["a", "--reason", "completed", "--as", "#9"]);
  assert.doesNotMatch(archived(root, "a"), /^reason/m);
});

test("--rest goes with any reason and names the item that carries on", () => {
  for (const [args, lead] of [
    [["--reason", "changed", "--as", "#9", "--note", "Half of it."], "shipped in #9, changed from the plan"],
    [["--reason", "not-worth-it", "--note", "The Windows half."], "declined, not worth it"],
  ] as const) {
    const root = roadmap();
    assert.equal(close(root, ["a", ...args, "--rest", "c"]).status, 0);
    const text = archived(root, "a");
    assert.match(text, /^continued_in = "c"$/m);
    assert.ok(text.includes(`**2026-12-05: ${lead}; the rest continues in \`c\`.**`), text);
    assert.ok(done(root).includes(" — the rest in [C](items/c.md)\n"), done(root));
  }
});

test("done.md lists the item close named, then any that say they try again, once each", () => {
  const root = roadmap();
  close(root, ["a", "--reason", "superseded", "--by", "b"]);
  run(["new", "d", "--title", "D", "--bucket", "next", "--supersedes", "a", "--body", "Again.", ...DATE], root);
  run(["new", "e", "--title", "E", "--bucket", "next", "--supersedes", "a", "--body", "Again.", ...DATE], root);
  assert.ok(done(root).includes("— superseded by [B](items/b.md), [D](items/d.md), [E](items/e.md)\n"), done(root));
});

// --- compatibility ------------------------------------------------------------

test("--outcome alone gives its default reason and writes what it always wrote", () => {
  const root = roadmap();
  assert.equal(close(root, ["a", "--outcome", "shipped", "--as", "#9"]).status, 0);
  assert.equal(close(root, ["b", "--outcome", "declined"]).status, 0);
  for (const id of ["a", "b"]) {
    const text = archived(root, id);
    assert.doesNotMatch(text, /^reason/m);
    assert.ok(text.endsWith(`Why ${id.toUpperCase()}.\n`), "no closing paragraph");
  }
  assert.match(archived(root, "a"), /^shipped_as = "#9"$/m);
});

test("--outcome shipped without --as still warns", () => {
  const result = close(roadmap(), ["a", "--outcome", "shipped"]);
  assert.equal(result.status, 0);
  assert.match(result.stdout, /No --as given/);
});

test("--outcome declined --as still works", () => {
  const root = roadmap();
  assert.equal(close(root, ["a", "--outcome", "declined", "--as", "#9"]).status, 0);
  assert.match(archived(root, "a"), /^shipped_as = "#9"$/m);
});

test("--outcome with --reason must agree", () => {
  const root = roadmap();
  assert.equal(close(root, ["a", "--outcome", "declined", "--reason", "obsolete", "--note", "Gone."]).status, 0);
  const result = close(root, ["b", "--outcome", "shipped", "--reason", "obsolete", "--note", "Gone."]);
  assert.equal(result.status, 2);
  assert.match(result.stderr, /--reason obsolete means declined, not 'shipped'/);
});

test("a bare close is an error, so a forgotten flag never declines shipped work", () => {
  const root = roadmap();
  const before = snapshot(root);
  const result = close(root, ["a"]);
  assert.equal(result.status, 2);
  assert.match(result.stderr, /give --reason, or --outcome shipped\|declined/);
  assert.deepEqual(snapshot(root), before);
});

// --- refused flags -------------------------------------------------------------

for (const [args, message] of [
  [["--reason", "as-planned"], "--reason as-planned needs --as"],
  [["--reason", "changed", "--as", "#9"], "--reason changed needs --note"],
  [["--reason", "not-worth-it"], "--reason not-worth-it needs --note"],
  [["--reason", "superseded"], "--reason superseded needs --by"],
  [["--reason", "obsolete"], "--reason obsolete needs --note"],
  [["--reason", "changed", "--as", "#9", "--note", "x", "--by", "b"], "--reason changed doesn't take --by"],
  [["--reason", "superseded", "--by", "a"], "can't be superseded by itself"],
  [["--reason", "superseded", "--by", "no"], "--by 'no' must name an open item, or an archived one that shipped"],
  [["--reason", "superseded", "--by", "ghost"], "--by 'ghost' must name an open item"],
  [["--reason", "rejected", "--rest", "old"], "--rest 'old' must name another open item"],
  [["--reason", "rejected", "--rest", "a"], "--rest 'a' must name another open item"],
  [["--reason", "rejected", "--note", "  "], "--note is empty"],
] as const) {
  test(`close a ${args.join(" ")} is refused: ${message}`, () => {
    const root = roadmap();
    const before = snapshot(root);
    const result = close(root, ["a", ...args]);
    assert.equal(result.status, 2);
    assert.ok(result.stderr.includes(message), result.stderr);
    assert.deepEqual(snapshot(root), before);
  });
}

test("--by may name an archived item that shipped", () => {
  const root = roadmap();
  assert.equal(close(root, ["a", "--reason", "superseded", "--by", "old"]).status, 0);
  assert.ok(done(root).includes("— superseded by [Old](archive/old.md)"));
});

// --- the note ---------------------------------------------------------------------

test("--note - reads the note from stdin, and it may run to paragraphs", () => {
  const root = roadmap();
  const result = spawnSync(
    process.env.ROADMAP_TEST_NODE ?? process.execPath,
    [BIN, "close", "a", "--reason", "obsolete", "--note", "-", ...DATE],
    { cwd: root, encoding: "utf8", input: "The API went away.\n\nNothing calls it now.\n" },
  );
  assert.equal(result.status, 0, result.stderr);
  assert.ok(
    archived(root, "a").endsWith(
      "**2026-12-05: declined, no longer needed.** The API went away.\n\nNothing calls it now.\n",
    ),
  );
});

test("--note= takes text that starts with a dash", () => {
  const root = roadmap();
  assert.equal(close(root, ["a", "--reason", "rejected", "--note=-- not ours"]).status, 0);
  assert.ok(archived(root, "a").endsWith("**2026-12-05: declined.** -- not ours\n"));
});

// --- the modes ----------------------------------------------------------------------

test("--dry-run with a reason writes nothing", () => {
  const root = roadmap();
  const before = snapshot(root);
  assert.equal(close(root, ["a", "--reason", "obsolete", "--note", "Gone.", "--dry-run"]).status, 0);
  assert.deepEqual(snapshot(root), before);
});

test("--json names the reason and the items it points to", () => {
  const doc: Doc = JSON.parse(
    close(roadmap(), ["a", "--reason", "superseded", "--by", "b", "--rest", "c", "--json"]).stdout,
  );
  const [change] = doc.changes;
  assert.deepEqual(
    [change.outcome, change.reason, change.superseded_by, change.continued_in],
    ["declined", "superseded", "b", "c"],
  );
  assert.equal(doc.lines.at(-1), "Closed a as declined (superseded): roadmap/archive/a.md.");
});

test("--dry-run --json previews the paragraph, byte for byte what is appended", () => {
  const root = roadmap();
  const args = ["a", "--reason", "changed", "--as", "#9", "--note", "Smaller."];
  const doc: Doc = JSON.parse(close(root, [...args, "--dry-run", "--json"]).stdout);
  const { paragraph } = doc.changes[0];
  assert.equal(paragraph, "**2026-12-05: shipped in #9, changed from the plan.** Smaller.");
  close(root, args);
  assert.ok(archived(root, "a").endsWith(`\n\n${paragraph}\n`));
  const plain: Doc = JSON.parse(close(roadmap(), ["a", "--outcome", "shipped", "--as", "#1", "--json"]).stdout);
  assert.equal(plain.changes[0].paragraph, null);
});

test("export gives every archived item its reason", () => {
  const root = roadmap();
  close(root, ["a", "--reason", "obsolete", "--note", "Gone."]);
  const doc: Doc = JSON.parse(run(["export"], root).stdout);
  const reasons = Object.fromEntries(doc.archived.map((i: Doc) => [i.id, i.reason]));
  assert.deepEqual(reasons, { a: "obsolete", old: "completed", no: "rejected" });
});
