/** The commands. Each one ports the `cmd_*` function of the same name in
 * the Python CLI of 1.x, prints what it printed, and returns the exit status. */

import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { editFrontmatter, itemText } from "./edit.ts";
import { appendOnlyProblems, committedDate, lastCommits } from "./git.ts";
import { type Change, dirPath, emit, JsonFailure, problemDoc, RefusalError, snapshot } from "./json.ts";
import {
  BUCKETS,
  type CloseFlag,
  DECISIONS_INTRO,
  DEFAULT_REASON,
  DONE_BEGIN,
  DONE_END,
  FrontmatterError,
  INDEX_BEGIN,
  INDEX_END,
  type Item,
  isOutcome,
  isReason,
  load,
  MERGE_STANDIN,
  type Meta,
  type Milestone,
  markdownFiles,
  OUTCOMES,
  PLACEHOLDER,
  type Problem,
  parse,
  QUEUE_FIELDS,
  REASON_SPECS,
  REASONS,
  type Reason,
  type ReasonSpec,
  type Roadmap,
  SLUG,
  UsageError,
} from "./model.ts";
import { exists, join, name, parent, stem } from "./pathlib.ts";
import { cmp, Day, isDict, readText, repr, str, truthy } from "./py.ts";
import { blockSpan, generatedProblems, splice, writeGenerated } from "./render.ts";
import {
  awaited,
  bucketProblems,
  byIdOf,
  dependsOn,
  dependsProblems,
  dueIds,
  dueFor as dueOf,
  mustFollow,
  positionKey,
  retargetLinks,
  supersedesProblems,
  validate,
  waitsOnLater,
} from "./rules.ts";

// biome-ignore lint/suspicious/noExplicitAny: parsed arguments, typed per command by the parser in cli.ts
export type Args = Record<string, any>;

export function out(line: string): void {
  process.stdout.write(`${line}\n`);
}

export function err(line: string): void {
  process.stderr.write(`${line}\n`);
}

/** Everything `check` enforces: parse failures, `validate()`, drift in
 * the generated files, and (given a git base) append-only. */
export function check(rm: Roadmap, base: string | null = null): Problem[] {
  const [items, archived, problems] = load(rm);
  problems.push(...validate(rm, items, archived), ...generatedProblems(rm, items, archived));
  if (base !== null) problems.push(...appendOnlyProblems(rm, base));
  return problems;
}

function today(args: Args): Day {
  return args.date ?? Day.today();
}

function openItem(rm: Roadmap, itemId: string): Item {
  const path = join(rm.itemsDir, `${itemId}.md`);
  if (!exists(path)) {
    const where = exists(join(rm.archiveDir, `${itemId}.md`)) ? " it is already closed" : "";
    throw new UsageError(`no open item ${repr(itemId)} in ${rm.itemsDir}${where ? `;${where}` : ""}`);
  }
  try {
    return parse(path);
  } catch (exc) {
    if (exc instanceof FrontmatterError) throw new UsageError(exc.message);
    throw exc;
  }
}

function nextRank(rm: Roadmap, bucket: string): number {
  const [items] = load(rm);
  return 1 + Math.max(0, ...items.filter((i) => i.bucket === bucket).map((i) => i.rank));
}

/** The item files whose rank changes when each bucket is numbered 1, 2, 3...
 * in its current order. Items that share a rank, as after two branches each
 * filed one, keep what they depend on first, then go oldest first, then by id.
 * Items with an invalid bucket or rank are left for `bucket` and `rank` to report. */
function renumbered(rm: Roadmap, items: Item[], archived: Item[]): Map<string, string> {
  const byId = byIdOf([...items, ...archived]);
  const texts = new Map<string, string>();
  for (const bucket of BUCKETS) {
    const tied = new Map<number, Item[]>();
    const sorted = [...items].sort((a, b) => cmp([a.rank, str(a.meta.filed), a.id], [b.rank, str(b.meta.filed), b.id]));
    for (const item of sorted) {
      if (item.bucket === bucket && item.rank > 0) tied.set(item.rank, [...(tied.get(item.rank) ?? []), item]);
    }
    const ordered = [...tied.values()].flatMap((group) => dependenciesFirst(group, byId, rm.milestones));
    ordered.forEach((item, index) => {
      if (item.rank !== index + 1) texts.set(item.path, editFrontmatter(item.path, { assign: { rank: index + 1 } }));
    });
  }
  return texts;
}

