// gui-attach.sh with a fake gh whose release is a temporary folder. Run from
// anywhere: node --test .github/gui-attach.test.mjs
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'gui-attach.sh');
const tag = 'gui-v1.2.3';
const archive = 'roadmap-gui-1.2.3-macos-arm64.tar.gz';
const sums = 'SHA256SUMS-macos';
const line = (data) => `${createHash('sha256').update(data).digest('hex')}  ${archive}\n`;

// Answers only the requests the script should make, so that anything else,
// such as editing the release or deleting an asset, fails the run.
// release.json holds the releases and the assets' states, assets/ their
// contents. `fail` makes a call fail; `broken` leaves a half-uploaded asset,
// or stores other bytes than were sent.
const fakeGh = `#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const fake = process.env.FAKE;
const file = path.join(fake, 'release.json');
const state = JSON.parse(fs.readFileSync(file, 'utf8'));
const args = process.argv.slice(2);
const die = (message, code = 1) => { console.error(message); process.exit(code); };
const unexpected = () => die('fake gh: unexpected arguments: ' + args.join(' '), 2);
const save = () => fs.writeFileSync(file, JSON.stringify(state));
const asset = (name) => path.join(fake, 'assets', name);

let call;
if (args[0] === 'api') {
  const [, url, paginate, jq, expr] = args;
  if (args.length !== 5 || paginate !== '--paginate' || jq !== '--jq') unexpected();
  const id = url.match(/^repos\\/me\\/repo\\/releases\\/(\\d+)\\/assets\\?per_page=100$/);
  if (url === 'repos/me/repo/releases?per_page=100') {
    if (expr !== '.[] | "\\\\(.id) \\\\(.draft) \\\\(.tag_name)"') unexpected();
    call = 'list releases';
  } else if (id && id[1] === '1') {
    if (expr !== '.[] | "\\\\(.state) \\\\(.name)"') unexpected();
    call = 'list assets';
  } else unexpected();
} else if (args[0] === 'release' && args[1] === 'download') {
  const [, , tag, r, repo, p, name, d, dir] = args;
  if (args.length !== 9 || tag !== state.tag || r !== '--repo' || repo !== 'me/repo' || p !== '--pattern' || d !== '--dir') unexpected();
  call = 'download ' + name;
} else if (args[0] === 'release' && args[1] === 'upload') {
  const [, , tag, from, r, repo, ...rest] = args;
  if (tag !== state.tag || r !== '--repo' || repo !== 'me/repo' || (rest.length && rest.join() !== '--clobber')) unexpected();
  call = 'upload ' + path.basename(from) + (rest.length ? ' --clobber' : '');
} else unexpected();

fs.appendFileSync(path.join(fake, 'calls'), call + '\\n');
if (state.fail && call.startsWith(state.fail)) die('gh: HTTP 502');

if (call === 'list releases') {
  // late: so many requests still see the release as a draft.
  const late = state.late > 0;
  if (late) { state.late--; save(); }
  for (const r of state.releases) console.log(r.id + ' ' + (late || r.draft) + ' ' + r.tag);
} else if (call === 'list assets') {
  for (const a of state.assets) console.log(a.state + ' ' + a.name);
} else if (call.startsWith('download ')) {
  const name = args[6];
  if (!state.assets.some((a) => a.name === name && a.state === 'uploaded')) die('no assets match the file pattern');
  fs.copyFileSync(asset(name), path.join(args[8], name), fs.constants.COPYFILE_EXCL);
} else {
  const from = args[3];
  const name = path.basename(from);
  const old = state.assets.findIndex((a) => a.name === name);
  if (old >= 0) {
    if (args.length !== 7) die('asset under the same name already exists: ' + name);
    state.assets.splice(old, 1);
  }
  const broken = state.broken && state.broken.name === name ? state.broken.how : null;
  state.assets.push({ name, state: broken === 'half' ? 'starter' : 'uploaded' });
  fs.writeFileSync(asset(name), broken ? 'garbled' : fs.readFileSync(from));
  save();
  if (broken === 'half') die('gh: connection reset');
}
`;

// What publishing left on the release, which must never change.
const published = {
  'roadmap-gui-1.2.3-linux-x86_64.tar.gz': 'linux',
  'roadmap-gui-1.2.3-windows-x86_64.zip': 'windows',
  SHA256SUMS: 'the sums of linux and windows\n',
};

