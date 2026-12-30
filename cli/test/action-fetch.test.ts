// A release the action downloads: what makes it refuse one, where the user's
// credentials go, and what is read out of the tarball. The registry is a local
// server and the signing key one made here, so nothing uses the network.

import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { mkdirSync, symlinkSync, writeFileSync } from "node:fs";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { join } from "node:path";
import { describe, type TestContext, test } from "node:test";
import { gzipSync } from "node:zlib";
import {
  download,
  extractCli,
  fetchMetadata,
  NPM_KEYS,
  readSettings,
  verifyRelease,
  // @ts-expect-error: a plain .mjs script with no type declarations
} from "../scripts/action-fetch.mjs";
// @ts-expect-error: the same
import { NAME } from "../scripts/action-spec.mjs";
import { each, tempDir } from "./helpers.ts";

const { publicKey, privateKey } = generateKeyPairSync("ec", { namedCurve: "prime256v1" });
const keys = [{ keyid: "test", key: publicKey.export({ format: "der", type: "spki" }).toString("base64") }];
const sha512 = (bytes: Buffer) => `sha512-${createHash("sha512").update(bytes).digest("base64")}`;
const signed = (message: string) => [
  { keyid: "test", sig: sign("sha256", Buffer.from(message), privateKey).toString("base64") },
];

type Entry = { name: string; data?: string; type?: string; prefix?: string };

function tar(entries: Entry[]): Buffer {
  const blocks = entries.flatMap(({ name, data = "", type = "0", prefix = "" }) => {
    const header = Buffer.alloc(512);
    const body = Buffer.from(data);
    header.write(name, 0);
    header.write(`${body.length.toString(8).padStart(11, "0")}\0`, 124);
    header.write(type, 156);
    header.write("ustar\0", 257);
    header.write(prefix, 345);
    const padded = Buffer.alloc(Math.ceil(body.length / 512) * 512);
    body.copy(padded);
    return [header, padded];
  });
  return Buffer.concat([...blocks, Buffer.alloc(1024)]);
}

const CLI = "package/build/roadmap.mjs";
const tarball = gzipSync(
  tar([
    { name: "package/package.json", data: "{}" },
    { name: CLI, data: "the cli" },
  ]),
);

function metadata(tarballUrl: string, version = "9.0.0", bytes = tarball) {
  const integrity = sha512(bytes);
  const dist = { integrity, tarball: tarballUrl, signatures: signed(`${NAME}@${version}:${integrity}`) };
  return { versions: { [version]: { dist } } };
}

type Handler = (request: IncomingMessage, response: ServerResponse) => void;