/** `group` reordered so no item comes before one it has to follow. A cycle,
 * which `depends` reports, keeps the order it was given. */
function dependenciesFirst(group: Item[], byId: Map<string, Item>, milestones: Map<string, Milestone>): Item[] {
  const ordered: Item[] = [];
  let rest = [...group];
  while (rest.length) {
    const ready =
      rest.find((i) => !rest.some((o) => o !== i && mustFollow(i, o, byId, milestones))) ?? (rest[0] as Item);
    ordered.push(ready);
    rest = rest.filter((i) => i !== ready);
  }
  return ordered;
}

/** Refuse a command whose result would fail `bucket`, `depends` or
 * `supersedes`. `changes` maps each path the command touches to its item
 * afterwards, or to null for a file it removes. Only problems the roadmap
 * doesn't already have count, so a command never has to fix what it didn't
 * break. */
function refuseIfBreaking(
  rm: Roadmap,
  changes: Map<string, Item | null>,
  command: string,
  id: string | null,
  doing: string,
): void {
  const [items, archived] = load(rm);
  const before = [...items, ...archived];
  const after = [
    ...before.filter((i) => !changes.has(i.path)),
    ...[...changes.values()].filter((i): i is Item => i !== null),
  ];
  const problems = (everything: Item[]): Problem[] => {
    const byId = byIdOf(everything);
    const found: Problem[] = [];
    for (const item of everything) {
      found.push(...dependsProblems(item, byId, rm.milestones));
      if (!item.archived) {
        found.push(...bucketProblems(item, byId, rm.milestones), ...supersedesProblems(item, byId));
      }
    }
    return found;
  };
  const known = new Set(problems(before).map((p) => p.key));
  const fresh = problems(after).filter((p) => !known.has(p.key));
  if (fresh.length) throw new RefusalError(rm, command, id, doing, fresh);
}

function parsed(texts: Map<string, string>): Map<string, Item | null> {
  return new Map([...texts].map(([path, text]) => [path, parse(path, false, text)]));
}

/** The end of a write command: its sentences on stdout, or, with --json, one
 * document saying what changed. `written` and `removed` are paths as the
 * command used them; the document gives them relative to the roadmap. A dry
 * run says so after the sentences, and the document by `dry_run`. */
function finish(
  rm: Roadmap,
  args: Args,
  command: string,
  id: string | null,
  lines: string[],
  changes: Change[],
  written: string[],
  removed: string[] = [],
): number {
  if (args.json) {
    emit(args.ctx, {
      command,
      id,
      dry_run: Boolean(args.dry_run),
      lines,
      changes,
      written: [...new Set(written.map((p) => dirPath(rm, p)))],
      removed: removed.map((p) => dirPath(rm, p)),
    });
    return 0;
  }
  for (const line of lines) out(line);
  if (args.dry_run) out("Dry run: nothing was written.");
  return 0;
}

/** Where an open item sits, for a write result. */
function place(item: Item): { bucket: string; rank: number } {
  return { bucket: item.bucket, rank: item.rank };
}

export function report(problems: Problem[]): number {
  if (problems.length) {
    err(`${problems.length} roadmap problem(s):`);
    err(problems.map(String).join("\n"));
    return 1;
  }
  return 0;
}

export function cmdCheck(rm: Roadmap, args: Args): number {
  if (args.json) {
    const problems = check(rm, args.base ?? null);
    const [open, archived] = load(rm);
    const counts = { open: open.length, archived: archived.length };
    const docs = problems.map((p) => problemDoc(rm, p));
    if (problems.length) {
      throw new JsonFailure("check", `${problems.length} roadmap problem(s)`, 1, { ...counts, problems: docs });
    }
    emit(args.ctx, { ...counts, problems: docs });
    return 0;
  }
  const code = report(check(rm, args.base ?? null));
  if (code) return code;
  const [items, archived] = load(rm);
  out(`Roadmap OK: ${items.length} open, ${archived.length} archived.`);
  return 0;
}

/** Upkeep that `check` deliberately skips because it depends on today's
 * date: milestones that have passed, and Now and Next items nobody has
 * touched for a while. It is advice, so it exits 0 whatever it finds; an
 * exit code would only tempt someone to run it in CI, where an unchanged
 * roadmap would start failing one day. */
