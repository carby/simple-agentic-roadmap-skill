// What the GitHub Action runs `check` with:
//   1. the action's `package` input, if set (this repo's CI passes a tarball);
//   2. the exact version in the repo's package-lock.json (v1, v2 or v3); any
//      other value there, such as a file: path, is an error;
//   3. the range in its package.json, if it is plain semver;
//   4. the `version` that <roadmap dir>/roadmap.toml pins, for a repo that
//      runs the global CLI instead of pinning the package in package.json;
//   5. the action's own version.
// pnpm and yarn lockfiles aren't read; those repos get step 3.
// The repo may choose which release runs, never what code, so nothing it says
// becomes a path or a URL. Only the input, the workflow's own, can name a file.

import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const NAME = "simple-agentic-roadmap-skill";

function json(path) {
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return null;
  }
}

export const EXACT = /^\d+\.\d+\.\d+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/;

/** A range of registry versions: no workspace:, file:, link:, npm:, git or URL
 * specs, and nothing that starts with a dot, which npm takes for a folder. */
function plainRange(range) {
  return (
    typeof range === "string" && /^[\s\d.xX*^~<>=|-]+$/.test(range) && /\d|\*|x/i.test(range) && !/^\s*\./.test(range)
  );
}

const PART = String.raw`(\d+|[xX*])`;
const PARTIAL = new RegExp(`^=?${PART}(?:\\.${PART}(?:\\.${PART}(-[0-9A-Za-z.-]+)?)?)?$`);
const ALL = [0, 0, 0];
const NONE = [Number.POSITIVE_INFINITY, 0, 0];

const compare = (a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];
const triple = (version) => version.split("-")[0].split(".").map(Number);

/** The releases one comparator allows, as [from, up to but not including].
 * Only releases are ever compared, so a prerelease in a range only moves a
 * bound. Null if it can't be read. */
function bounds(op, partial) {
  const match = PARTIAL.exec(partial);
  if (!match) return null;
  const given = match.slice(1, 4);
  const wild = given.findIndex((part) => part === undefined || !/^\d/.test(part));
  const known = wild === -1 ? 3 : wild;
  const low = [0, 1, 2].map((i) => (i < known ? Number(given[i]) : 0));
  /** The first version above all that start with low's first `n` parts. */
  const above = (n) => (n === 0 ? NONE : [0, 1, 2].map((i) => (i < n - 1 ? low[i] : i === n - 1 ? low[i] + 1 : 0)));
  const pre = known === 3 && match[4] !== undefined;
  switch (op) {
    case ">=":
      return [low, NONE];
    case ">":
      return [pre ? low : above(known), NONE];
    case "<":
      return [ALL, low];
    case "<=":
      return [ALL, pre ? low : known === 0 ? NONE : above(known)];
    case "~":
    case "~>":
      return [low, above(Math.min(known, 2))];
    case "^": {
      const first = low.findIndex((n, i) => i < known && n > 0);
      return [low, above(first === -1 ? known : first + 1)];
    }
    default:
      return pre ? [NONE, NONE] : [low, above(known)];
  }
}

/** The intervals a range allows, one per `||` part, read as npm reads it. */
function intervals(range) {
  return range.split("||").map((set) => {
    const hyphen = /^\s*(\S+)\s+-\s+(\S+)\s*$/.exec(set);
    const comparators = hyphen
      ? [
          [">=", hyphen[1]],
          ["<=", hyphen[2]],
        ]
      : set
          .replace(/(>=|<=|~>|[<>=^~])\s+/g, "$1")
          .split(/\s+/)
          .filter(Boolean)
          .map((word) => {
            const [, op, partial] = /^(>=|<=|~>|[<>=^~])?(.*)$/.exec(word);
            // As npm's semver: only ^, ~ and a hyphen range let a number follow a wildcard.
            const stray = !/[~^]/.test(op ?? "") && /[xX*].*\.\d/.test(partial.split("-")[0]);
            return [op, stray ? "" : partial];
          });
    let from = ALL;
    let to = NONE;
    for (const [op, partial] of comparators) {
      const both = bounds(op, partial);
      if (!both) throw new Error(`can't read the version range ${JSON.stringify(range)}`);
      if (compare(both[0], from) > 0) from = both[0];
      if (compare(both[1], to) < 0) to = both[1];
    }
    return [from, to];
  });
}

/** Whether a release is in a range. A prerelease never is. */
export function satisfies(version, range) {
  if (version.includes("-")) return false;
  const v = triple(version);
  return intervals(range).some(([from, to]) => compare(v, from) >= 0 && compare(v, to) < 0);
}

