// The generated blocks: what they render, their order, and how they are
// spliced into README.md and done.md.

import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { check } from "../src/commands.ts";
import { DONE_BEGIN, DONE_END, INDEX_BEGIN, INDEX_END, load, openRoadmap, UsageError } from "../src/model.ts";
import { readText } from "../src/py.ts";
import { renderDone, renderIndex, splice } from "../src/render.ts";
import {
  closedMeta,
  contains,
  D,
  excludes,
  FIXTURES,
  itemText,
  makeRoadmap,
  openMeta,
  tempDir,
  throwsWith,
} from "./helpers.ts";

const strings = (problems: { toString(): string }[]) => problems.map(String);

test("the committed fixture is what the renderer produces", () => {
  // The fixture's README.md and done.md are the golden files. To regenerate
  // them, run `node bin/roadmap.js index --dir test/fixtures/valid/roadmap`.
  const rm = openRoadmap(join(FIXTURES, "valid", "roadmap"));
  const [items, archived] = load(rm);
  const block = (text: string, begin: string, end: string) =>
    text.slice(text.indexOf(begin), text.indexOf(end) + end.length);

  assert.equal(renderIndex(items, archived, rm.milestones), block(readText(rm.readme), INDEX_BEGIN, INDEX_END));
  assert.equal(renderDone(archived, items, rm.milestones), block(readText(rm.done), DONE_BEGIN, DONE_END));
  assert.deepEqual(strings(check(rm)), []);
});

test("empty blocks say so", () => {
  contains(renderDone([]), "*Empty.*");
  assert.equal(renderIndex([]).split("*Empty.*").length - 1, 3);
  excludes(renderIndex([]), "mermaid");
});

test("index orders by bucket then rank and shows the note", () => {
  const rm = makeRoadmap(tempDir(), {
    "items/b.md": itemText(openMeta({ id: "b", title: "B", rank: 2, gate: "fast enough" })),
    "items/a.md": itemText(openMeta({ id: "a", title: "A", bucket: "later", blocked_on: "a call" })),
    "items/c.md": itemText(openMeta({ id: "c", title: "C", rank: 1 })),
  });
  const [items] = load(rm);

  const block = renderIndex(items);

  assert.ok(block.indexOf("[C]") < block.indexOf("[B]"), `${block.indexOf("[C]")} < ${block.indexOf("[B]")}`);
  assert.ok(block.indexOf("[B]") < block.indexOf("[A]"), `${block.indexOf("[B]")} < ${block.indexOf("[A]")}`);
  contains(block, "**Gate:** fast enough");
  contains(block, "**Blocked on:** a call");
});

test("done is newest first and grouped by month", () => {
  const rm = makeRoadmap(tempDir(), {
    "archive/old.md": itemText(closedMeta({ id: "old", title: "Old", closed: D(2026, 7, 1) })),
    "archive/new.md": itemText(closedMeta({ id: "new", title: "New", closed: D(2026, 9, 20), shipped_as: "pr-9" })),
    "archive/mid.md": itemText(closedMeta({ id: "mid", title: "Mid", closed: D(2026, 9, 2), outcome: "declined" })),
  });
  const [, archived] = load(rm);

  const block = renderDone(archived);

  const order = ["### 2026-09 (2)", "[New]", "[Mid]", "### 2026-07 (1)"].map((s) => block.indexOf(s));
  assert.deepEqual(
    order,
    [...order].sort((a, b) => a - b),
  );
  excludes(order, -1);
  contains(block, "- **shipped** [New](archive/new.md) — closed 2026-09-20 as `pr-9`");
  contains(block, "- **declined** [Mid](archive/mid.md) — closed 2026-09-02");
});