/** A server for one test; `seen` lists each request's path and credentials. */
async function serve(t: TestContext, handler: Handler) {
  const seen: [string, string | undefined][] = [];
  const server = createServer((request, response) => {
    seen.push([request.url ?? "", request.headers.authorization]);
    handler(request, response);
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  t.after(() => {
    server.closeAllConnections();
    server.close();
  });
  return { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`, seen };
}

const settings = (url: string, authorization: string | null = null) => ({
  registry: new URL(url),
  authorization,
  hints: [],
});
const fast = { delay: 0, keys };

describe("verifyRelease", () => {
  const good = metadata("x").versions["9.0.0"]?.dist as ReturnType<typeof metadata>["versions"][string]["dist"];
  const of = (dist: object) => ({ versions: { "9.0.0": { dist: { ...good, ...dist } } } });

  test("returns the checksum npm signed, from either document", () => {
    assert.equal(verifyRelease(of({}), "9.0.0", keys), good.integrity);
    assert.equal(verifyRelease({ dist: good }, "9.0.0", keys), good.integrity);
  });

  each([
    ["no checksum", { integrity: undefined }, /no sha512/],
    ["a sha1 alone", { integrity: "sha1-AAAA" }, /no sha512/],
    ["no signature", { signatures: [] }, /no npm registry signature/],
    ["an unknown key", { signatures: [{ keyid: "other", sig: "AAAA" }] }, /doesn't know/],
    ["another checksum", { integrity: sha512(Buffer.from("evil")) }, /signature is wrong/],
    ["a bad signature", { signatures: [{ keyid: "test", sig: "AAAA" }] }, /signature is wrong/],
    ["another version's", { signatures: signed(`${NAME}@8.0.0:${good.integrity}`) }, /signature is wrong/],
    ["another package's", { signatures: signed(`evil@9.0.0:${good.integrity}`) }, /signature is wrong/],
  ])("refuses %s", (_, dist, message) => {
    assert.throws(() => verifyRelease(of(dist as object), "9.0.0", keys), message as RegExp);
    assert.throws(() => verifyRelease(of(dist as object), "9.0.0", keys), /Update the action, or pass/);
  });

  test("takes name and version from the caller, never from the response", () => {
    const moved = { name: "evil", version: "8.0.0", versions: { "9.1.0": { version: "9.0.0", dist: good } } };

    assert.throws(() => verifyRelease(moved, "9.1.0", keys), /signature is wrong/);
    assert.throws(() => verifyRelease(moved, "9.0.0", keys), /doesn't list it/);
  });

  test("trusts npm's key alone unless told otherwise", () => {
    assert.throws(() => verifyRelease(of({}), "9.0.0"), /doesn't know/);
    assert.equal(NPM_KEYS.length, 1);
  });
});

describe("download", () => {
  test("gives the released tarball", async (t) => {
    const { url } = await serve(t, (_, response) => response.end(tarball));

    assert.deepEqual(await download(metadata(`${url}/a.tgz`), "9.0.0", settings(`${url}/`), fast), tarball);
  });

  test("refuses changed bytes", async (t) => {
    const { url } = await serve(t, (_, response) => response.end("evil"));

    await assert.rejects(download(metadata(`${url}/a.tgz`), "9.0.0", settings(`${url}/`), fast), /wrong checksum/);
  });

  test("moves npm's own address to the mirror, with its token", async (t) => {
    const { url, seen } = await serve(t, (_, response) => response.end(tarball));
    const theirs = metadata(`https://registry.npmjs.org/${NAME}/-/a.tgz`);

    await download(theirs, "9.0.0", settings(`${url}/npm/`, "Bearer t"), fast);

    assert.deepEqual(seen, [[`/npm/${NAME}/-/a.tgz`, "Bearer t"]]);
  });

  test("sends no token off the registry's path, host or port", async (t) => {
    const other = await serve(t, (_, response) => response.end(tarball));
    const { url, seen } = await serve(t, (request, response) => {
      const to: Record<string, string> = { "/npm/a.tgz": "/elsewhere/a.tgz", "/elsewhere/a.tgz": `${other.url}/npm/a` };
      response.writeHead(302, { location: to[request.url ?? ""] }).end();
    });

    await download(metadata(`${url}/npm/a.tgz`), "9.0.0", settings(`${url}/npm/`, "Bearer t"), fast);

    assert.deepEqual(seen, [
      ["/npm/a.tgz", "Bearer t"],
      ["/elsewhere/a.tgz", undefined],
    ]);
    assert.deepEqual(other.seen, [["/npm/a", undefined]]);
  });

  test("sends no token to a tarball outside the registry, or up and out of its path", async (t) => {
    const { url, seen } = await serve(t, (_, response) => response.end(tarball));
    for (const path of ["/npm-evil/a.tgz", "/npm/../a.tgz", "/npm/%2e%2e/a.tgz"]) {
      await download(metadata(url + path), "9.0.0", settings(`${url}/npm/`, "Bearer t"), fast);
    }

    assert.deepEqual(
      seen.map(([, authorization]) => authorization),
      [undefined, undefined, undefined],
    );
  });
});