export function below(version, floor) {
  const order = compare(triple(version), triple(floor));
  return order < 0 || (order === 0 && version.includes("-"));
}

const OLDEST = "2.0.0";

/** The release a range means, as npm picks it: `latest` if it fits and isn't
 * deprecated, else the highest that isn't, else the highest.
 * `versions` maps each release to whether it is deprecated. */
export function choose(range, versions, latest) {
  const fits = [...versions.keys()]
    .filter((v) => EXACT.test(v) && !below(v, OLDEST) && satisfies(v, range))
    .sort((a, b) => compare(triple(b), triple(a)));
  if (fits.includes(latest) && !versions.get(latest)) return latest;
  const found = fits.find((v) => !versions.get(v)) ?? fits[0];
  if (found) return found;
  throw new Error(
    `no release of ${NAME} from ${OLDEST} on fits ${JSON.stringify(range)}; the action runs nothing older`,
  );
}

function release(version) {
  if (below(version, OLDEST)) {
    throw new Error(`${NAME}@${version} is older than ${OLDEST}, the oldest release the action runs; move the pin up`);
  }
  return { kind: "release", version };
}

const spec = (range) => (EXACT.test(range) ? release(range) : { kind: "range", range });

/** The package input, told apart by how it is written alone: a file in the
 * repo can't change what a spec means. */
function fromInput(repo, input, home) {
  const takes = `the package input takes ${NAME}, with a version or range after @ if you like, a path to a release's .tgz, or a path to a roadmap.mjs`;
  const refuse = (why) => new Error(`${takes}. ${why}: ${input}`);
  if (input === NAME) return spec("*");
  if (input.startsWith(`${NAME}@`)) {
    const range = input.slice(NAME.length + 1);
    if (range === "latest") return spec("*");
    if (EXACT.test(range) || plainRange(range)) return spec(range);
    throw refuse("That isn't a version or a range");
  }

  let path = input;
  if (/^file:\/\//i.test(input)) path = fileURLToPath(input);
  else if (input.startsWith("file:")) path = input.slice("file:".length);
  // One folder and a name is a GitHub repo to npm, and stays one here.
  else if (!/^(\.|\/|~\/|\\|[a-z]:[\\/])/i.test(input) && (/[:@]/.test(input) || /^[^/]+\/[^/]+$/.test(input))) {
    throw refuse("Git, GitHub shorthand, URLs and other packages aren't run (write ./ first for a file)");
  }
  const kind = /\.(tgz|tar\.gz|tar)$/i.test(path) ? "tarball" : /\.mjs$/i.test(path) ? "file" : null;
  if (!kind) throw refuse("Folders and other files aren't run: pack it with `npm pack`");
  return { kind, path: resolve(repo, path.startsWith("~/") ? join(home, path.slice(2)) : path) };
}

/** The release roadmap.toml pins: a top-level `version = "x.y.z"` line,
 * read without a TOML parser, which this script doesn't have. */
function tomlPin(path) {
  let text;
  try {
    text = readFileSync(path, "utf8");
  } catch {
    return null;
  }
  const top = text.split(/^\[/m)[0];
  return /^version\s*=\s*"(\d+\.\d+\.\d+)"\s*(?:#.*)?$/m.exec(top)?.[1] ?? null;
}

/** [what to run, where that came from]. What is `release` with a version,
 * `range` with a range, or `tarball` or `file` with a path. */
export function decide(repo, actionDir, input = "", roadmapDir = "roadmap", home = homedir()) {
  if (input.trim()) return [fromInput(repo, input.trim(), home), "the package input"];
  const lock = json(join(repo, "package-lock.json"));
  const locked = lock?.packages?.[`node_modules/${NAME}`]?.version ?? lock?.dependencies?.[NAME]?.version;
  if (locked !== undefined) {
    if (typeof locked !== "string" || !EXACT.test(locked)) {
      throw new Error(`package-lock.json's version of ${NAME} isn't an exact release: ${JSON.stringify(locked)}`);
    }
    return [release(locked), "package-lock.json"];
  }
  const manifest = json(join(repo, "package.json"));
  const range = manifest?.devDependencies?.[NAME] ?? manifest?.dependencies?.[NAME];
  if (plainRange(range)) return [spec(range), "package.json"];
  const pin = tomlPin(join(repo, roadmapDir, "roadmap.toml"));
  if (pin) return [release(pin), `${roadmapDir}/roadmap.toml`];
  return [release(json(join(actionDir, "package.json"))?.version), "the action's own version"];
}
