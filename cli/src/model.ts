/** A Now/Next/Later roadmap kept as one Markdown file per item, checked in CI.
 *
 * Open items live in roadmap/items/<id>.md and closed ones in
 * roadmap/archive/<id>.md. Each file opens with TOML frontmatter fenced by `+++`.
 * It carries the fields a reader would otherwise have to infer from the prose.
 * The prose body is where the argument lives, and no schema tries to parse it.
 *
 * This began as a port of the Python CLI of 1.x (scripts/roadmap.py). Each function ports the
 * Python function of the same name, and prints what it printed. */

import { existsSync, readdirSync } from "node:fs";
import { parse as parseToml, TomlError } from "smol-toml";
import { join, normpath, stem } from "./pathlib.ts";
import { cmp, Day, fromToml, isDict, isInt, readText, repr, str } from "./py.ts";

export const VERSION = "3.1.0";

export const BUCKETS = ["now", "next", "later"] as const;
export type Bucket = (typeof BUCKETS)[number];
export const BUCKET_TITLES: Record<Bucket, string> = { now: "Now", next: "Next", later: "Later" };
export const OUTCOMES = ["shipped", "declined"] as const;
export type Outcome = (typeof OUTCOMES)[number];

/** Why an item closed: a closed set, each reason implying its outcome. The
 * first of each outcome's reasons is its default, which claims nothing more
 * than the outcome; `close --outcome` alone gives it, and an archived entry
 * without `reason` has it. */
export const REASONS = [
  "completed",
  "as-planned",
  "changed",
  "rejected",
  "not-worth-it",
  "superseded",
  "obsolete",
] as const;
export type Reason = (typeof REASONS)[number];

/** The close flags a reason can need or take, beside `--rest`, which any takes. */
export type CloseFlag = "as" | "note" | "by";

export type ReasonSpec = {
  readonly outcome: Outcome;
  /** Flags the reason can't do without. */
  readonly needs: readonly CloseFlag[];
  /** Flags it may take. */
  readonly takes: readonly CloseFlag[];
  /** The words after the outcome, in the closing paragraph and done.md; null for a default. */
  readonly words: string | null;
};

/** Every reason's spec. `satisfies` over the mapped type fails the build on a
 * missing or extra reason, and `as const` keeps each one's outcome literal. */
export const REASON_SPECS = {
  completed: { outcome: "shipped", needs: [], takes: ["as", "note"], words: null },
  "as-planned": { outcome: "shipped", needs: ["as"], takes: ["note"], words: "as planned" },
  changed: { outcome: "shipped", needs: ["as", "note"], takes: [], words: "changed from the plan" },
  rejected: { outcome: "declined", needs: [], takes: ["as", "note"], words: null },
  "not-worth-it": { outcome: "declined", needs: ["note"], takes: ["as"], words: "not worth it" },
  superseded: { outcome: "declined", needs: ["by"], takes: ["as", "note"], words: "superseded by" },
  obsolete: { outcome: "declined", needs: ["note"], takes: ["as"], words: "no longer needed" },
} as const satisfies { readonly [R in Reason]: ReasonSpec };

export type OutcomeOf<R extends Reason> = (typeof REASON_SPECS)[R]["outcome"];
type ReasonsFor<O extends Outcome> = { [R in Reason]: OutcomeOf<R> extends O ? R : never }[Reason];

/** Each outcome's default reason, which must be one of that outcome's. */
export const DEFAULT_REASON = { shipped: "completed", declined: "rejected" } as const satisfies {
  readonly [O in Outcome]: ReasonsFor<O>;
};

export function isOutcome(value: unknown): value is Outcome {
  return (OUTCOMES as readonly unknown[]).includes(value);
}

export function isReason(value: unknown): value is Reason {
  return (REASONS as readonly unknown[]).includes(value);
}

/** An archived item's reason: its own, or its outcome's default when it has
 * none, as every entry closed before 3.1.0 and every default close does.
 * Null when the outcome or the reason is invalid, which `check` reports. */
