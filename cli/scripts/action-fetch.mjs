// A release the action doesn't carry comes from npm's registry, without npm:
// the registry's metadata, npm's signature over the release's checksum, the
// tarball, and the one file in it that runs.

import { createHash, createPublicKey, verify } from "node:crypto";
import { existsSync, readFileSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { gunzipSync } from "node:zlib";
import { NAME } from "./action-spec.mjs";

/** npm's signing key, from https://registry.npmjs.org/-/npm/v1/keys. */
export const NPM_KEYS = [
  {
    keyid: "SHA256:DhQ8wR5APBvFHLF/+Tc+AYvPOdTpcIDqOhxsBHRwC7U",
    key: "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEY6Ya7W++7aUPzvMTrezH6Ycx3c+HOKYCcNGybJZSCJq/fd7Qa8uuAKtdIkUQtQiEKERhAmE5lMMJhP8OkDOa2g==",
  },
];

const NPMJS = "https://registry.npmjs.org/";
const WAY_OUT = "Update the action, or pass a local roadmap.mjs through the package input.";

export const sha512 = (bytes) => `sha512-${createHash("sha512").update(bytes).digest("base64")}`;

/** The sha512 integrity npm signed for this version, or an error. `metadata`
 * is the registry's document, for the package or for the one version. The
 * signed message names our package and the version asked for, so a genuine
 * release can't be passed off as another. */
export function verifyRelease(metadata, version, keys = NPM_KEYS) {
  const refuse = (why) => new Error(`${NAME}@${version} is refused: ${why}. ${WAY_OUT}`);
  const dist = (metadata?.versions ? metadata.versions[version] : metadata)?.dist;
  if (!dist) throw refuse("the registry doesn't list it");
  const { integrity } = dist;
  if (typeof integrity !== "string" || !/^sha512-[A-Za-z0-9+/]{86}==$/.test(integrity)) {
    throw refuse("the registry gives no sha512 checksum for it");
  }
  const signatures = Array.isArray(dist.signatures) ? dist.signatures : [];
  if (!signatures.length) throw refuse("it has no npm registry signature");
  const known = signatures.flatMap((signature) => {
    const key = keys.find((k) => k.keyid === signature?.keyid);
    return key && typeof signature.sig === "string" ? [[key.key, signature.sig]] : [];
  });
  if (!known.length) throw refuse("it is signed with a key this action doesn't know");
  const message = Buffer.from(`${NAME}@${version}:${integrity}`);
  const good = known.some(([key, sig]) => {
    const publicKey = createPublicKey({ key: Buffer.from(key, "base64"), format: "der", type: "spki" });
    return verify("sha256", message, publicKey, Buffer.from(sig, "base64"));
  });
  if (!good) throw refuse("its npm registry signature is wrong");
  return integrity;
}

const inside = (folder, path) => {
  const way = relative(folder, path);
  return way !== ".." && !way.startsWith(`..${sep}`) && !isAbsolute(way);
};

const real = (path) => {
  try {
    return realpathSync(path);
  } catch {
    return path;
  }
};

/** Settings npm has that change how it connects, which this doesn't read. */
const UNREAD = /(^|:)(username|_password|proxy|https-proxy|noproxy|strict-ssl|ca|certfile|keyfile)$/;

/** An npmrc value as npm's ini reader takes it: quoted, or up to the first `;`
 * or `#` that no backslash escapes. */
function iniValue(written) {
  if (/^(".*"|'.*')$/.test(written)) {
    const json = written.startsWith("'") ? written.slice(1, -1) : written;
    try {
      return String(JSON.parse(json));
    } catch {
      return json;
    }
  }
  const [value] = /^(?:\\.|[^\\;#])*\\?/.exec(written);
  return value.replace(/\\([\\;#])/g, "$1").trim();
}

/** The registry, its credentials and its CA file, from the environment and the
 * user's npmrc. Never from a file in the repo: `warnings` says which were
 * ignored for that. */
export function readSettings(env, repo) {
  const envConfig = new Map(
    Object.entries(env)
      .filter(([name, value]) => /^npm_config_/i.test(name) && value)
      .map(([name, value]) => [name.slice("npm_config_".length).toLowerCase(), value]),
  );
  const home = env.HOME || env.USERPROFILE || homedir();
  const fromHome = (path) => (path.startsWith("~/") ? join(home, path.slice(2)) : path);
  const outside = (path) => !inside(repo, path) && !inside(real(repo), real(path));

  const warnings = [];
  const ignored = (setting, path) =>
    warnings.push(
      `the npm setting ${setting} is ignored: ${path} is inside the checked repo, which mustn't set the registry, its credentials or its certificates`,
    );

  const npmrc = new Map();
  const unset = new Set();
  const userconfig = resolve(repo, fromHome(envConfig.get("userconfig") ?? join(home, ".npmrc")));
  let text = "";
  if (outside(userconfig)) {
    try {
      text = readFileSync(userconfig, "utf8");
    } catch {}
  } else if (envConfig.has("userconfig")) {
    ignored("userconfig", userconfig);
  } else if (existsSync(userconfig)) {
    ignored("~/.npmrc", userconfig);
  }
  for (const line of text.split(/\r?\n/)) {
    if (/^\s*\[/.test(line)) break; // npm's settings are all above any section
    const match = /^\s*([^;#=\s][^=]*?)\s*=\s*(.*?)\s*$/.exec(line);
    if (!match) continue;
    const value = iniValue(match[2]).replace(/\$\{([^}?]+)(\??)\}/g, (all, name, optional) => {
      if (env[name] !== undefined) return env[name];
      if (optional) return "";
      unset.add(name);
      return all;
    });
    npmrc.set(match[1], value);
  }

  const address = envConfig.get("registry") || npmrc.get("registry") || NPMJS;
  let registry;
  try {
    registry = new URL(address);
    registry.search = registry.hash = "";
    // The path must end in a slash: the walk up it below counts on that.
    if (!registry.pathname.endsWith("/")) registry.pathname += "/";
  } catch {}
  if (!/^https?:$/.test(registry?.protocol) || registry.username || registry.password) {
    throw new Error("the npm registry isn't a plain http or https address: check the `registry` setting");
  }

  // A line break in a header makes fetch's error quote it, and so would the log.
  const credential = (key, scheme) => {
    const value = npmrc.get(key)?.trim();
    if (!value || value.includes("${")) return null;
    if (!/^[\x20-\x7e]+$/.test(value)) throw new Error(`the npm setting ${key} isn't printable ASCII`);
    return `${scheme} ${value}`;
  };

  // npm's credentials are keyed by `//host/path/`, the nearest one first.
  let authorization = null;
  for (let path = registry.pathname; !authorization; path = path.replace(/[^/]*\/$/, "")) {
    const nerf = `//${registry.host}${path}`;
    authorization = credential(`${nerf}:_authToken`, "Bearer") ?? credential(`${nerf}:_auth`, "Basic");
    if (path === "/") break;
  }

  let cafile = envConfig.get("cafile") || npmrc.get("cafile");
  if (cafile) cafile = resolve(dirname(userconfig), fromHome(cafile));
  if (cafile && !outside(cafile)) {
    ignored("cafile", cafile);
    cafile = undefined;
  }

  const unread = [...new Set([...npmrc.keys(), ...envConfig.keys()].filter((key) => UNREAD.test(key)))];
  const hints = [];
  if (unread.length) hints.push(`The action doesn't read these npm settings: ${unread.join(", ")}.`);
  if (unset.size) hints.push(`The npmrc names variables that aren't set: ${[...unset].join(", ")}.`);
  return { registry, authorization, cafile, hints, warnings };
}

/** Whether `url` is under the configured registry, where credentials may go. */
const within = (url, registry) =>
  url.protocol === registry.protocol && url.host === registry.host && url.pathname.startsWith(registry.pathname);

class Refused extends Error {}

async function once(address, settings, limit, timeout) {
  let url = new URL(address);
  const signal = AbortSignal.timeout(timeout);
  for (let hop = 0; hop <= 5; hop++) {
    const shown = `${url.origin}${url.pathname}`; // a redirect's query can be a secret
    const headers = {};
    // Redirects are followed by hand, so that each address is judged anew.
    if (settings.authorization && within(url, settings.registry)) headers.authorization = settings.authorization;
    const response = await fetch(url, { headers, redirect: "manual", signal });
    const location = response.headers.get("location");
    if (response.status >= 300 && response.status < 400 && location) {
      await response.body?.cancel();
      const next = new URL(location, url);
      if (next.protocol !== "https:" && next.protocol !== url.protocol) {
        throw new Refused(`${shown} redirects away from https`);
      }
      url = next;
      continue;
    }
    if (!response.ok) {
      await response.body?.cancel();
      let why = `${shown} answered ${response.status}`;
      if (response.status === 401 || response.status === 403) {
        const { host, pathname } = settings.registry;
        why += `. It needs a token: put //${host}${pathname}:_authToken in the user's npmrc (setup-node's registry-url does)`;
      }
      const retry = response.status === 408 || response.status === 429 || response.status >= 500;
      throw retry ? new Error(why) : new Refused(why);
    }
    const chunks = [];
    let size = 0;
    for await (const chunk of response.body) {
      size += chunk.length;
      if (size > limit) throw new Refused(`${shown} sent more than ${limit} bytes`);
      chunks.push(chunk);
    }
    return Buffer.concat(chunks);
  }
  throw new Refused(`${url.origin} redirects too many times`);
}

/** GET with three tries. `timeout` and `delay` are in milliseconds. */
async function get(url, settings, { limit = 20e6, timeout = 30_000, delay = 1000 } = {}) {
  for (let attempt = 1; ; attempt++) {
    try {
      return await once(url, settings, limit, timeout);
    } catch (exc) {
      if (!(exc instanceof Refused) && attempt < 3) {
        await new Promise((done) => setTimeout(done, delay * attempt));
        continue;
      }
      const cause = exc.cause?.message ?? exc.cause?.code;
      const why = cause ? `${exc.message} (${cause})` : exc.message;
      throw new Error([`download failed: ${why}.`, ...settings.hints].join(" "));
    }
  }
}

/** The registry's document for the package: its versions and dist-tags. */
export async function fetchMetadata(settings, options) {
  const url = new URL(NAME, settings.registry);
  const body = await get(url, settings, options);
  let metadata;
  try {
    metadata = JSON.parse(body.toString("utf8"));
  } catch {}
  if (!metadata?.versions) throw new Error(`${url.origin}${url.pathname} didn't answer with a package's metadata`);
  return metadata;
}

/** A release's tarball, checked against what npm signed. */
export async function download(metadata, version, settings, { keys, ...options } = {}) {
  const integrity = verifyRelease(metadata, version, keys);
  let address = String(metadata.versions[version].dist.tarball);
  // A mirror often passes npm's own addresses on.
  if (address.startsWith(NPMJS)) address = settings.registry.href + address.slice(NPMJS.length);
  if (!/^https?:\/\//i.test(address)) throw new Error(`${NAME}@${version} is refused: its tarball has no web address`);
  const bytes = await get(address, settings, options);
  if (sha512(bytes) !== integrity) {
    throw new Error(`${NAME}@${version} is refused: the file downloaded isn't the released one (wrong checksum)`);
  }
  return bytes;
}

const CLI = "package/build/roadmap.mjs";

const text = (field) => {
  const end = field.indexOf(0);
  return field.subarray(0, end === -1 ? field.length : end).toString("utf8");
};

/** A pax extended header's records, each "<length> <key>=<value>\n". */
function pax(data) {
  const records = {};
  for (let at = 0; at < data.length; ) {
    const space = data.indexOf(" ", at);
    const length = Number(data.subarray(at, space));
    if (space < 0 || !Number.isInteger(length) || length <= 0) throw new Error("the tarball has a broken header");
    const [key, ...value] = data
      .subarray(space + 1, at + length - 1)
      .toString("utf8")
      .split("=");
    records[key] = value.join("=");
    at += length;
  }
  return records;
}

/** The CLI in a release's tarball, the one entry that is ever read. */
export function extractCli(tarball) {
  const zipped = tarball[0] === 0x1f && tarball[1] === 0x8b;
  const tar = zipped ? gunzipSync(tarball, { maxOutputLength: 50e6 }) : tarball;
  let found = null;
  let longName;
  for (let at = 0; at + 512 <= tar.length && tar[at] !== 0; ) {
    const header = tar.subarray(at, at + 512);
    const size = Number.parseInt(text(header.subarray(124, 136)).trim() || "0", 8);
    const next = at + 512 + Math.ceil(size / 512) * 512;
    if (!(size >= 0) || at + 512 + size > tar.length) throw new Error("the tarball is cut short or broken");
    const data = tar.subarray(at + 512, at + 512 + size);
    const type = String.fromCharCode(header[156]);
    at = next;
    // These name the entry after them, and could give it our path.
    if (type === "x" || type === "g") {
      const records = pax(data);
      if (records.size !== undefined || (type === "g" && records.path !== undefined)) {
        throw new Error("the tarball has a header the action doesn't read");
      }
      longName = records.path ?? longName;
      continue;
    }
    if (type === "L") {
      longName = text(data);
      continue;
    }
    const prefix = text(header.subarray(257, 263)) === "ustar" ? text(header.subarray(345, 500)) : "";
    const name = longName ?? (prefix ? `${prefix}/` : "") + text(header.subarray(0, 100));
    longName = undefined;
    if (name !== CLI) continue;
    if (found) throw new Error(`the tarball has two entries named ${CLI}`);
    if (type !== "0" && type !== "\0") throw new Error(`${CLI} in the tarball is a link or not a file`);
    if (size > 10e6) throw new Error(`${CLI} in the tarball is too large`);
    found = data;
  }
  if (!found) {
    throw new Error(`the tarball has no ${CLI}: pass a release's tarball, or a roadmap.mjs, through the package input`);
  }
  return found;
}
