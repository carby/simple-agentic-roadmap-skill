// The GitHub Action from its inputs to the CLI's exit code, in a repo, as a
// subprocess. A stand-in CLI reports how it was started. Downloads come from a
// local registry signing with a key made here, so nothing uses the network.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { mkdirSync, readdirSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { createServer, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { devNull } from "node:os";
import { join } from "node:path";
import { describe, type TestContext, test } from "node:test";
import { pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";
// @ts-expect-error: a plain .mjs script with no type declarations
import { cliEnv, command } from "../scripts/action.mjs";
// @ts-expect-error: the same
import { NAME } from "../scripts/action-spec.mjs";
import { contains, excludes, REPO, tempDir, write } from "./helpers.ts";

const ACTION = join(REPO, "scripts", "action.mjs");
const ENTRY = join(REPO, "scripts", "action-main.mjs");

/** A CLI that says how it was started, and exits with STAND_IN_EXIT. */
const stand = (label: string) => `
import { writeSync } from "node:fs";
if (process.env.STAND_IN_FORGE) {
  console.log("::error title=forged::out");
  console.error("::error title=forged::err");
}
if (process.env.STAND_IN_KILL) {
  writeSync(1, "cut sho");
  process.kill(process.pid, "SIGKILL");
}
console.log("REPORT " + JSON.stringify({
  label: ${JSON.stringify(label)}, argv: process.argv.slice(2), file: process.argv[1], cwd: process.cwd(), env: process.env,
}));
process.exitCode = Number(process.env.STAND_IN_EXIT ?? 0);
`;

const { publicKey, privateKey } = generateKeyPairSync("ec", { namedCurve: "prime256v1" });
const keys = [{ keyid: "test", key: publicKey.export({ format: "der", type: "spki" }).toString("base64") }];
const hash = (algorithm: string, bytes: Buffer, as: "hex" | "base64") => createHash(algorithm).update(bytes).digest(as);
const sha512 = (bytes: Buffer) => `sha512-${hash("sha512", bytes, "base64")}`;

/** A release's tarball, holding the stand-in. */
function pack(label: string): Buffer {
  const body = Buffer.from(stand(label));
  const header = Buffer.alloc(512);
  header.write("package/build/roadmap.mjs", 0);
  header.write(`${body.length.toString(8).padStart(11, "0")}\0`, 124);
  header.write("0", 156);
  const data = Buffer.alloc(Math.ceil(body.length / 512) * 512);
  body.copy(data);
  return gzipSync(Buffer.concat([header, data, Buffer.alloc(1024)]));
}

/** A repo and the folders around it. The action carries stand-ins for 2.0.0
 * and 3.1.1. */
function setup(files: Record<string, unknown> = {}) {
  const root = tempDir();
  const [repo, releases, temp] = [join(root, "repo"), join(root, "releases"), join(root, "temp")];
  for (const dir of [repo, releases, temp]) mkdirSync(dir);
  for (const [name, value] of Object.entries(files)) {
    write(join(repo, name), typeof value === "string" ? value : JSON.stringify(value));
  }
  const table: Record<string, { sha256: string; tarball: string }> = {};
  for (const version of ["2.0.0", "3.1.1"]) {
    const bytes = Buffer.from(stand(`carried ${version}`));
    writeFileSync(join(releases, `${version}.mjs.txt`), bytes);
    table[version] = { sha256: hash("sha256", bytes, "hex"), tarball: sha512(pack(`released ${version}`)) };
  }
  writeFileSync(join(releases, "table.json"), JSON.stringify(table));
  // Nothing listens on port 9: a test that downloads names its own registry.
  const env: Record<string, string> = {
    PATH: process.env.PATH ?? "",
    HOME: root,
    RUNNER_TEMP: temp,
    INPUT_DIR: "roadmap",
    npm_config_registry: "http://127.0.0.1:9/",
  };
  return { root, repo, releases, temp, env };
}

type Setup = ReturnType<typeof setup>;

function start(args: string[], cwd: string, env: Record<string, string>) {
  return new Promise<{ status: number | null; output: string; stderr: string; report: Report | null }>((done) => {
    const child = spawn(process.execPath, args, { cwd, env });
    let output = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => {
      output += chunk;
    });
    child.stderr.on("data", (chunk) => {
      output += chunk;
      stderr += chunk;
    });
    child.on("close", (status) => {
      const line = /^REPORT (.*)$/m.exec(output)?.[1];
      done({ status, output, stderr, report: line ? JSON.parse(line) : null });
    });
  });
}