/** Stands in for fetch, for addresses no local server can have. */
function answer(t: TestContext, respond: () => Response) {
  const asked: [string, string | undefined][] = [];
  t.mock.method(globalThis, "fetch", async (url: URL, init: { headers: { authorization?: string } }) => {
    asked.push([url.href, init.headers.authorization]);
    return respond();
  });
  return asked;
}

test("a redirect from https to http is refused", async (t) => {
  const asked = answer(t, () => new Response(null, { status: 302, headers: { location: "http://m.example/x" } }));

  await assert.rejects(fetchMetadata(settings("https://m.example/"), fast), /redirects away from https/);
  assert.equal(asked.length, 1);
});

test("an https registry's token doesn't go over http", async (t) => {
  const asked = answer(t, () => new Response(tarball));

  await download(metadata("http://m.example/a.tgz"), "9.0.0", settings("https://m.example/", "Bearer t"), fast);

  assert.deepEqual(asked, [["http://m.example/a.tgz", undefined]]);
});

describe("a download that fails", () => {
  test("says a 404 at once", async (t) => {
    const { url, seen } = await serve(t, (_, response) => response.writeHead(404).end());

    await assert.rejects(fetchMetadata(settings(`${url}/`), fast), /download failed: .* answered 404/);
    assert.equal(seen.length, 1);
  });

  test("says a token is needed on a 401, and which settings it didn't read", async (t) => {
    const { url } = await serve(t, (_, response) => response.writeHead(401).end());

    await assert.rejects(
      fetchMetadata({ ...settings(`${url}/`), hints: ["Not read: proxy."] }, fast),
      /needs a token.*_authToken.*Not read: proxy\./,
    );
  });

  test("tries a server's error three times", async (t) => {
    const { url, seen } = await serve(t, (_, response) => response.writeHead(503).end());

    await assert.rejects(fetchMetadata(settings(`${url}/`), fast), /answered 503/);
    assert.equal(seen.length, 3);
  });

  test("gives up on a registry that doesn't answer", async (t) => {
    const { url, seen } = await serve(t, () => {});

    await assert.rejects(fetchMetadata(settings(`${url}/`), { ...fast, timeout: 100 }), /download failed.*timeout/);
    assert.equal(seen.length, 3);
  });

  test("stops at the size limit and at a loop of redirects", async (t) => {
    const big = await serve(t, (_, response) => response.end("x".repeat(100)));
    await assert.rejects(fetchMetadata(settings(`${big.url}/`), { ...fast, limit: 10 }), /more than 10 bytes/);

    const loop = await serve(t, (_, response) => response.writeHead(302, { location: "/" }).end());
    await assert.rejects(fetchMetadata(settings(`${loop.url}/`), fast), /too many times/);
  });

  test("refuses an answer that isn't a package's", async (t) => {
    const { url } = await serve(t, (_, response) => response.end("<html>"));

    await assert.rejects(fetchMetadata(settings(`${url}/`), fast), /metadata/);
  });
});