export function cmdReview(rm: Roadmap, args: Args): number {
  const [items, , problems] = load(rm);
  if (problems.length) {
    err("Fix these first; `check` reports them too.");
    return report(problems);
  }
  const now = today(args);
  const byId = byIdOf(items);
  let found = false;

  const passed = [...rm.milestones.values()]
    .filter((m) => m.reached === null && m.date.ordinal < now.ordinal)
    .sort((a, b) => cmp([a.date.ordinal, a.id], [b.date.ordinal, b.id]));
  for (const m of passed) {
    const dueFor = items.filter((i) => dueOf(i, rm.milestones).includes(m)).map((i) => i.id);
    const waiting = items.filter((i) => awaited(i, byId, rm.milestones).includes(m)).map((i) => i.id);
    if (!(dueFor.length || waiting.length)) continue; // history: done.md lists it with what shipped for it
    if (!found) {
      out(
        "Milestones that have passed but aren't marked reached, and open items still name them (once one is" +
          " met, add reached = <date> to it in roadmap.toml; if it slipped, re-date it or re-target the items" +
          " due for it):",
      );
      found = true;
    }
    const names = [
      ...(dueFor.length ? [`due: ${dueFor.join(", ")}`] : []),
      ...(waiting.length ? [`waiting: ${waiting.join(", ")}`] : []),
    ];
    out(`  ${m.id}: ${m}, ${now.ordinal - m.date.ordinal} days ago${names.length ? `; ${names.join("; ")}` : ""}`);
  }

  const [committed, note] = lastCommits(rm);
  const stale: string[] = [];
  const queued = items
    .filter((i) => i.bucket === "now" || i.bucket === "next")
    .sort((a, b) => cmp(positionKey(a, 9), positionKey(b, 9)));
  for (const item of queued) {
    const dates = [item.meta.filed, item.meta.updated, committedDate(committed, item)].filter(
      (d): d is Day => d instanceof Day,
    );
    const touched = dates.reduce<Day | null>((best, d) => (best === null || d.ordinal > best.ordinal ? d : best), null);
    if (touched && now.ordinal - touched.ordinal >= args.days) {
      stale.push(
        `  ${item.bucket} ${item.rank}  ${item.id}  last touched ${touched} (${now.ordinal - touched.ordinal} days ago)`,
      );
    }
  }
  if (stale.length) {
    out(`Now and Next items untouched for ${args.days} days or more (re-argue, move or close them):`);
    out(stale.join("\n"));
    found = true;
  }
  if (note) out(note);
  if (!found) out("Nothing to review.");
  return 0;
}

export function cmdIndex(rm: Roadmap, args: Args): number {
  let [items, archived, problems] = load(rm);
  if (args.renumber && !problems.length) {
    const texts = renumbered(rm, items, archived);
    refuseIfBreaking(rm, parsed(texts), "index", null, "renumbering");
    for (const [path, text] of texts) writeFileSync(path, text);
    if (texts.size) out(`Renumbered ${[...texts.keys()].map(stem).join(", ")}.`);
    [items, archived, problems] = load(rm);
  }
  const code = report([...problems, ...validate(rm, items, archived)]);
  if (code) return code;
  const written = writeGenerated(rm);
  out(written.length ? `Wrote ${written.join(", ")}.` : "Index already up to date.");
  return 0;
}

function checkNewId(rm: Roadmap, newId: string): void {
  if (!SLUG.test(newId)) {
    throw new UsageError(`id ${repr(newId)} is not a kebab-case slug (lowercase letters, digits, single hyphens)`);
  }
  for (const existing of [join(rm.itemsDir, `${newId}.md`), join(rm.archiveDir, `${newId}.md`)]) {
    if (exists(existing)) throw new UsageError(`${existing} already exists; ids are never reused`);
  }
  if (rm.milestones.has(newId)) {
    throw new UsageError(`${repr(newId)} is a milestone in ${join(rm.dir, "roadmap.toml")}; pick another id`);
  }
}

