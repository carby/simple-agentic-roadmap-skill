/** The `--json` contract and `export`'s snapshot, for a GUI, scripts and
 * agents. With `--json`, stdout holds exactly one JSON document whatever
 * happens, carrying `schema`, `ok` and `warnings`; a failure adds `rule` and
 * `message`. docs/json.md documents every field. Adding a field keeps
 * SCHEMA; removing, renaming or retyping one moves it, and
 * test/fixtures/json-schema-<SCHEMA>.json holds the shape the tests keep. */

import { gitStatus, lastCommits } from "./git.ts";
import { type Item, load, type Problem, type Roadmap, reasonOf, UsageError, VERSION } from "./model.ts";
import { parent, relpath, resolve, stem } from "./pathlib.ts";
import { cmp, Float, isDict, jsonDumps } from "./py.ts";
import { awaited, byIdOf, dependsOn, dueIds, positionKey, waitsOf } from "./rules.ts";

export const SCHEMA = 1;

/** What a JSON-mode run has gathered to print: the warnings that would
 * otherwise go to stderr. */
export class JsonContext {
  readonly warnings: string[] = [];
}

/** A command that failed in JSON mode, carrying the rule its document names. */
export class JsonFailure extends Error {
  readonly rule: string;
  readonly code: number;
  readonly extra: Record<string, unknown>;

  constructor(rule: string, message: string, code: number, extra: Record<string, unknown> = {}) {
    super(message);
    this.rule = rule;
    this.code = code;
    this.extra = extra;
  }
}

/** A path as the documents give it: relative to the roadmap directory, as
 * `export` gives item paths. */
export function dirPath(rm: Roadmap, path: string): string {
  return relpath(resolve(path), resolve(rm.dir));
}

/** A problem as a document. `id` is the item the problem sits on (the file's
 * stem, for a file in items/ or archive/), else null; `ids` are the other
 * items and milestones its message names. */
export function problemDoc(rm: Roadmap, p: Problem): Record<string, unknown> {
  const folder = resolve(parent(p.path));
  const inItems = folder === resolve(rm.itemsDir) || folder === resolve(rm.archiveDir);
  return {
    path: dirPath(rm, p.path),
    id: inItems && p.path.endsWith(".md") ? stem(p.path) : null,
    rule: p.rule,
    line: p.line,
    message: p.message,
    ids: p.ids,
  };
}

/** A write command refused because its result would break the roadmap. The
 * message is the text a person reads; the JSON document carries the problems,
 * made into documents here, where the roadmap is known. */
export class RefusalError extends UsageError {
  readonly command: string;
  readonly id: string | null;
  readonly doing: string;
  readonly problems: Record<string, unknown>[];

  constructor(rm: Roadmap, command: string, id: string | null, doing: string, problems: Problem[]) {
    super(`${doing} would break the roadmap:\n${problems.map((p) => `  ${p}`).join("\n")}`);
    this.command = command;
    this.id = id;
    this.doing = doing;
    this.problems = problems.map((p) => problemDoc(rm, p));
  }

  failure(): JsonFailure {
    return new JsonFailure("refused", `${this.doing} would break the roadmap`, 2, {
      command: this.command,
      id: this.id,
      problems: this.problems,
    });
  }
}

/** Where an open item sits, as a write result gives it. */
export type Place = { bucket: string; rank: number };

/** One item a write command changed. */
export type Change = {
  id: string | null;
  change: "created" | "moved" | "shifted" | "closed" | "decided";
  path: string;
  before: Place | null;
  after: Place | null;
  [extra: string]: unknown;
};

/** One document on stdout. */
export function emit(ctx: JsonContext, doc: Record<string, unknown>): void {
  process.stdout.write(`${dumps({ schema: SCHEMA, ok: true, warnings: ctx.warnings, ...doc })}\n`);
}

export function emitFailure(ctx: JsonContext, failure: JsonFailure): number {
  process.stdout.write(
    `${dumps({
      schema: SCHEMA,
      ok: false,
      warnings: ctx.warnings,
      rule: failure.rule,
      message: failure.message,
      ...failure.extra,
    })}\n`,
  );
  return failure.code;
}

/** jsonDumps, with a non-finite TOML float (`rank = nan`) written as the
 * string TOML spells it, so the document is always valid JSON. */
export function dumps(value: unknown): string {
  return jsonDumps(finite(value));
}

function finite(value: unknown): unknown {
  if (value instanceof Float && !Number.isFinite(value.value)) return String(value);
  if (typeof value === "number" && !Number.isFinite(value)) return String(new Float(value));
  if (Array.isArray(value)) return value.map(finite);
  if (isDict(value)) return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, finite(v)]));
  return value;
}

/** Everything a GUI shows, read once: the open items in queue order, the
 * archived ones in done.md order, the milestones by date, the edges both
 * ways, each open item's readiness as the index computes it, each file's
 * last commit, and git's branch and state. A file that won't parse is
 * listed in `unreadable` and named in a warning, rather than failing the
 * whole snapshot, so one file mid-edit doesn't blank the GUI. Without
 * `useGit`, git is never started. */
export function snapshot(rm: Roadmap, ctx: JsonContext, useGit = true): Record<string, unknown> {
  const [open, archived, problems] = load(rm);
  open.sort((a, b) => cmp([...positionKey(a, 9), a.id], [...positionKey(b, 9), b.id]));
  const everything = [...open, ...archived];
  const byId = byIdOf(everything);
  const dir = resolve(rm.dir);
  const committed = useGit ? lastCommits(rm, [rm.itemsDir, rm.archiveDir])[0] : null;

  const dependents = new Map<string, string[]>();
  for (const item of everything) {
    for (const dep of new Set(dependsOn(item))) {
      if (dep === item.id) continue;
      dependents.set(dep, [...(dependents.get(dep) ?? []), item.id]);
    }
  }

  const common = (item: Item) => ({
    id: item.id,
    path: relpath(resolve(item.path), dir),
    archived: item.archived,
    frontmatter: item.meta,
    frontmatter_raw: item.frontmatterRaw,
    body: item.body,
    committed: committed?.get(resolve(item.path)) ?? null,
    depends_on: dependsOn(item),
    due: dueIds(item),
    dependents: dependents.get(item.id) ?? [],
  });

  const unreadable = problems.map((p) => ({ path: relpath(resolve(p.path), dir), message: p.message }));
  for (const u of unreadable) ctx.warnings.push(`${u.path}: ${u.message}; left out of the snapshot`);

  const milestones = [...rm.milestones.values()]
    .sort((a, b) => cmp([a.date.ordinal, a.id], [b.date.ordinal, b.id]))
    .map((m) => ({
      id: m.id,
      title: m.title,
      date: m.date,
      reached: m.reached,
      due: everything.filter((i) => dueIds(i).includes(m.id)).map((i) => i.id),
      waiting: everything.filter((i) => awaited(i, byId, rm.milestones).some((w) => w.id === m.id)).map((i) => i.id),
    }));

  return {
    version: VERSION,
    dir,
    git: useGit ? gitStatus(rm) : null,
    milestones,
    items: open.map((item) => {
      const waits = waitsOf(item, byId, rm.milestones);
      return { ...common(item), state: waits.state, waits_on: { items: waits.items, milestones: waits.milestones } };
    }),
    archived: archived.map((item) => ({ ...common(item), reason: reasonOf(item.meta) })),
    unreadable,
  };
}