export function reasonOf(meta: Meta): Reason | null {
  if (!isOutcome(meta.outcome)) return null;
  if (!("reason" in meta)) return DEFAULT_REASON[meta.outcome];
  return isReason(meta.reason) && REASON_SPECS[meta.reason].outcome === meta.outcome ? meta.reason : null;
}

export function assertNever(value: never): never {
  throw new Error(`unexpected ${String(value)}`);
}

export const OPEN_REQUIRED = new Set(["id", "title", "bucket", "rank", "filed"]);
export const OPEN_OPTIONAL = new Set([
  "updated",
  "gate",
  "blocked_on",
  "depends_on",
  "milestone",
  "supersedes",
  "refs",
]);
export const CLOSED_REQUIRED = new Set(["id", "title", "filed", "closed", "outcome"]);
export const CLOSED_OPTIONAL = new Set([
  "updated",
  "gate",
  "depends_on",
  "milestone",
  "supersedes",
  "refs",
  "shipped_as",
  "reason",
  "superseded_by",
  "continued_in",
]);
export const QUEUE_FIELDS = new Set(["bucket", "rank", "blocked_on"]);
export const DATE_FIELDS = ["filed", "updated", "closed"] as const;
export const STRING_FIELDS = [
  "title",
  "gate",
  "blocked_on",
  "supersedes",
  "shipped_as",
  "reason",
  "superseded_by",
  "continued_in",
] as const;

export const INDEX_BEGIN = "<!-- BEGIN INDEX: generated by roadmap.py; edit items/*.md instead -->";
export const INDEX_END = "<!-- END INDEX -->";
export const DONE_BEGIN = "<!-- BEGIN DONE: generated by roadmap.py; edit archive/*.md instead -->";
export const DONE_END = "<!-- END DONE -->";

// What `new` writes as the body. It is an HTML comment, and comments don't
// count as prose, so an item nobody has argued for yet fails the body rule.
export const PLACEHOLDER = "<!-- What is wrong, why it matters, and what done looks like. -->";

// What `merge-driver` puts in place of a generated block while git merges the
// rest of the file around it.
export const MERGE_STANDIN = "<!-- roadmap.py merge-driver: generated block -->";

// The head of decisions.md. `decide` writes it when the file is missing;
// assets/template/decisions.md must stay identical, and a test keeps it so.
export const DECISIONS_INTRO = `# Decisions

Decisions that belong to no single item: conventions, architecture choices,
things this project doesn't do. A decision about one item goes in that item's
prose instead. **Search this file and \`done.md\` before proposing work.**

Record a decision with \`npx --no -- roadmap decide\`. Entries are appended
oldest first, and each entry is **append-only**: \`check --base\` fails on a
changed or removed line from the first entry on. To reverse a decision, record
a new one that says so.
`;

/** Where decisions.md's entries start: its first `## ` line, or the end.
 * Everything from there on is append-only; the intro above it is not. */
export function entriesStart(text: string): number {
  const match = /^## /m.exec(text);
  return match ? match.index : text.length;
}

// Every rule `check` enforces, keyed by the tag printed after each problem.
// README.md's error table has one row per key, and a test keeps them in step.
export const RULES: Record<string, string> = {
  config:
    "roadmap.toml parses, declares each ref kind as a path template containing {}, and each milestone" +
    " as a title and a bare date, plus an optional bare `reached` date",
  frontmatter: "the file opens with +++-fenced frontmatter that parses as TOML",
  schema: "required fields present, none unknown, id is a kebab-case slug matching the filename",
  bucket: "bucket is now, next or later; later <=> blocked_on, or a dependency that is in later",
  rank: "rank is a positive integer, unique within its bucket",
  depends:
    "depends_on names open or shipped items or milestones, each one ahead of the item in bucket and" +
    " rank order; an item due for milestones comes before the items that wait on any of them, and none is due" +
    " for a reached milestone",
  supersedes: "supersedes names a declined archived item: the idea this item tries again",
  reason:
    "an archived item's reason is one of close's reasons, agrees with its outcome, isn't the outcome's default," +
    " and has superseded_by exactly when it is superseded",
  dates: "dates are bare TOML dates, and none predates `filed`",
  body: "the prose body says something (HTML comments don't count)",
  refs: "every ref on an open item resolves in the tree",
  ids: "an id is used once, across open and archived items and milestones",
  links: "every relative link in open items, README.md and done.md resolves",
  generated: "README.md's index and done.md match the item files",
  "append-only":
    "with --base: no archived entry is removed, moved or loses a line, and neither does any entry in decisions.md",
};