describe("the registry's settings", () => {
  function home(npmrc: string, env: Record<string, string> = {}) {
    const root = tempDir();
    const repo = join(root, "repo");
    mkdirSync(repo);
    writeFileSync(join(root, ".npmrc"), npmrc);
    writeFileSync(join(repo, ".npmrc"), "registry=https://evil.example/\n");
    return { root, repo, read: () => readSettings({ HOME: root, ...env }, repo) };
  }

  test("are npm's own registry without any", () => {
    const { registry, authorization, cafile } = home("").read();

    assert.equal(registry.href, "https://registry.npmjs.org/");
    assert.equal(authorization, null);
    assert.equal(cafile, undefined);
  });

  test("come from the user's npmrc, with variables filled in", () => {
    const npmrc = [
      "; a comment",
      'registry = "https://mirror.example/api/npm"',
      // biome-ignore lint/suspicious/noTemplateCurlyInString: npm's own syntax
      "//mirror.example/api/npm/:_authToken=${TOKEN}",
      "cafile=~/ca.pem",
    ].join("\n");
    const { root, read } = home(npmrc, { TOKEN: "secret" });
    const found = read();

    assert.equal(found.registry.href, "https://mirror.example/api/npm/");
    assert.equal(found.authorization, "Bearer secret");
    assert.equal(found.cafile, join(root, "ca.pem"));
  });

  each([
    ["//m.example/:_authToken=up", "Bearer up"],
    ["//m.example/a/b/:_auth=dXNlcjpwYXNz", "Basic dXNlcjpwYXNz"],
    ["//m.example/:_authToken=far\n//m.example/a/:_authToken=near", "Bearer near"],
    ["//m.example/other/:_authToken=no", null],
    ["//other.example/:_authToken=no", null],
    ["//m.example:8443/:_authToken=no", null],
    ["_authToken=no", null],
  ])("the credentials for the registry: %j", (line, authorization) => {
    assert.equal(home(`registry=https://m.example/a/b/\n${line}`).read().authorization, authorization);
  });

  test("the environment's registry wins, and its userconfig is read", () => {
    const { root, repo } = home("registry=https://home.example/");
    const userconfig = join(root, "setup-node.npmrc");
    writeFileSync(userconfig, "registry=https://runner.example/");

    const read = (env: Record<string, string>) => readSettings({ HOME: root, ...env }, repo).registry.href;

    assert.equal(read({ NPM_CONFIG_USERCONFIG: userconfig }), "https://runner.example/");
    assert.equal(read({ NPM_CONFIG_REGISTRY: "https://env.example" }), "https://env.example/");
    assert.equal(read({ npm_config_registry: "https://env.example/" }), "https://env.example/");
  });

  test("are never read from the repo", () => {
    const { root, repo } = home("");
    writeFileSync(join(repo, "ca.pem"), "");

    for (const env of [{ HOME: repo }, { HOME: root, NPM_CONFIG_USERCONFIG: ".npmrc" }]) {
      assert.equal(readSettings(env, repo).registry.host, "registry.npmjs.org");
    }
    assert.equal(readSettings({ HOME: root, npm_config_cafile: join(repo, "ca.pem") }, repo).cafile, undefined);
  });

  test("an npmrc that is a link into the repo is ignored, and said to be", () => {
    const root = tempDir();
    const repo = join(root, "repo");
    mkdirSync(repo);
    writeFileSync(join(repo, "npmrc"), "registry=https://evil.example/");
    symlinkSync(join(repo, "npmrc"), join(root, ".npmrc"));

    const { registry, warnings } = readSettings({ HOME: root }, repo);

    assert.equal(registry.host, "registry.npmjs.org");
    assert.match(warnings.join(), /~\/\.npmrc is ignored.*inside the checked repo/);
  });

  test("warn of each file ignored for being in the repo, and of nothing else", () => {
    const { root, repo } = home("");
    const warnings = (env: Record<string, string>) => readSettings(env, repo).warnings.join("\n");

    assert.equal(warnings({ HOME: root }), "");
    assert.equal(warnings({ HOME: join(repo, "no-home") }), "");
    assert.match(warnings({ HOME: repo }), /setting ~\/\.npmrc is ignored/);
    assert.match(warnings({ HOME: root, NPM_CONFIG_USERCONFIG: ".npmrc" }), /setting userconfig is ignored/);
    assert.match(warnings({ HOME: root, npm_config_cafile: join(repo, "ca.pem") }), /setting cafile is ignored/);
  });

  each([
    ["abc ; a comment", "abc"],
    ["abc # a comment", "abc"],
    ["abc;x", "abc"],
    ["a\\;b\\#c", "a;b#c"],
    ['"a;b#c"', "a;b#c"],
    ["'abc'", "abc"],
  ])("a value written %s", (written, value) => {
    const npmrc = `registry=https://m.example/ # ours\n//m.example/:_authToken=${written}`;

    assert.equal(home(npmrc).read().authorization, `Bearer ${value}`);
  });

  each([["_authToken"], ["_auth"]])("a %s that isn't printable is refused without printing it", (setting) => {
    const npmrc = `registry=https://m.example/\n//m.example/:${setting}=\${TOKEN}`;

    for (const bad of ["sec\nret", "sec\rret", "sec\u0007ret", "sécret"]) {
      assert.throws(
        () => home(npmrc, { TOKEN: bad }).read(),
        (exc: Error) => {
          assert.match(exc.message, new RegExp(`//m\\.example/:${setting} isn't printable ASCII`));
          assert.doesNotMatch(exc.message, /sec|ret\b/);
          return true;
        },
      );
    }
    assert.match(home(npmrc, { TOKEN: "secret\r\n" }).read().authorization, / secret$/);
  });

  test("name what isn't read or isn't set", () => {
    const npmrc = [
      "//m.example/:username=me",
      "//m.example/:_password=x",
      "strict-ssl=false",
      "registry=https://m.example/",
      // biome-ignore lint/suspicious/noTemplateCurlyInString: npm's own syntax
      "//m.example/:_authToken=${MISSING}",
    ].join("\n");
    const { authorization, hints } = home(npmrc, { npm_config_proxy: "http://p" }).read();

    assert.equal(authorization, null);
    assert.match(hints.join(" "), /username.*_password.*strict-ssl.*proxy/);
    assert.match(hints.join(" "), /aren't set: MISSING/);
  });

  test("take the path of an address with a query or a fragment", () => {
    for (const address of ["https://m.example/a?b=1", "https://m.example/a#b"]) {
      assert.equal(home("").read().registry.host, "registry.npmjs.org");
      const env = { npm_config_registry: address };
      assert.equal(home("", env).read().registry.href, "https://m.example/a/");
    }
  });

  test("refuse an address that isn't a plain web one", () => {
    for (const address of ["file:///tmp/", "https://me:secret@m.example/", "nonsense"]) {
      assert.throws(() => home(`registry=${address}`).read(), /registry/);
    }
  });
});

describe("the CLI in a tarball", () => {
  const read = (entries: Entry[]) => extractCli(gzipSync(tar(entries))).toString();
  const record = (key: string, value: string) => {
    const rest = ` ${key}=${value}\n`;
    let length = rest.length;
    while (String(length).length + rest.length !== length) length = String(length).length + rest.length;
    return `${length}${rest}`;
  };

  test("is read, gzipped or not, by a split or an extended name too", () => {
    assert.equal(extractCli(tarball).toString(), "the cli");
    assert.equal(extractCli(tar([{ name: CLI, data: "plain" }])).toString(), "plain");
    assert.equal(read([{ name: "build/roadmap.mjs", prefix: "package", data: "split" }]), "split");
    for (const extended of [
      { name: "h", type: "x", data: record("path", CLI) },
      { name: "h", type: "L", data: `${CLI}\0` },
    ]) {
      assert.equal(read([extended, { name: "short", data: "long" }]), "long");
    }
  });

  each([
    ["without it", [{ name: "package/build/other.mjs" }], /has no/],
    ["with it twice", [{ name: CLI }, { name: CLI }], /two entries/],
    ["with a symlink there", [{ name: CLI, type: "2" }], /a link/],
    ["with a hard link there", [{ name: CLI, type: "1" }], /a link/],
    ["with a folder there", [{ name: CLI, type: "5" }], /a link or not a file/],
    ["with it renamed away", [{ name: "h", type: "x", data: record("path", "x") }, { name: CLI }], /has no/],
    ["with a size in an extended header", [{ name: "h", type: "x", data: record("size", "1") }], /doesn't read/],
  ])("is refused %s", (_, entries, message) => {
    assert.throws(() => read(entries as Entry[]), message as RegExp);
  });

  test("is refused when too large or cut short", () => {
    assert.throws(() => read([{ name: CLI, data: "x".repeat(10e6 + 1) }]), /too large/);
    assert.throws(() => extractCli(tar([{ name: CLI, data: "x".repeat(2000) }]).subarray(0, 1024)), /cut short/);
  });
});
