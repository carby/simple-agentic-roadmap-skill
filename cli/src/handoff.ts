/** A globally installed `roadmap` hands off to the copy a repo pins in its
 * package.json, the way globally installed tools defer to a project's own
 * version, so everyone in the repo runs the version its lockfile names. */

import { existsSync, readFileSync, realpathSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { PACKAGE_NAME, PACKAGE_ROOT, pinsPackage } from "./package.ts";

/** Any non-empty value skips the hand-off. A handed-off run has it set, so it
 * never hands off again. */
export const NO_HANDOFF = "ROADMAP_NO_HANDOFF";

/** The bin of the copy the repo around `cwd` pins, if it isn't this one.
 * Only the nearest package.json counts, and the search stops at the git root:
 * a copy installed above the repo, such as a stray one in `~/node_modules`, is
 * never used, even in a repo whose package.json sits in a subfolder. */
export function localInstall(cwd = process.cwd(), self = PACKAGE_ROOT): string | null {
  let dir = resolve(cwd);
  while (!existsSync(join(dir, "package.json"))) {
    const up = dirname(dir);
    if (up === dir || existsSync(join(dir, ".git"))) return null;
    dir = up;
  }
  if (!pinsPackage(dir)) return null;
  const root = join(dir, "node_modules", PACKAGE_NAME);
  const bin = join(root, "bin", "roadmap.js");
  if (!existsSync(bin)) return null;
  return realpathSync(root) === realpathSync(self) ? null : bin;
}

/** The line a hand-off writes on stderr, naming the copy and its version. The
 * repo chooses both, so it is always exactly one line. */
export function handoffNotice(local: string): string {
  const root = dirname(dirname(local));
  let version = "(unknown version)";
  try {
    const found = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;
    if (typeof found === "string" && /^\d{1,9}\.\d{1,9}\.\d{1,9}[-+.\w]{0,50}$/.test(found)) version = found;
  } catch {
    // No package.json, or an odd one.
  }
  const shown = root.replace(/[\p{C}\p{Zl}\p{Zp}]/gu, "?");
  return `roadmap: handing off to ${PACKAGE_NAME} ${version} in ${shown}, which package.json pins`;
}