/** A release, as roadmap.toml's `version` names it. */
export const PIN = /^\d+\.\d+\.\d+$/;
export const SLUG = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
export const FRONTMATTER = /^\+\+\+\n([\s\S]*?)\n\+\+\+\n?([\s\S]*)$/;

/** A command that cannot run as asked. It is reported as `error: ...` with exit status 2, as argparse does. */
export class UsageError extends Error {}

export class ConfigError extends UsageError {}

export class FrontmatterError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(`${path}: ${reason}`);
    this.path = path;
    this.reason = reason;
  }
}

export class Problem {
  readonly path: string;
  readonly rule: string;
  readonly message: string;
  readonly line: number | null;
  /** The other items and milestones the message names, for a GUI to link
   * to. Not part of `key`: it says nothing the message doesn't. */
  readonly ids: string[];

  constructor(path: string, rule: string, message: string, line: number | null = null, ids: string[] = []) {
    this.path = path;
    this.rule = rule;
    this.message = message;
    this.line = line;
    this.ids = ids;
  }

  /** What makes two problems the same one, as the frozen dataclass compares them. */
  get key(): string {
    return JSON.stringify([this.path, this.rule, this.message, this.line]);
  }

  toString(): string {
    const where = this.line ? `${this.path}:${this.line}` : this.path;
    return `${where}: ${this.message} [${this.rule}]`;
  }
}

/** A named point in time, declared in roadmap.toml. Items wait on one
 * through depends_on, or are due for one or more through `milestone`. */
export class Milestone {
  readonly id: string;
  readonly title: string;
  readonly date: Day;
  /** When a person marked it met, like closing an item; null until then. */
  readonly reached: Day | null;

  constructor(id: string, title: string, date: Day, reached: Day | null = null) {
    this.id = id;
    this.title = title;
    this.date = date;
    this.reached = reached;
  }

  toString(): string {
    return `${this.title} (${this.date})`;
  }
}

/** Where a roadmap lives and how its refs resolve. `root` is what refs are
 * relative to, which is the roadmap directory's parent unless roadmap.toml says
 * otherwise. */
export class Roadmap {
  readonly dir: string;
  readonly root: string;
  readonly refKinds: Map<string, readonly string[]>;
  readonly milestones: Map<string, Milestone>;
  /** The release roadmap.toml pins, for a repo whose package.json doesn't. */
  readonly pin: string | null;

  constructor(
    dir: string,
    root: string,
    refKinds: Map<string, readonly string[]>,
    milestones = new Map(),
    pin: string | null = null,
  ) {
    this.dir = dir;
    this.root = root;
    this.refKinds = refKinds;
    this.milestones = milestones;
    this.pin = pin;
  }

  get config(): string {
    return join(this.dir, "roadmap.toml");
  }

  get itemsDir(): string {
    return join(this.dir, "items");
  }

  get archiveDir(): string {
    return join(this.dir, "archive");
  }

  get readme(): string {
    return join(this.dir, "README.md");
  }

  get done(): string {
    return join(this.dir, "done.md");
  }

  get decisions(): string {
    return join(this.dir, "decisions.md");
  }
}