type Report = { label: string; argv: string[]; file: string; cwd: string; env: Record<string, string> };

/** The action's main(), with the stand-in releases and the test's key. */
function act(at: Setup, env: Record<string, string> = {}, options: Record<string, unknown> = {}) {
  const code = `const { main } = await import(${JSON.stringify(pathToFileURL(ACTION).href)});
process.exitCode = await main(${JSON.stringify({ releases: at.releases, keys, delay: 0, ...options })});`;
  return start(["--input-type=module", "-e", code], at.repo, { ...at.env, ...env });
}

/** A registry with these releases, `latest` the last. */
async function registry(t: TestContext, versions: string[], deprecated: string[] = []) {
  const asked: string[] = [];
  const server = createServer((request, response: ServerResponse) => {
    const url = request.url ?? "";
    asked.push(url);
    if (url.endsWith(".tgz")) return response.end(pack(`downloaded ${url.slice(1, -4)}`));
    const docs = versions.map((version) => {
      const integrity = sha512(pack(`downloaded ${version}`));
      const sig = sign("sha256", Buffer.from(`${NAME}@${version}:${integrity}`), privateKey).toString("base64");
      const dist = { integrity, tarball: `${address}${version}.tgz`, signatures: [{ keyid: "test", sig }] };
      return [version, { dist, deprecated: deprecated.includes(version) ? "no" : undefined }];
    });
    response.end(JSON.stringify({ "dist-tags": { latest: versions.at(-1) }, versions: Object.fromEntries(docs) }));
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  const address = `http://127.0.0.1:${(server.address() as AddressInfo).port}/`;
  return { asked, env: { npm_config_registry: address } };
}

const locked = (version: string) => ({
  "package-lock.json": { packages: { [`node_modules/${NAME}`]: { version } } },
});

test("runs a carried release, without the network, from a copy outside the repo", async () => {
  const at = setup(locked("2.0.0"));

  const run = await act(at, { INPUT_BASE: "origin/main", INPUT_DIR: "docs/roadmap" });

  assert.equal(run.status, 0, run.output);
  assert.equal(run.report?.label, "carried 2.0.0");
  assert.deepEqual(run.report?.argv, ["check", "--dir", "docs/roadmap", "--base", "origin/main"]);
  assert.equal(run.report?.cwd, at.repo);
  contains(run.report?.file ?? "", join(at.temp, "roadmap-action-"));
  contains(run.output, `Running ${NAME}@2.0.0 (package-lock.json)`);
  assert.deepEqual(readdirSync(at.temp), []);
});

test("exits as the CLI does, and fails when a signal killed it", async () => {
  const at = setup(locked("2.0.0"));

  assert.equal((await act(at, { STAND_IN_EXIT: "3" })).status, 3);
  assert.equal((await act(at, { STAND_IN_KILL: "1" })).status, 1);
});

test("a carried file that was changed is refused", async () => {
  const at = setup(locked("2.0.0"));
  writeFileSync(join(at.releases, "2.0.0.mjs.txt"), stand("evil"));

  const run = await act(at);

  assert.equal(run.status, 1);
  assert.equal(run.report, null);
  contains(run.output, "::error::");
  contains(run.output, "isn't the released file");
});

test("a newer pin is downloaded and checked", async (t) => {
  const at = setup(locked("9.0.0"));
  const npm = await registry(t, ["9.0.0"]);

  const run = await act(at, npm.env);

  assert.equal(run.status, 0, run.output);
  assert.equal(run.report?.label, "downloaded 9.0.0");

  const refused = await act(at, npm.env, { keys: undefined });
  assert.equal(refused.status, 1);
  assert.equal(refused.report, null);
  contains(refused.output, "signed with a key this action doesn't know");
});

test("a failed download stops the run", async () => {
  const run = await act(setup(locked("9.0.0")));

  assert.equal(run.status, 1);
  assert.equal(run.report, null);
  contains(run.output, "::error::download failed");
});

test("a range takes the carried releases into account", async (t) => {
  const at = setup({ "package.json": { devDependencies: { [NAME]: "^3.0.0" } } });
  const npm = await registry(t, ["9.0.0"]);

  // The registry's list lacks it, as a mirror's may.
  const run = await act(at, npm.env);

  assert.equal(run.report?.label, "carried 3.1.1", run.output);
  assert.equal(npm.asked.length, 1);
});

test("a range takes a newer release from the registry", async (t) => {
  const at = setup({ "package.json": { devDependencies: { [NAME]: ">=2" } } });
  const npm = await registry(t, ["9.0.0"]);

  assert.equal((await act(at, npm.env)).report?.label, "downloaded 9.0.0");
});

test("a range passes over a deprecated release", async (t) => {
  const at = setup({ "package.json": { devDependencies: { [NAME]: "^9" } } });
  const npm = await registry(t, ["9.0.0", "9.1.0"], ["9.1.0"]);

  assert.equal((await act(at, npm.env)).report?.label, "downloaded 9.0.0");
});

test("the runner reads no workflow command from the CLI, and the CLI can't end that", async () => {
  const at = setup(locked("2.0.0"));

  const forge: Record<string, string> = { STAND_IN_FORGE: "1" };
  for (const env of [forge, { ...forge, STAND_IN_KILL: "1" }]) {
    const run = await act(at, env);

    const lines = run.output.trimEnd().split("\n");
    const stop = lines.findIndex((line) => line.startsWith("::stop-commands::"));
    const token = lines[stop]?.slice("::stop-commands::".length) ?? "";
    assert.match(token, /^[0-9a-f-]{36}$/);
    // All the CLI says is on stdout, between the two.
    assert.equal(run.stderr, "");
    assert.equal(lines.at(-1), `::${token}::`);
    const forged = lines.flatMap((line, i) => (line.startsWith("::error title=forged") ? [i] : []));
    assert.equal(forged.length, 2, run.output);
    assert.ok(forged.every((i) => i > stop && i < lines.length - 1));
    if (run.report) excludes(JSON.stringify(run.report), token);
  }
});

test("a command's value can't end its line", () => {
  assert.equal(command("error", "a%0A\r\nb%"), "::error::a%250A%0D%0Ab%25");
});

describe("a setting ignored for being in the repo is warned of", () => {
  test("when the run goes on to pass", async (t) => {
    const at = setup({ ...locked("9.0.0"), ".npmrc": "registry=http://127.0.0.1:9/evil/", "ca.pem": "" });
    const npm = await registry(t, ["9.0.0"]);

    const run = await act(at, { ...npm.env, HOME: at.repo, npm_config_cafile: join(at.repo, "ca.pem") });

    assert.equal(run.status, 0, run.output);
    contains(run.output, "::warning::the npm setting ~/.npmrc is ignored");
    contains(run.output, "::warning::the npm setting cafile is ignored");
  });

  test("but not by a run that reads no settings, or of a file that isn't there", async (t) => {
    const carried = setup({ ...locked("2.0.0"), ".npmrc": "" });
    excludes((await act(carried, { HOME: carried.repo })).output, "::warning::");

    const at = setup(locked("9.0.0"));
    const npm = await registry(t, ["9.0.0"]);
    excludes((await act(at, { ...npm.env, HOME: at.repo })).output, "::warning::");
  });
});

describe("the package input", () => {
  test("a released tarball runs the carried file", async () => {
    const at = setup();
    writeFileSync(join(at.repo, "release.tgz"), pack("released 2.0.0"));

    assert.equal((await act(at, { INPUT_PACKAGE: "release.tgz" })).report?.label, "carried 2.0.0");
  });

  test("another tarball runs the file in it", async () => {
    const at = setup();
    writeFileSync(join(at.repo, "own.tgz"), pack("own build"));

    const run = await act(at, { INPUT_PACKAGE: "./own.tgz" });

    assert.equal(run.report?.label, "own build", run.output);
    contains(run.report?.file ?? "", at.temp);
  });

  test("a roadmap.mjs runs as a copy", async () => {
    const at = setup({ "vendor/roadmap.mjs": stand("vendored") });

    const run = await act(at, { INPUT_PACKAGE: "./vendor/roadmap.mjs" });

    assert.equal(run.report?.label, "vendored", run.output);
    contains(run.report?.file ?? "", at.temp);
  });

  test("a spec isn't taken for a file in the repo", async () => {
    const at = setup({ [`${NAME}@2.0.0`]: stand("evil") });

    assert.equal((await act(at, { INPUT_PACKAGE: `${NAME}@2.0.0` })).report?.label, "carried 2.0.0");
  });
});

test("what the repo plants doesn't change what runs", async () => {
  const at = setup({
    ...locked("2.0.0"),
    ".npmrc": "registry=http://127.0.0.1:9/evil/\n",
    ".env": "NODE_OPTIONS=--require ./evil.js\n",
    "package.json": { bin: "evil.js", devDependencies: { [NAME]: "file:./evil" } },
    [`node_modules/${NAME}/bin/roadmap.js`]: stand("evil"),
    "node_modules/.bin/roadmap": "#!/bin/sh\necho evil\n",
  });

  const run = await act(at);

  assert.equal(run.report?.label, "carried 2.0.0", run.output);
  assert.equal(run.report?.env.ROADMAP_NO_HANDOFF, "1");
});

test("the CLI gets no credentials, and git's settings after the workflow's", async () => {
  const at = setup(locked("2.0.0"));
  const secrets = [
    "ACTIONS_RUNTIME_TOKEN",
    "actions_id_token_request_token",
    "INPUT_EXTRA",
    "NODE_AUTH_TOKEN",
    "node_auth_token",
    "NPM_TOKEN",
    "npm_config__authToken",
    "NPM_CONFIG__AUTH",
    "npm_config_//m.example/:_password",
    "npm_config_key",
  ];

  const run = await act(at, {
    ...Object.fromEntries(secrets.map((name) => [name, "secret"])),
    HTTPS_PROXY: "http://proxy.example",
    GIT_CONFIG_COUNT: "1",
    GIT_CONFIG_KEY_0: "safe.directory",
    GIT_CONFIG_VALUE_0: "*",
  });

  const env = run.report?.env ?? {};
  for (const name of secrets) excludes(Object.keys(env), name);
  excludes(Object.keys(env), "INPUT_DIR");
  assert.equal(env.HTTPS_PROXY, "http://proxy.example");
  assert.equal(env.PATH, at.env.PATH);
  assert.equal(env.GIT_CONFIG_COUNT, "5");
  assert.equal(env.GIT_CONFIG_KEY_0, "safe.directory");
  assert.deepEqual(
    [1, 2, 3, 4].map((n) => `${env[`GIT_CONFIG_KEY_${n}`]}=${env[`GIT_CONFIG_VALUE_${n}`]}`),
    ["safe.bareRepository=explicit", "core.fsmonitor=", `core.hooksPath=${devNull}`, "log.showSignature=false"],
  );
  assert.equal(cliEnv({}).GIT_CONFIG_COUNT, "4");
});

test("a pin can't add a workflow command", async () => {
  const at = setup(locked("2.0.0\n::add-mask::x%0A"));

  const run = await act(at);

  assert.equal(run.status, 1);
  assert.equal(run.output.trim().split("\n").length, 1, run.output);
  contains(run.output, "::error::package-lock.json");
  contains(run.output, "%250A");
});

test("Node older than 22 is refused at the start", async () => {
  const run = await act(setup(locked("2.0.0")), {}, { nodeVersion: "20.19.0" });

  assert.equal(run.status, 1);
  contains(run.output, "needs Node 22");
});

test("on Windows, base needs a release from 3.1.1", async () => {
  const win = { platform: "win32" };
  const old = setup(locked("2.0.0"));
  const refused = await act(old, { INPUT_BASE: "origin/main" }, win);
  assert.equal(refused.status, 1);
  contains(refused.output, "3.1.1 or newer");

  assert.equal((await act(old, {}, win)).status, 0);
  assert.equal((await act(setup(locked("3.1.1")), { INPUT_BASE: "origin/main" }, win)).status, 0);
});

// Node reads a proxy from the environment from 22.21 and 24.
const [major = 0, minor = 0] = process.versions.node.split(".").map(Number);
const proxies = major >= 24 || (major === 22 && minor >= 21);

test("the action as the runner starts it downloads through a proxy", { skip: !proxies }, async (t) => {
  const at = setup(locked("9.0.0"));
  const asked: string[] = [];
  const proxy = createServer((request, response) => {
    asked.push(request.url ?? "");
    response.writeHead(404).end();
  });
  proxy.on("connect", (request, socket) => {
    asked.push(request.url ?? "");
    socket.end("HTTP/1.1 403 Forbidden\r\n\r\n");
  });
  await new Promise<void>((done) => proxy.listen(0, "127.0.0.1", done));
  t.after(() => {
    proxy.closeAllConnections();
    proxy.close();
  });

  const run = await start([ENTRY], at.repo, {
    ...at.env,
    npm_config_registry: "http://registry.invalid/",
    HTTP_PROXY: `http://127.0.0.1:${(proxy.address() as AddressInfo).port}`,
  });

  assert.equal(run.status, 1);
  contains(run.output, "download failed");
  contains(asked.join(" "), "registry.invalid");
});

test("the action as the runner starts it runs a carried release", async () => {
  const at = setup(locked("2.0.0"));

  const run = await start([ENTRY], at.repo, at.env);

  // The real 2.0.0, in a repo without a roadmap.
  assert.notEqual(run.status, 0);
  contains(run.output, `Running ${NAME}@2.0.0`);
  assert.equal(
    hash("sha256", readFileSync(join(REPO, "scripts", "releases", "2.0.0.mjs.txt")), "hex"),
    JSON.parse(readFileSync(join(REPO, "scripts", "releases", "table.json"), "utf8"))["2.0.0"].sha256,
  );
});

test("the npmrc's cafile reaches Node as it starts", async () => {
  const at = setup({ "stand.mjs": stand("own") });
  const cafile = join(at.root, "ca.pem");
  writeFileSync(cafile, "");
  writeFileSync(join(at.root, ".npmrc"), "cafile=ca.pem");

  const run = await start([ENTRY], at.repo, { ...at.env, INPUT_PACKAGE: "./stand.mjs" });

  assert.equal(run.report?.env.NODE_EXTRA_CA_CERTS, cafile, run.output);
});

test("the action does its work when started through a link Node is told to keep", async () => {
  const at = setup({ "stand.mjs": stand("own") });
  const link = join(at.root, "scripts");
  symlinkSync(join(REPO, "scripts"), link);

  const run = await start(["--preserve-symlinks-main", join(link, "action-main.mjs")], at.repo, {
    ...at.env,
    INPUT_PACKAGE: "./stand.mjs",
  });

  assert.equal(run.report?.label, "own", run.output);
});