export function cmdNew(rm: Roadmap, args: Args): number {
  checkNewId(rm, args.id);
  if (
    (args.blocked_on && args.bucket !== "later") ||
    (args.bucket === "later" && !(args.blocked_on || args.depends_on.length))
  ) {
    throw new UsageError(
      "--blocked-on is required for a 'later' item that depends on no other 'later' item," +
        " and forbidden for any other",
    );
  }

  const meta: Meta = { id: args.id, title: args.title, bucket: args.bucket, rank: nextRank(rm, args.bucket) };
  meta.filed = today(args);
  if (args.gate) meta.gate = args.gate;
  if (args.blocked_on) meta.blocked_on = args.blocked_on;
  if (args.milestone.length) meta.milestone = args.milestone;
  if (args.supersedes) meta.supersedes = args.supersedes;
  if (args.depends_on.length) meta.depends_on = args.depends_on;
  const refs: Record<string, string[]> = {};
  for (const ref of args.ref as string[]) {
    const sep = ref.indexOf(":");
    const [kind, value] = sep === -1 ? [ref, ""] : [ref.slice(0, sep), ref.slice(sep + 1)];
    if (sep === -1 || !kind || !value) {
      throw new UsageError(`--ref ${repr(ref)} must look like KIND:VALUE, e.g. files:src/app.py`);
    }
    refs[kind] = [...(refs[kind] ?? []), value];
  }

  const path = join(rm.itemsDir, `${args.id}.md`);
  const text = itemText(meta, refs, args.body || PLACEHOLDER);
  refuseIfBreaking(rm, parsed(new Map([[path, text]])), "new", args.id, `filing ${args.id}`);

  const written = [path];
  if (!args.dry_run) {
    mkdirSync(rm.itemsDir, { recursive: true });
    writeFileSync(path, text);
    written.push(...writeGenerated(rm));
  }
  const lines = [`Created ${path} in ${repr(args.bucket)} at rank ${meta.rank}.`];
  if (!args.body) lines.push("Its body is a placeholder; `check` fails until the prose is written.");
  const created: Change = {
    id: args.id,
    change: "created",
    path: dirPath(rm, path),
    before: null,
    after: { bucket: args.bucket, rank: meta.rank as number },
    placeholder: !args.body,
  };
  return finish(rm, args, "new", args.id, lines, [created], written);
}

/** Hard rule 4's split: an item that turned out to be two pieces of work
 * gets a sibling directly below it, with the same place in the queue and the
 * same dependencies. The original keeps the other part, so its dependents
 * and its links stay as they are; its prose is narrowed by hand. */
export function cmdSplit(rm: Roadmap, args: Args): number {
  const item = openItem(rm, args.id);
  checkNewId(rm, args.new_id);
  const meta: Meta = { id: args.new_id, title: args.title, bucket: item.bucket, rank: item.rank + 1 };
  meta.filed = today(args);
  for (const key of ["gate", "blocked_on", "milestone", "depends_on"]) {
    if (key in item.meta) meta[key] = item.meta[key];
  }
  const refs = isDict(item.meta.refs) ? (item.meta.refs as Record<string, unknown[]>) : {};

  const path = join(rm.itemsDir, `${args.new_id}.md`);
  const [items] = load(rm);
  const below = items.filter((i) => i.bucket === item.bucket && i.rank > item.rank);
  const texts = new Map([[path, itemText(meta, refs, args.body || PLACEHOLDER)]]);
  for (const i of below) texts.set(i.path, editFrontmatter(i.path, { assign: { rank: i.rank + 1 } }));
  refuseIfBreaking(rm, parsed(texts), "split", args.new_id, `splitting ${args.new_id} from ${args.id}`);

  const written = [...texts.keys()];
  if (!args.dry_run) {
    for (const [p, text] of texts) writeFileSync(p, text);
    written.push(...writeGenerated(rm));
  }
  const lines = [`Split ${args.new_id} from ${args.id}: rank ${meta.rank} in ${repr(item.bucket)}.`];
  if (below.length) lines.push(`Shifted ${below.map((i) => i.id).join(", ")} down a rank, below it.`);
  lines.push(`Narrow ${item.path}'s prose to the part it keeps.`);
  if (!args.body) lines.push(`${path}'s body is a placeholder; \`check\` fails until the prose is written.`);
  const changes: Change[] = [
    {
      id: args.new_id,
      change: "created",
      path: dirPath(rm, path),
      before: null,
      after: { bucket: item.bucket, rank: meta.rank as number },
      placeholder: !args.body,
    },
    ...below.map(
      (i): Change => ({
        id: i.id,
        change: "shifted",
        path: dirPath(rm, i.path),
        before: place(i),
        after: { bucket: i.bucket, rank: i.rank + 1 },
      }),
    ),
  ];
  return finish(rm, args, "split", args.new_id, lines, changes, written);
}