test("done lists the milestones the archive names", () => {
  const rm = makeRoadmap(tempDir(), {
    "roadmap.toml":
      '[milestones]\nalpha = { title = "Alpha", date = 2026-08-01 }\n' +
      'beta = { title = "Beta", date = 2026-09-01 }\nunused = { title = "Unused", date = 2026-10-01 }\n',
    "archive/a.md": itemText(closedMeta({ id: "a", title: "A", milestone: "alpha" })),
    "archive/b.md": itemText(closedMeta({ id: "b", title: "B", milestone: "beta" })),
    "archive/c.md": itemText(closedMeta({ id: "c", title: "C", milestone: "beta", outcome: "declined" })),
    "archive/d.md": itemText(closedMeta({ id: "d", title: "D", milestone: "gone" })),
    "archive/e.md": itemText(closedMeta({ id: "e", title: "E" })),
  });
  const [, archived] = load(rm);

  const block = renderDone(archived, [], rm.milestones);

  contains(block, "### Milestones (3)");
  const order = [
    "- **Beta** — 2026-09-01: 1 shipped, 1 declined",
    "- **Alpha** — 2026-08-01: 1 shipped",
    "- **gone**: 1 shipped",
    "### 2026-09",
  ].map((s) => block.indexOf(s));
  excludes(order, -1);
  assert.deepEqual(
    order,
    [...order].sort((a, b) => a - b),
  );
  excludes(block, "Unused");
  contains(block, "- **shipped** [A](archive/a.md) — closed 2026-09-10 — for Alpha (2026-08-01)");
  contains(block, "- **shipped** [D](archive/d.md) — closed 2026-09-10 — for gone");
  contains(block, "- **shipped** [E](archive/e.md) — closed 2026-09-10\n");
  assert.deepEqual(strings(check(rm)), []);
});

test("done without milestones renders as before", () => {
  const rm = makeRoadmap(tempDir(), { "archive/a.md": itemText(closedMeta({ id: "a", title: "A" })) });
  const [, archived] = load(rm);

  assert.equal(renderDone(archived, [], rm.milestones), renderDone(archived));
  excludes(renderDone(archived), "Milestones");
});

test("a retry links to the declined item both ways", () => {
  const rm = makeRoadmap(tempDir(), {
    "archive/old.md": itemText(closedMeta({ id: "old", title: "Old", outcome: "declined" })),
    "items/retry.md": itemText(openMeta({ id: "retry", title: "Retry", supersedes: "old" })),
  });
  const [items, archived] = load(rm);

  contains(renderIndex(items, archived), "**Supersedes:** [Old](archive/old.md) (declined)");
  contains(renderDone(archived, items), "closed 2026-09-10 — superseded by [Retry](items/retry.md)");
  assert.deepEqual(strings(check(rm)), []);
});

test("splice keeps the prose around the block", () => {
  const text = `before\n${INDEX_BEGIN}\nold\n${INDEX_END}\nafter\n`;

  assert.equal(splice(text, INDEX_BEGIN, INDEX_END, "NEW", "README.md"), "before\nNEW\nafter\n");
});

test("splice accepts an older marker wording", () => {
  // snakestream's marker names a different script. Adopting the skill should
  // need an `index` run, not a hand edit.
  const text =
    "<!-- BEGIN INDEX: generated by tools/roadmap_index.py; edit roadmap/items/*.md instead -->\n" +
    "x\n" +
    "<!-- END INDEX -->";

  assert.equal(splice(text, INDEX_BEGIN, INDEX_END, "NEW", "README.md"), "NEW");
});

test("splice refuses a file without markers", () => {
  throwsWith(() => splice("# Roadmap\n", INDEX_BEGIN, INDEX_END, "NEW", "README.md"), UsageError, "markers not found");
});

test("index names dependencies open, closed and unknown", () => {
  const rm = makeRoadmap(tempDir(), {
    "items/a.md": itemText(openMeta({ id: "a", title: "A" })),
    "items/b.md": itemText(openMeta({ id: "b", title: "B", rank: 2, gate: "fast", depends_on: ["a", "old", "gone"] })),
    "archive/old.md": itemText(closedMeta({ id: "old", title: "Old" })),
  });
  const [items, archived] = load(rm);

  contains(
    renderIndex(items, archived),
    "2. [B](items/b.md) — filed 2026-09-06<br>  **Gate:** fast" +
      "<br>  **Depends on:** [A](items/a.md), [Old](archive/old.md) (shipped), gone",
  );
});