export type Meta = Record<string, unknown>;

export class Item {
  readonly path: string;
  readonly meta: Meta;
  readonly body: string;
  readonly archived: boolean;
  /** The frontmatter's TOML exactly as written, without the fences. */
  readonly frontmatterRaw: string;

  constructor(path: string, meta: Meta, body: string, archived = false, frontmatterRaw = "") {
    this.path = path;
    this.meta = meta;
    this.body = body;
    this.archived = archived;
    this.frontmatterRaw = frontmatterRaw;
  }

  get id(): string {
    return "id" in this.meta ? str(this.meta.id) : stem(this.path);
  }

  get title(): string {
    return "title" in this.meta ? str(this.meta.title) : this.id;
  }

  get bucket(): string {
    return "bucket" in this.meta ? str(this.meta.bucket) : "";
  }

  get rank(): number {
    return isInt(this.meta.rank) ? this.meta.rank : 0;
  }
}

// --- loading ----------------------------------------------------------------

/** Read roadmap.toml if there is one. `files` is always a ref kind, meaning
 * a path relative to the root. Any other kind must be declared. */
export function openRoadmap(directory: string): Roadmap {
  const dir = join(directory);
  const configPath = join(dir, "roadmap.toml");
  let config: Meta = {};
  if (existsSync(configPath)) {
    try {
      config = fromToml(parseToml(readText(configPath), { integersAsBigInt: true })) as Meta;
    } catch (exc) {
      if (!(exc instanceof TomlError)) throw exc;
      throw new ConfigError(`${configPath}: malformed TOML: ${tomlReason(exc)} [config]`);
    }
  }
  const unknown = Object.keys(config).filter((k) => !["version", "root", "refs", "milestones"].includes(k));
  if (unknown.length) throw new ConfigError(`${configPath}: unknown key(s) ${unknown.sort().join(", ")} [config]`);
  const root = "root" in config ? config.root : "..";
  if (typeof root !== "string") throw new ConfigError(`${configPath}: root must be a path string [config]`);
  const refs = "refs" in config ? config.refs : {};
  if (!isDict(refs)) throw new ConfigError(`${configPath}: refs must be a table of path templates [config]`);

  const kinds = new Map<string, readonly string[]>([["files", ["{}"]]]);
  for (const [kind, value] of Object.entries(refs)) {
    const templates = typeof value === "string" ? [value] : value;
    if (
      !(
        Array.isArray(templates) &&
        templates.length &&
        templates.every((t) => typeof t === "string" && t.includes("{}"))
      )
    ) {
      throw new ConfigError(
        `${configPath}: refs.${kind} must be a path template containing {}, or a list of them [config]`,
      );
    }
    kinds.set(kind, templates as string[]);
  }
  const pin = "version" in config ? config.version : null;
  if (pin !== null && !(typeof pin === "string" && PIN.test(pin))) {
    throw new ConfigError(`${configPath}: version must be a release such as "${VERSION}" [config]`);
  }
  const rootPath = normpath(join(dir, root));
  return new Roadmap(dir, rootPath, kinds, milestonesOf(config, configPath), pin);
}

/** The [milestones] table: a kebab-case id per milestone, each with a title
 * and a bare TOML date. */
function milestonesOf(config: Meta, configPath: string): Map<string, Milestone> {
  const table = "milestones" in config ? config.milestones : {};
  if (!isDict(table)) {
    throw new ConfigError(
      `${configPath}: milestones must be a table, e.g. beta = { title = "...", date = ... } [config]`,
    );
  }
  const milestones = new Map<string, Milestone>();
  for (const [mid, spec] of Object.entries(table)) {
    if (!SLUG.test(mid))
      throw new ConfigError(`${configPath}: milestone id ${repr(mid)} is not a kebab-case slug [config]`);
    const keys = isDict(spec) ? Object.keys(spec).sort() : [];
    const title = isDict(spec) ? spec.title : undefined;
    const date = isDict(spec) ? spec.date : undefined;
    const reached = isDict(spec) && "reached" in spec ? spec.reached : null;
    if (
      !["date,title", "date,reached,title"].includes(keys.join()) ||
      !(typeof title === "string" && title.trim() && date instanceof Day) ||
      !(reached === null || reached instanceof Day)
    ) {
      throw new ConfigError(
        `${configPath}: milestones.${mid} must be { title = "...", date = 2026-12-01 }, with a bare TOML date,` +
          ` and optionally reached = 2026-12-01 once it is met [config]`,
      );
    }
    milestones.set(mid, new Milestone(mid, title, date, reached));
  }
  return milestones;
}

