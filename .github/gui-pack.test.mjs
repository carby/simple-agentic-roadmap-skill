// gui-pack.sh on a fake binary. Run from anywhere:
// node --test .github/gui-pack.test.mjs
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { accessSync, constants, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'gui-pack.sh');

const real7z = process.env.PATH.split(delimiter).some((dir) => {
  try {
    accessSync(join(dir, '7z'), constants.X_OK);
    return true;
  } catch {
    return false;
  }
});

// Records its arguments and what the folder held, and makes the zip.
const fake7z = `#!/usr/bin/env bash
echo "$*" > "$FAKE/7z-args"
ls "$4" > "$FAKE/7z-files"
echo zip > "$3"
`;

// A temporary checkout: LICENSE at the root, the built binary under gui/.
function setup(t, exe = 'roadmap-gui') {
  const tmp = mkdtempSync(join(tmpdir(), 'gui-pack-'));
  t.after(() => rmSync(tmp, { recursive: true, force: true }));
  const gui = join(tmp, 'gui');
  const bin = join(tmp, 'bin');
  mkdirSync(join(gui, 'target', 'release'), { recursive: true });
  mkdirSync(bin);
  writeFileSync(join(tmp, 'LICENSE'), 'the licence\n');
  writeFileSync(join(gui, 'target', 'release', exe), 'the binary\n', { mode: 0o755 });

  const pack = (name, runnerOs, extra = {}) => {
    const r = spawnSync(script, {
      cwd: gui,
      encoding: 'utf8',
      env: {
        PATH: process.env.PATH,
        FAKE: tmp,
        VERSION: '1.2.3-rc.1',
        NAME: name,
        EXE: exe,
        RUNNER_OS: runnerOs,
        GITHUB_REPOSITORY: 'me/repo',
        ...extra,
      },
    });
    assert.equal(r.status, 0, r.stdout + r.stderr);
  };
  return { tmp, gui, bin, dist: join(gui, 'dist'), pack };
}

function untar(tmp, archive) {
  const out = join(tmp, 'out');
  mkdirSync(out);
  execFileSync('tar', ['-xzf', archive, '-C', out]);
  return out;
}

for (const [name, runnerOs] of [['linux-x86_64', 'Linux'], ['macos-arm64', 'macOS']]) {
  test(`${name}: a tar.gz with the binary, the licence and the README`, (t) => {
    const { tmp, dist, pack } = setup(t);
    pack(name, runnerOs);
    const dir = `roadmap-gui-1.2.3-rc.1-${name}`;
    assert.deepEqual(readdirSync(dist), [`${dir}.tar.gz`]);

    const listing = execFileSync('tar', ['-tvzf', join(dist, `${dir}.tar.gz`)], { encoding: 'utf8' });
    assert.match(listing, new RegExp(`^-rwx.* ${dir}/roadmap-gui$`, 'm'), 'the execute bit is kept');

    const out = untar(tmp, join(dist, `${dir}.tar.gz`));
    assert.deepEqual(readdirSync(out), [dir]);
    assert.deepEqual(readdirSync(join(out, dir)).sort(), ['LICENSE', 'README.txt', 'roadmap-gui']);
    assert.equal(readFileSync(join(out, dir, 'roadmap-gui'), 'utf8'), 'the binary\n');
    assert.equal(readFileSync(join(out, dir, 'LICENSE'), 'utf8'), 'the licence\n');

    const readme = readFileSync(join(out, dir, 'README.txt'), 'utf8');
    assert.ok(readme.startsWith(`roadmap-gui 1.2.3-rc.1 for ${name}: a gitk-style window`), readme);
    assert.match(readme, /npm install -g simple-agentic-roadmap-skill/);
    assert.match(readme, /roadmap-gui \[PATH\] \[--cli "<command>"\]/);
    assert.match(readme, /^https:\/\/github\.com\/me\/repo\/blob\/master\/gui\/README\.md#installing$/m);
    assert.equal(/\bbeta\b/.test(readme), name.startsWith('macos'), readme);
  });
}

test('a second run leaves one fresh archive', (t) => {
  const { dist, pack } = setup(t);
  pack('linux-x86_64', 'Linux');
  pack('linux-x86_64', 'Linux');
  assert.deepEqual(readdirSync(dist), ['roadmap-gui-1.2.3-rc.1-linux-x86_64.tar.gz']);
});

test('windows: a zip', (t) => {
  const { bin, tmp, dist, pack } = setup(t, 'roadmap-gui.exe');
  const dir = 'roadmap-gui-1.2.3-rc.1-windows-x86_64';
  if (!real7z) writeFileSync(join(bin, '7z'), fake7z, { mode: 0o755 });
  pack('windows-x86_64', 'Windows', { PATH: `${bin}${delimiter}${process.env.PATH}` });
  assert.deepEqual(readdirSync(dist), [`${dir}.zip`]);

  const files = ['LICENSE', 'README.txt', 'roadmap-gui.exe'];
  if (real7z) {
    const out = join(tmp, 'out');
    execFileSync('7z', ['x', join(dist, `${dir}.zip`), `-o${out}`]);
    assert.deepEqual(readdirSync(out), [dir]);
    assert.deepEqual(readdirSync(join(out, dir)).sort(), files);
    assert.ok(!/\bbeta\b/.test(readFileSync(join(out, dir, 'README.txt'), 'utf8')));
  } else {
    assert.equal(readFileSync(join(tmp, '7z-args'), 'utf8'), `a -tzip ${dir}.zip ${dir}\n`);
    assert.deepEqual(readFileSync(join(tmp, '7z-files'), 'utf8').trim().split('\n').sort(), files);
  }
  assert.ok(!existsSync(join(dist, dir)));
});