/** The open items in queue order, for an agent or a script that wants the
 * roadmap's state without parsing README.md. The item file is the detail view. */
export function cmdList(rm: Roadmap, args: Args): number {
  const [items, , problems] = load(rm);
  if (args.json && problems.length) {
    throw new JsonFailure("frontmatter", `${problems.length} file(s) won't parse`, 1, {
      problems: problems.map((p) => ({
        path: p.path,
        id: (problemDoc(rm, p) as { id: string | null }).id,
        rule: p.rule,
        message: p.message,
        line: p.line,
        ids: p.ids,
      })),
    });
  }
  const code = report(problems);
  if (code) return code;
  const shown = items
    .filter((i) => !args.bucket || i.bucket === args.bucket)
    .sort((a, b) => cmp(positionKey(a, 9), positionKey(b, 9)));
  if (args.json) {
    emit(args.ctx, { items: shown.map((i) => ({ path: i.path, ...i.meta })) });
    return 0;
  }
  for (const item of shown) {
    out(`${item.bucket} ${item.rank}  ${item.id}  ${item.title}`);
    for (const [label, key] of [
      ["blocked on", "blocked_on"],
      ["gate", "gate"],
    ] as const) {
      if (truthy(item.meta[key])) out(`    ${label}: ${str(item.meta[key])}`);
    }
    const dated = dueOf(item, rm.milestones).map((m) => m.id);
    const mids = [...dated, ...new Set(dueIds(item).filter((mid) => !dated.includes(mid)))];
    if (mids.length) out(`    due for: ${mids.join(", ")}`);
    const deps = dependsOn(item);
    if (deps.length) out(`    depends on: ${deps.join(", ")}`);
  }
  if (!shown.length) out("No open items.");
  return 0;
}

/** The whole roadmap as one JSON document: see json.ts and docs/json.md. */
export function cmdExport(rm: Roadmap, args: Args): number {
  emit(args.ctx, snapshot(rm, args.ctx));
  return 0;
}

