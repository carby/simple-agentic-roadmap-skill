// The action's entry point. It does its work whenever it is started: no check of
// how it was started can make it do nothing and pass.

import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { main } from "./action.mjs";
import { readSettings } from "./action-fetch.mjs";

/** Node reads its proxy and CA settings only as it starts, so the action
 * starts itself again with them. */
function relaunch() {
  const env = { ...process.env, NODE_USE_ENV_PROXY: "1" };
  try {
    const { cafile } = readSettings(process.env, process.cwd());
    if (cafile) env.NODE_EXTRA_CA_CERTS = cafile;
  } catch {} // the run that needs the settings reports it
  const self = fileURLToPath(import.meta.url);
  const run = spawnSync(process.execPath, [self, "--relaunched"], { env, stdio: "inherit" });
  return run.status ?? 1;
}

process.exitCode = process.argv[2] === "--relaunched" ? await main() : relaunch();
