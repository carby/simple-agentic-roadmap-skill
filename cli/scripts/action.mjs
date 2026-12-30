// What the GitHub Action does, started by action-main.mjs: runs the pinned release's single file, roadmap.mjs, with
// this Node, without npm. It runs in the checked repo, which comes from a pull
// request: it may choose which release runs, never what code.

import { spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { download, extractCli, fetchMetadata, readSettings, sha512 } from "./action-fetch.mjs";
import { below, choose, decide, NAME } from "./action-spec.mjs";

const SCRIPTS = join(fileURLToPath(import.meta.url), "..");

/** A workflow command, escaped so that a value from the repo can't add one. */
export function command(name, message) {
  const escaped = message.replaceAll("%", "%25").replaceAll("\r", "%0D").replaceAll("\n", "%0A");
  return `::${name}::${escaped}`;
}

/** A line on stdout, written before anything started next can write. */
const print = (line) => new Promise((done) => process.stdout.write(`${line}\n`, done));

/** The environment the CLI gets: the workflow's, without what could publish,
 * or write to the run, and with git held to what 3.1.2 allows. */
export function cliEnv(env) {
  const secret =
    /^(ACTIONS_|INPUT_|(NODE_AUTH_TOKEN|NPM_TOKEN)$|npm_config_.*(auth|token|password|username|otp|key|cert))/i;
  const clean = Object.fromEntries(Object.entries(env).filter(([name]) => !secret.test(name)));
  // For releases that don't set these themselves: keep git off a repo planted
  // in a folder, and its commands off. Added after any the workflow set.
  let n = Number.parseInt(clean.GIT_CONFIG_COUNT, 10) || 0;
  for (const [key, value] of [
    ["safe.bareRepository", "explicit"],
    ["core.fsmonitor", ""],
    ["core.hooksPath", devNull],
    ["log.showSignature", "false"],
  ]) {
    clean[`GIT_CONFIG_KEY_${n}`] = key;
    clean[`GIT_CONFIG_VALUE_${n}`] = value;
    n++;
  }
  clean.GIT_CONFIG_COUNT = String(n);
  clean.ROADMAP_NO_HANDOFF = "1";
  return clean;
}

/** The releases the action carries: {version: {sha256, tarball}}. */
const table = (releases) => JSON.parse(readFileSync(join(releases, "table.json"), "utf8"));

// The files are named .mjs.txt so that CodeQL doesn't scan them: they are
// builds of sources it scans, and released ones can't be changed.
function carried(releases, version) {
  const bytes = readFileSync(join(releases, `${version}.mjs.txt`));
  if (createHash("sha256").update(bytes).digest("hex") !== table(releases)[version].sha256) {
    throw new Error(`the action's copy of ${NAME} ${version} isn't the released file: refused`);
  }
  return bytes;
}

/** [the CLI's bytes, its version if it is a release] */
async function obtain(what, { env, cwd, releases, ...options }) {
  if (what.kind === "file") return [readFileSync(what.path), null];
  const own = table(releases);
  if (what.kind === "tarball") {
    const bytes = readFileSync(what.path);
    const integrity = sha512(bytes);
    const version = Object.keys(own).find((v) => own[v].tarball === integrity);
    return version ? [carried(releases, version), version] : [extractCli(bytes), null];
  }
  let { version } = what;
  if (version && Object.hasOwn(own, version)) return [carried(releases, version), version];
  const settings = readSettings(env, cwd);
  for (const warning of settings.warnings) console.log(command("warning", warning));
  const metadata = await fetchMetadata(settings, options);
  if (what.kind === "range") {
    const versions = new Map(Object.keys(own).map((v) => [v, false]));
    for (const [v, doc] of Object.entries(metadata.versions)) versions.set(v, Boolean(doc?.deprecated));
    version = choose(what.range, versions, metadata["dist-tags"]?.latest);
    if (Object.hasOwn(own, version)) return [carried(releases, version), version];
  }
  return [extractCli(await download(metadata, version, settings, options)), version];
}

/** Returns the exit code. `options` are for the tests: the keys a download is
 * checked against, the folder of carried releases and the like. */
export async function main({
  env = process.env,
  cwd = process.cwd(),
  releases = join(SCRIPTS, "releases"),
  nodeVersion = process.versions.node,
  platform = process.platform,
  ...options
} = {}) {
  try {
    if (Number.parseInt(nodeVersion, 10) < 22) {
      throw new Error(`the roadmap check needs Node 22 or newer to run the action, not ${nodeVersion}`);
    }
    const dir = env.INPUT_DIR ?? "roadmap";
    const base = env.INPUT_BASE ?? "";
    const [what, source] = decide(cwd, join(SCRIPTS, ".."), env.INPUT_PACKAGE, dir || "roadmap", env.HOME || undefined);
    if (source === "the action's own version") {
      console.log(
        command("notice", `${NAME} isn't pinned in this repo; using ${what.version}, the action's own version`),
      );
    }
    const [bytes, version] = await obtain(what, { ...options, env, cwd, releases });
    // Older releases start a bare `git`, which Windows looks for in the repo first.
    if (platform === "win32" && base && version && below(version, "3.1.1")) {
      throw new Error(`on Windows, \`base\` needs ${NAME} 3.1.1 or newer, not ${version}: move the pin up`);
    }
    // What was checked is what runs: a copy of those bytes, outside the repo.
    const work = mkdtempSync(join(env.RUNNER_TEMP || tmpdir(), "roadmap-action-"));
    try {
      const cli = join(work, "roadmap.mjs");
      writeFileSync(cli, bytes);
      const name = version ? `${NAME}@${version}` : what.path;
      console.log(`Running ${name} (${source})`.replace(/[\r\n]/g, " "));
      // Still in the repo, where `dir` and `base` mean what they say.
      const args = [cli, "check", "--dir", dir, ...(base ? ["--base", base] : [])];
      // The CLI prints names from the repo, which could read as workflow
      // commands. The runner reads none until the token comes back, and the CLI
      // never sees it. Its stderr joins stdout, to stay between the two lines.
      const token = randomUUID();
      await print(`::stop-commands::${token}`);
      let run;
      try {
        run = spawnSync(process.execPath, args, { cwd, env: cliEnv(env), stdio: [0, 1, 1] });
      } finally {
        // On a line of its own, also when the CLI was killed in the middle of one.
        await print(`\n::${token}::`);
      }
      if (run.error) throw run.error;
      return run.status ?? 1; // null when a signal killed it
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  } catch (exc) {
    console.log(command("error", exc.message));
    return 1;
  }
}