function setup(t) {
  const tmp = mkdtempSync(join(tmpdir(), 'gui-attach-'));
  t.after(() => rmSync(tmp, { recursive: true, force: true }));
  const bin = join(tmp, 'bin');
  const assets = join(tmp, 'assets');
  const dist = join(tmp, 'dist');
  for (const dir of [bin, assets, dist]) mkdirSync(dir);
  writeFileSync(join(bin, 'gh'), fakeGh, { mode: 0o755 });
  // The waits between lookups, without the wait.
  writeFileSync(join(bin, 'sleep'), '#!/bin/sh\n', { mode: 0o755 });

  const state = {
    tag,
    releases: [
      { id: 9, draft: false, tag: 'gui-v1.2.3-rc.1' },
      { id: 1, draft: false, tag },
    ],
    assets: [],
  };
  const read = () => JSON.parse(readFileSync(join(tmp, 'release.json'), 'utf8'));
  const write = (change) => writeFileSync(join(tmp, 'release.json'), JSON.stringify({ ...read(), ...change }));
  writeFileSync(join(tmp, 'release.json'), JSON.stringify(state));

  // Puts an asset on the release, as an earlier run would have left it.
  const put = (name, data, assetState = 'uploaded') => {
    writeFileSync(join(assets, name), data);
    write({ assets: [...read().assets.filter((a) => a.name !== name), { name, state: assetState }] });
  };
  for (const [name, data] of Object.entries(published)) put(name, data);

  // Runs the script on a local build holding `build`.
  const attach = (build = 'the build', name = archive) => {
    writeFileSync(join(tmp, 'calls'), '');
    writeFileSync(join(dist, name), build);
    const r = spawnSync(script, [join('dist', name)], {
      cwd: tmp,
      encoding: 'utf8',
      env: {
        PATH: `${bin}${delimiter}${process.env.PATH}`,
        FAKE: tmp,
        TMPDIR: tmp,
        TAG: tag,
        GITHUB_REPOSITORY: 'me/repo',
        GH_TOKEN: 'token',
      },
    });
    const calls = readFileSync(join(tmp, 'calls'), 'utf8').split('\n').filter(Boolean);
    assert.ok(!r.stderr.includes('unexpected arguments'), r.stderr);
    for (const [other, data] of Object.entries(published)) {
      assert.equal(readFileSync(join(assets, other), 'utf8'), data, `${other} changed`);
      assert.ok(read().assets.some((a) => a.name === other && a.state === 'uploaded'), `${other} is gone`);
    }
    return { status: r.status, out: r.stdout + r.stderr, calls, uploads: calls.filter((c) => c.startsWith('upload ')) };
  };

  const asset = (name) => (existsSync(join(assets, name)) ? readFileSync(join(assets, name), 'utf8') : null);
  const stateOf = (name) => read().assets.find((a) => a.name === name)?.state;
  return { tmp, attach, put, write, asset, stateOf };
}

function ok(r) {
  assert.equal(r.status, 0, r.out);
}
function fails(r, error) {
  assert.notEqual(r.status, 0, r.out);
  assert.match(r.out, new RegExp(`^::error::.*${error.source}`, 'm'));
}

// Both macOS files are up, and `sha256sum -c` passes on them.
function assertAttached({ asset, stateOf }, build) {
  assert.equal(stateOf(archive), 'uploaded');
  assert.equal(stateOf(sums), 'uploaded');
  assert.equal(asset(archive), build);
  assert.equal(asset(sums), line(build));
}

test('adds the checksum, then the archive, then checks what was published', (t) => {
  const release = setup(t);
  const r = release.attach();
  ok(r);
  assert.deepEqual(r.calls, ['list releases', 'list assets', `upload ${sums} --clobber`, `upload ${archive}`, `download ${archive}`]);
  assertAttached(release, 'the build');
  execFileSync('sha256sum', ['-c', sums], { cwd: join(release.tmp, 'assets') });
  assert.deepEqual(readdirSync(release.tmp).filter((f) => f.startsWith('tmp.')), [], 'the temporary folder is removed');
});

test('a second run, with another build, changes nothing', (t) => {
  const release = setup(t);
  ok(release.attach('first'));
  const r = release.attach('second');
  ok(r);
  assert.deepEqual(r.uploads, []);
  assert.match(r.out, /nothing to do/);
  assertAttached(release, 'first');
});