/** A parse error in one line, the way tomllib words it: what went wrong, then where. */
export function tomlReason(exc: TomlError): string {
  const what = exc.message.split("\n")[0]?.replace(/^Invalid TOML document: /, "") ?? exc.message;
  return `${what[0]?.toUpperCase() ?? ""}${what.slice(1)} (at line ${exc.line}, column ${exc.column})`;
}

export function parseTomlMeta(text: string): Meta {
  return fromToml(parseToml(text, { integersAsBigInt: true })) as Meta;
}

/** Split one item file into its metadata and its prose. Given `text`, parse
 * that as the file's contents instead of reading it. Throws
 * FrontmatterError, with the path in the message, on anything the TOML
 * parser or the fence rejects. */
export function parse(path: string, archived = false, text?: string): Item {
  const match = FRONTMATTER.exec(text ?? readText(path));
  if (match === null) throw new FrontmatterError(path, "no +++-fenced TOML frontmatter at the top of the file");
  let meta: Meta;
  try {
    meta = parseTomlMeta(match[1] ?? "");
  } catch (exc) {
    if (!(exc instanceof TomlError)) throw exc;
    throw new FrontmatterError(path, `malformed TOML frontmatter: ${tomlReason(exc)}`);
  }
  return new Item(path, meta, match[2] ?? "", archived, match[1] ?? "");
}

/** Every open item, in index order (by bucket, then rank). Every archived
 * item, in done.md order (newest first). And every file that would not parse,
 * as problems, so one broken file doesn't hide the rest. */
export function load(rm: Roadmap): [Item[], Item[], Problem[]] {
  const [items, problems] = loadDir(rm.itemsDir, false);
  const [archived, more] = loadDir(rm.archiveDir, true);
  const order = (i: Item) => {
    const index = BUCKETS.indexOf(i.bucket as Bucket);
    return index === -1 ? BUCKETS.length : index;
  };
  items.sort((a, b) => cmp([order(a), a.rank, a.id], [order(b), b.rank, b.id]));
  archived.sort((a, b) => cmp([a.id], [b.id]));
  archived.sort((a, b) => cmp([closedKey(b)], [closedKey(a)]));
  return [items, archived, [...problems, ...more]];
}

function closedKey(item: Item): string {
  return "closed" in item.meta ? str(item.meta.closed) : "";
}

/** The `*.md` files in a directory, sorted, as `sorted(directory.glob("*.md"))`. */
export function markdownFiles(directory: string): string[] {
  let names: string[];
  try {
    names = readdirSync(directory, { withFileTypes: true })
      .filter((e) => e.name.endsWith(".md") && !e.isDirectory())
      .map((e) => e.name);
  } catch {
    return [];
  }
  return names.sort((a, b) => cmp([a], [b])).map((n) => join(directory, n));
}

function loadDir(directory: string, archived: boolean): [Item[], Problem[]] {
  const items: Item[] = [];
  const problems: Problem[] = [];
  for (const path of markdownFiles(directory)) {
    try {
      items.push(parse(path, archived));
    } catch (exc) {
      if (!(exc instanceof FrontmatterError)) throw exc;
      problems.push(new Problem(path, "frontmatter", exc.reason));
    }
  }
  return [items, problems];
}
