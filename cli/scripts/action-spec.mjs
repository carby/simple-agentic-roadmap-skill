#!/usr/bin/env node
// Which package the GitHub Action runs `check` with, printed as an npm spec:
//   1. the action's `package` input, if set (this repo's CI passes a tarball),
//      a path in it made absolute: the action installs from another folder;
//   2. the exact version in the repo's package-lock.json (v1, v2 or v3); any
//      other value there, such as a file: path, is an error;
//   3. the range in its package.json, if it is plain semver;
//   4. the `version` that <roadmap dir>/roadmap.toml pins, for a repo that
//      runs the global CLI instead of pinning the package in package.json;
//   5. the action's own version.
// pnpm and yarn lockfiles aren't read; those repos get step 3.
// Usage: action-spec.mjs <repo dir> <action dir> [<package input>] [<roadmap dir>]

import { readFileSync, realpathSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

export const NAME = "simple-agentic-roadmap-skill";

function json(path) {
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch {
    return null;
  }
}

const EXACT = /^\d+\.\d+\.\d+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/;

/** A range npm can resolve from the registry: no workspace:, file:, link:, npm:, git or URL specs,
 * and nothing that starts with a dot, which npm takes for a folder. */
function plainRange(range) {
  return (
    typeof range === "string" && /^[\s\d.xX*^~<>=|-]+$/.test(range) && /\d|\*|x/i.test(range) && !/^\s*\./.test(range)
  );
}

/** What npm reads as a relative path: anything that starts with a dot, and a
 * tarball's name, in any case, alone or two or more folders down (one folder and
 * a name is a GitHub repo). */
const PATH = /^\.|^(?![^/]+\/[^/]+$)[^:@]+\.(tgz|tar\.gz|tar)$/i;

/** The package input with a relative path in it resolved against the repo. */
function fromRepo(repo, spec) {
  if (spec.startsWith("file:")) {
    const path = spec.slice("file:".length);
    return /^(\/|~\/)/.test(path) ? spec : `file:${resolve(repo, path)}`;
  }
  return PATH.test(spec) && !/^(\/|~\/)/.test(spec) ? resolve(repo, spec) : spec;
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

/** [spec, where it came from] */
export function resolveSpec(repo, actionDir, input = "", roadmapDir = "roadmap") {
  if (input.trim()) return [fromRepo(repo, input.trim()), "the package input"];
  const lock = json(join(repo, "package-lock.json"));
  const locked = lock?.packages?.[`node_modules/${NAME}`]?.version ?? lock?.dependencies?.[NAME]?.version;
  if (locked !== undefined) {
    // npm would take a path or a URL here, and run what it finds.
    if (typeof locked !== "string" || !EXACT.test(locked)) {
      throw new Error(`package-lock.json's version of ${NAME} isn't an exact release: ${JSON.stringify(locked)}`);
    }
    return [`${NAME}@${locked}`, "package-lock.json"];
  }
  const manifest = json(join(repo, "package.json"));
  const range = manifest?.devDependencies?.[NAME] ?? manifest?.dependencies?.[NAME];
  if (plainRange(range)) return [`${NAME}@${range}`, "package.json"];
  const config = join(repo, roadmapDir, "roadmap.toml");
  const pin = tomlPin(config);
  if (pin) return [`${NAME}@${pin}`, `${roadmapDir}/roadmap.toml`];
  const own = json(join(actionDir, "package.json"))?.version;
  return [`${NAME}@${own}`, "the action's own version"];
}

// Compared as URLs of the real file: a space or a symlink in the path mustn't
// make the script print nothing.
if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  const [repo = ".", actionDir = ".", input = "", roadmapDir = "roadmap"] = process.argv.slice(2);
  let spec;
  let source;
  try {
    [spec, source] = resolveSpec(repo, actionDir, input, roadmapDir || "roadmap");
  } catch (exc) {
    console.error(`::error::${exc.message}`);
    process.exit(1);
  }
  if (source === "the action's own version") {
    console.error(`::notice::${NAME} isn't pinned in this repo; using ${spec}, the action's own version`);
  }
  console.log(spec);
}