export function cmdMove(rm: Roadmap, args: Args): number {
  const item = openItem(rm, args.id);
  const above = args.above ? openItem(rm, args.above) : null;
  if (above && above.id === item.id) throw new UsageError(`${args.id} cannot go above itself`);
  if (above && args.bucket && args.bucket !== above.bucket) {
    throw new UsageError(`--above ${above.id} is in ${repr(above.bucket)}, not ${repr(args.bucket)}`);
  }
  const bucket: string = above ? above.bucket : args.bucket || item.bucket;
  if (!(args.bucket || args.rank || above)) throw new UsageError("give --bucket, --rank or --above");
  const staying = bucket === item.bucket;
  if (staying && !(args.rank || above)) throw new UsageError(`${item.path} is already in ${repr(bucket)}`);
  const [items, archived] = load(rm);
  const byId = byIdOf([...items, ...archived]);
  if (staying && args.blocked_on) {
    throw new UsageError("--blocked-on is only for moving an item into 'later' from another bucket");
  }
  if (
    !staying &&
    ((args.blocked_on && bucket !== "later") ||
      (bucket === "later" && !args.blocked_on && !waitsOnLater(item, byId, rm.milestones)))
  ) {
    throw new UsageError(
      "--blocked-on is required when moving to 'later' an item that depends on no other 'later' item," +
        " and forbidden otherwise",
    );
  }

  const inBucket = items.filter((i) => i.bucket === bucket && i.rank > 0 && i.id !== item.id);
  let rank: number;
  if (above) {
    // Within the bucket, moving down vacates a rank above `above`, which
    // then shifts up into it; the item takes the rank just above.
    rank = staying && above.rank > item.rank ? above.rank - 1 : above.rank;
  } else if (args.rank) {
    rank = args.rank;
  } else {
    // An item lands just above the first item in the bucket that has to
    // come after it. Otherwise it lands at the bottom.
    const dependents = inBucket.filter((i) => mustFollow(i, item, byId, rm.milestones));
    rank = dependents.length
      ? Math.min(...dependents.map((i) => i.rank))
      : 1 + Math.max(0, ...inBucket.map((i) => i.rank));
  }
  if (staying && rank === item.rank) throw new UsageError(`${item.path} is already at rank ${rank} in ${repr(bucket)}`);

  // The items between the old and new place shift a rank to close the gap
  // and open one; across buckets, everything from the new rank down shifts.
  let shifts: [Item, number][];
  if (!staying) shifts = inBucket.filter((i) => i.rank >= rank).map((i) => [i, 1]);
  else if (rank < item.rank) shifts = inBucket.filter((i) => rank <= i.rank && i.rank < item.rank).map((i) => [i, 1]);
  else shifts = inBucket.filter((i) => item.rank < i.rank && i.rank <= rank).map((i) => [i, -1]);

  // A move to another bucket re-argues the item; a re-rank doesn't.
  const assign: Meta = staying ? { rank } : { bucket, rank, updated: today(args) };
  if (args.blocked_on) assign.blocked_on = args.blocked_on;
  const remove = staying || !("blocked_on" in item.meta) ? new Set<string>() : new Set(["blocked_on"]);
  const texts = new Map([[item.path, editFrontmatter(item.path, { remove, assign })]]);
  for (const [i, d] of shifts) texts.set(i.path, editFrontmatter(i.path, { assign: { rank: i.rank + d } }));
  refuseIfBreaking(rm, parsed(texts), "move", args.id, `moving ${args.id}`);

  const written = [...texts.keys()];
  if (!args.dry_run) {
    for (const [path, text] of texts) writeFileSync(path, text);
    written.push(...writeGenerated(rm));
  }
  const lines = [
    staying
      ? `Moved ${item.path} to rank ${rank} in ${repr(bucket)}.`
      : `Moved ${item.path} to ${repr(bucket)} at rank ${rank}.`,
  ];
  const down = shifts.filter(([, d]) => d > 0).map(([i]) => i.id);
  if (down.length) lines.push(`Shifted ${down.join(", ")} down a rank, below it.`);
  const up = shifts.filter(([, d]) => d < 0).map(([i]) => i.id);
  if (up.length) lines.push(`Shifted ${up.join(", ")} up a rank, above it.`);
  if (remove.size) lines.push("It was blocked on a decision; record in its prose what was decided.");
  const changes: Change[] = [
    {
      id: item.id,
      change: "moved",
      path: dirPath(rm, item.path),
      before: place(item),
      after: { bucket, rank },
      unblocked: remove.size > 0,
    },
    ...shifts.map(
      ([i, d]): Change => ({
        id: i.id,
        change: "shifted",
        path: dirPath(rm, i.path),
        before: place(i),
        after: { bucket: i.bucket, rank: i.rank + d },
      }),
    ),
  ];
  return finish(rm, args, "move", item.id, lines, changes, written);
}

/** The reason a close gives: --reason, or --outcome's default. Both must agree
 * when both are given, and one of them is needed, so a forgotten flag never
 * closes shipped work as declined. */
function closeReason(args: Args): Reason {
  const outcome: string | null = args.outcome;
  const given: string | null = args.reason;
  if (given === null && outcome === null) throw new UsageError("give --reason, or --outcome shipped|declined");
  if (given === null) {
    if (!isOutcome(outcome)) throw new UsageError(`--outcome ${repr(outcome)} is not one of ${OUTCOMES.join(", ")}`);
    return DEFAULT_REASON[outcome];
  }
  if (!isReason(given)) throw new UsageError(`--reason ${repr(given)} is not one of ${REASONS.join(", ")}`);
  const implied = REASON_SPECS[given].outcome;
  if (outcome !== null && outcome !== implied) {
    throw new UsageError(`--reason ${given} means ${implied}, not ${repr(outcome)}; drop --outcome`);
  }
  return given;
}

const CLOSE_FLAGS: Record<CloseFlag, string> = { as: "shipped_as", note: "note", by: "by" };

/** --note's text: the argument, or stdin for `-`. Never empty. */
function closeNote(args: Args): string | null {
  if (args.note === null) return null;
  let note = String(args.note);
  if (note === "-") {
    if (process.stdin.isTTY) throw new UsageError("--note - reads the note from stdin, which is a terminal");
    note = readFileSync(0, "utf8");
  }
  note = note.trim();
  if (!note) throw new UsageError("--note is empty");
  return note;
}