for (const [what, leftover] of [['no checksum', null], ['a half-uploaded checksum', 'starter']]) {
  test(`an archive with ${what}: the checksum comes from the published archive`, (t) => {
    const release = setup(t);
    release.put(archive, 'published');
    if (leftover) release.put(sums, 'half', leftover);
    const r = release.attach('local');
    ok(r);
    assert.deepEqual(r.uploads, [`upload ${sums} --clobber`]);
    assertAttached(release, 'published');
  });
}

test('an archive that its checksum does not match fails, and both stay', (t) => {
  const release = setup(t);
  release.put(archive, 'published');
  release.put(sums, line('something else'));
  const r = release.attach('something else');
  fails(r, /doesn't match/);
  assert.deepEqual(r.uploads, []);
  assert.equal(release.asset(archive), 'published');
  assert.equal(release.asset(sums), line('something else'));
});

test('a half-uploaded archive counts as missing and is replaced', (t) => {
  const release = setup(t);
  release.put(sums, line('old'));
  release.put(archive, 'half', 'starter');
  const r = release.attach();
  ok(r);
  assert.deepEqual(r.uploads, [`upload ${sums} --clobber`, `upload ${archive} --clobber`]);
  assert.match(r.out, /half-uploaded/);
  assertAttached(release, 'the build');
});

test('a checksum without its archive is replaced', (t) => {
  const release = setup(t);
  release.put(sums, line('old'));
  ok(release.attach());
  assertAttached(release, 'the build');
});

test('an upload that fails after the checksum: a run with another build recovers', (t) => {
  const release = setup(t);
  release.write({ fail: `upload ${archive}` });
  fails(release.attach('first'), /couldn't upload/);
  assert.equal(release.asset(sums), line('first'));
  assert.equal(release.asset(archive), null);

  release.write({ fail: null });
  ok(release.attach('second'));
  assertAttached(release, 'second');
});

test('an archive upload that breaks off halfway: the next run recovers', (t) => {
  const release = setup(t);
  release.write({ broken: { name: archive, how: 'half' } });
  fails(release.attach('first'), /couldn't upload/);
  release.write({ broken: null });
  ok(release.attach('second'));
  assertAttached(release, 'second');
});

test('a published archive that is not the one sent fails', (t) => {
  const release = setup(t);
  release.write({ broken: { name: archive, how: 'garbled' } });
  fails(release.attach(), /not the one that was uploaded/);
});

test('no release for the tag', (t) => {
  const release = setup(t);
  release.write({ releases: [{ id: 9, draft: false, tag: 'gui-v1.2.3-rc.1' }] });
  const r = release.attach();
  fails(r, /no release gui-v1\.2\.3 /);
  // Asked a few times, in case the list is late.
  assert.deepEqual(r.calls, Array(4).fill('list releases'));
});

test('a release that the list shows late is waited for', (t) => {
  const s = setup(t);
  s.write({ late: 2 });
  ok(s.attach());
  assert.equal(s.asset(archive), 'the build');
});

test('a release that is only a draft', (t) => {
  const release = setup(t);
  release.write({ releases: [{ id: 1, draft: true, tag }] });
  const r = release.attach();
  fails(r, /draft/);
  // Asked a few times, in case the list is late.
  assert.deepEqual(r.calls, Array(4).fill('list releases'));
});

for (const [call, error, existing] of [
  ['list releases', /couldn't list the releases/],
  ['list assets', /couldn't list the assets/],
  [`upload ${sums}`, /couldn't upload SHA256SUMS-macos/],
  [`download ${archive}`, /couldn't download/],
  [`download ${sums}`, /couldn't download SHA256SUMS-macos/, true],
]) {
  test(`gh failing to ${call} fails the run`, (t) => {
    const release = setup(t);
    if (existing) {
      release.put(archive, 'published');
      release.put(sums, line('published'));
    }
    release.write({ fail: call });
    const r = release.attach();
    fails(r, error);
    assert.equal(r.calls.at(-1).startsWith(call), true, 'nothing after the failure');
  });
}

test('only a macOS archive is taken', (t) => {
  const release = setup(t);
  const r = release.attach('mine', 'roadmap-gui-1.2.3-linux-x86_64.tar.gz');
  fails(r, /not a macOS archive/);
  assert.deepEqual(r.calls, []);
});