test("the index is plain text, with no chart, even when items wait on each other and on milestones", () => {
  const rm = makeRoadmap(tempDir(), {
    "roadmap.toml": '[milestones]\nbeta = { title = "Public beta", date = 2026-12-01 }\n',
    "items/a.md": itemText(openMeta({ id: "a", title: "A", milestone: ["beta"] })),
    "items/b.md": itemText(openMeta({ id: "b", title: "B", bucket: "next", depends_on: ["a", "beta"] })),
  });
  const [items, archived] = load(rm);

  const block = renderIndex(items, archived, rm.milestones);

  assert.ok(block.startsWith(`${INDEX_BEGIN}\n\n### Now (1)`), block);
  excludes(block, "mermaid");
  excludes(block, "chart");
  assert.deepEqual(strings(check(rm)), []);
});

const MILESTONES =
  '[milestones]\nbeta = { title = "Public beta", date = 2026-12-01 }\nunused = { title = "U", date = 2027-01-01 }\n';

test("the index names the milestones an item is due for and waits on", () => {
  const rm = makeRoadmap(tempDir(), {
    "roadmap.toml": MILESTONES,
    "items/a.md": itemText(openMeta({ id: "a", title: "A", milestone: ["beta"] })),
    "items/b.md": itemText(openMeta({ id: "b", title: "B", bucket: "next", depends_on: ["beta", "a"] })),
  });
  const [items, archived] = load(rm);

  const block = renderIndex(items, archived, rm.milestones);

  contains(block, "1. [A](items/a.md) — filed 2026-09-06<br>  **Due for:** Public beta (2026-12-01)");
  contains(block, "**Depends on:** Public beta (2026-12-01), [A](items/a.md)");
  assert.deepEqual(strings(check(rm)), []);
});

test("an item due for several milestones is listed for each, earliest first", () => {
  const rm = makeRoadmap(tempDir(), {
    "roadmap.toml": `${MILESTONES}alpha = { title = "Alpha", date = 2026-11-01 }\n`,
    "items/a.md": itemText(openMeta({ id: "a", title: "A", milestone: ["beta", "alpha"] })),
    "archive/z.md": itemText(closedMeta({ id: "z", title: "Z", milestone: ["beta", "alpha"] })),
  });
  const [items, archived] = load(rm);

  contains(renderIndex(items, archived, rm.milestones), "**Due for:** Alpha (2026-11-01), Public beta (2026-12-01)");
  const done = renderDone(archived, items, rm.milestones);
  contains(done, "- **Public beta** — 2026-12-01: 1 shipped");
  contains(done, "- **Alpha** — 2026-11-01: 1 shipped");
  contains(done, "— for Alpha (2026-11-01), Public beta (2026-12-01)");
  assert.deepEqual(strings(check(rm)), []);
});

test("a reached milestone is history in the index", () => {
  const rm = makeRoadmap(tempDir(), {
    "roadmap.toml":
      '[milestones]\nbeta = { title = "Public beta", date = 2026-12-01 }\n' +
      'alpha = { title = "Alpha", date = 2026-11-01, reached = 2026-11-02 }\n',
    "items/a.md": itemText(openMeta({ id: "a", title: "A", milestone: ["beta"], depends_on: ["alpha"] })),
    "items/b.md": itemText(openMeta({ id: "b", title: "B", bucket: "next", depends_on: ["alpha"] })),
  });
  const [items, archived] = load(rm);

  contains(renderIndex(items, archived, rm.milestones), "**Depends on:** Alpha (2026-11-01, reached 2026-11-02)");
  assert.deepEqual(strings(check(rm)), []);
});