/** The paragraph a close appends: the date and what happened, in bold, then
 * the note. Items are named by id, not linked: an archived entry is never
 * relinked, so a link to an open item would break when that item closes.
 * done.md, which is regenerated, carries the links. */
function closingParagraph(day: Day, reason: Reason, args: Args, note: string | null): string {
  const spec: ReasonSpec = REASON_SPECS[reason];
  let lead = spec.outcome === "shipped" ? `shipped${args.shipped_as ? ` in ${args.shipped_as}` : ""}` : "declined";
  if (reason === "superseded") lead += `, superseded by \`${args.by}\``;
  else if (spec.words) lead += `, ${spec.words}`;
  if (args.rest) lead += `; the rest continues in \`${args.rest}\``;
  return `**${day}: ${lead}.**${note ? ` ${note}` : ""}`;
}

export function cmdClose(rm: Roadmap, args: Args): number {
  const item = openItem(rm, args.id);
  const reason = closeReason(args);
  const spec: ReasonSpec = REASON_SPECS[reason];
  const outcome = spec.outcome;
  for (const flag of spec.needs) {
    if (!args[CLOSE_FLAGS[flag]]) throw new UsageError(`--reason ${reason} needs --${flag}`);
  }
  for (const flag of Object.keys(CLOSE_FLAGS) as CloseFlag[]) {
    if (args[CLOSE_FLAGS[flag]] && !spec.needs.includes(flag) && !spec.takes.includes(flag)) {
      throw new UsageError(`--reason ${reason} doesn't take --${flag}`);
    }
  }
  const note = closeNote(args);
  const [items, archived] = load(rm);
  const byId = byIdOf([...items, ...archived]);
  if (args.by) {
    const by = byId.get(args.by);
    if (args.by === item.id) throw new UsageError(`${args.id} can't be superseded by itself`);
    if (!by || (by.archived && by.meta.outcome !== "shipped")) {
      throw new UsageError(`--by ${repr(args.by)} must name an open item, or an archived one that shipped`);
    }
  }
  if (args.rest) {
    const rest = byId.get(args.rest);
    if (args.rest === item.id || !rest || rest.archived) {
      throw new UsageError(`--rest ${repr(args.rest)} must name another open item, which carries on the rest`);
    }
  }

  const day = today(args);
  const assign: Meta = { closed: day, outcome };
  if (args.shipped_as) assign.shipped_as = args.shipped_as;
  // A default reason isn't written, so a plain close reads the same to a CLI
  // from before reasons, and to one after.
  if (reason !== DEFAULT_REASON[outcome]) assign.reason = reason;
  if (args.by) assign.superseded_by = args.by;
  if (args.rest) assign.continued_in = args.rest;
  const target = join(rm.archiveDir, name(item.path));
  if (exists(target)) throw new UsageError(`${target} already exists; ids are never reused`);

  const moves = new Map([[item.path, target]]);
  let text = editFrontmatter(item.path, { remove: QUEUE_FIELDS, assign });
  text = retargetLinks(text, parent(item.path), parent(target), moves);
  // An old-style --outcome close without a note writes what it always wrote.
  const paragraph = args.reason !== null || note !== null ? closingParagraph(day, reason, args, note) : null;
  if (paragraph !== null) text = `${text.trimEnd()}\n\n${paragraph}\n`;
  const as = reason === DEFAULT_REASON[outcome] ? outcome : `${outcome} (${reason})`;
  const closed = parse(target, true, text);
  refuseIfBreaking(
    rm,
    new Map<string, Item | null>([
      [item.path, null],
      [target, closed],
    ]),
    "close",
    args.id,
    `closing ${args.id} as ${as}`,
  );

  // Links into the moved file from open items and the README follow it.
  // Archived entries are never edited, and they are exempt from the link check.
  const others = [...markdownFiles(rm.itemsDir).filter((p) => p !== item.path), rm.readme].filter(exists);
  const original = new Map(others.map((p) => [p, readText(p)]));
  const rewritten = new Map(
    others.map((p) => [p, retargetLinks(original.get(p) as string, parent(p), parent(p), moves)]),
  );

  const relinked = [...rewritten].filter(([path, updated]) => updated !== original.get(path)).map(([path]) => path);
  const written = [target, ...relinked];
  if (!args.dry_run) {
    mkdirSync(rm.archiveDir, { recursive: true });
    writeFileSync(target, text);
    unlinkSync(item.path);
    for (const path of relinked) writeFileSync(path, rewritten.get(path) as string);
    written.push(...writeGenerated(rm));
  }
  const lines: string[] = [];
  for (const path of relinked) {
    // Report only edits to hand-written text. Regenerating the README's index
    // moves the index's own links anyway.
    let before = original.get(path) as string;
    let after = rewritten.get(path) as string;
    if (path === rm.readme) {
      before = splice(before, INDEX_BEGIN, INDEX_END, "", path);
      after = splice(after, INDEX_BEGIN, INDEX_END, "", path);
    }
    if (before !== after) lines.push(`Updated links in ${path}.`);
  }
  lines.push(`Closed ${args.id} as ${as}: ${target}.`);
  if (outcome === "shipped" && !args.shipped_as) {
    const note =
      "No --as given, so done.md doesn't say what it shipped as. The archive is append-only, so pass it next time.";
    lines.push(note);
    if (args.json) args.ctx.warnings.push(note);
  }
  const closedChange: Change = {
    id: item.id,
    change: "closed",
    path: dirPath(rm, target),
    before: place(item),
    after: null,
    outcome,
    reason,
    shipped_as: args.shipped_as ?? null,
    superseded_by: args.by ?? null,
    continued_in: args.rest ?? null,
    paragraph,
    date: assign.closed,
  };
  return finish(rm, args, "close", item.id, lines, [closedChange], written, [item.path]);
}

export function cmdDecide(rm: Roadmap, args: Args): number {
  const [title, body] = [String(args.title).trim(), String(args.body).trim()];
  if (!title || title.includes("\n")) throw new UsageError("--title must be one non-empty line");
  if (!body) throw new UsageError("--body must say why: the reasoning is what the log is for");
  const path = rm.decisions;
  const text = exists(path) ? readText(path) : DECISIONS_INTRO;
  if (!args.dry_run) {
    mkdirSync(rm.dir, { recursive: true });
    writeFileSync(path, `${text.trimEnd()}\n\n## ${today(args)}: ${title}\n\n${body}\n`);
  }
  const decided: Change = {
    id: null,
    change: "decided",
    path: dirPath(rm, path),
    before: null,
    after: null,
    date: today(args),
    title,
  };
  return finish(rm, args, "decide", null, [`Recorded a decision in ${path}.`], [decided], [path]);
}

/** A git merge driver for README.md and done.md. Git merges the hand-written
 * text around the generated block as usual, and the block is taken from this
 * branch whole, since both sides regenerate it and their versions always
 * clash. It is likely stale after that, so run `index` once the merge is done. */
export function cmdMergeDriver(_rm: Roadmap | null, args: Args): number {
  const paths: string[] = [args.ours, args.base, args.theirs];
  const texts = paths.map(readText);
  const markers = [
    [INDEX_BEGIN, INDEX_END],
    [DONE_BEGIN, DONE_END],
  ] as const;
  const spans = texts.map((text) => {
    for (const [begin, end] of markers) {
      const span = blockSpan(text, begin, end);
      if (span) return span;
    }
    return null;
  });
  let block: string | null = null;
  if (spans.every((s) => s !== null)) {
    const [first] = spans as [number, number][];
    block = (texts[0] as string).slice(first?.[0], first?.[1]);
    paths.forEach((path, i) => {
      const [start, stop] = spans[i] as [number, number];
      const text = texts[i] as string;
      writeFileSync(path, text.slice(0, start) + MERGE_STANDIN + text.slice(stop));
    });
  }

  const result = spawnSync("git", ["merge-file", ...paths], { encoding: "utf8" });
  const status = result.status;
  if (result.error || status === null || status < 0 || status >= 128) {
    throw new UsageError(`git merge-file failed: ${String(result.stderr ?? result.error?.message ?? "").trim()}`);
  }
  if (block !== null) {
    const ours = paths[0] as string;
    writeFileSync(
      ours,
      readText(ours).replaceAll(MERGE_STANDIN, () => block as string),
    );
    err(
      `roadmap: kept this branch's generated block in ${args.path || args.ours};` +
        " run `roadmap index` once the merge is done",
    );
  }
  return status ? 1 : 0;
}
