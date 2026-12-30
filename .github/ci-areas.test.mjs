// The table of ci-areas.sh: which jobs each path runs. Run from anywhere:
// node --test .github/ci-areas.test.mjs
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const script = join(dir, 'ci-areas.sh');

function run(input) {
  const r = spawnSync(script, { input, encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  return r;
}

// The areas that are true, after checking that all four were printed.
function areas(...paths) {
  const lines = run(paths.map((p) => `${p}\n`).join('')).stdout.trim().split('\n');
  const pairs = lines.map((l) => l.split('='));
  assert.deepEqual(pairs.map(([k]) => k), ['cli', 'gui', 'platforms', 'action']);
  for (const [, v] of pairs) assert.match(v, /^(true|false)$/);
  return pairs.filter(([, v]) => v === 'true').map(([k]) => k).join(' ');
}

const all = 'cli gui platforms action';

// One path or more for every pattern in the script.
const map = {
  '': [
    'cli/docs/format.md',
    'cli/docs/deep/er.md',
    'cli/README.md',
    'cli/CHANGELOG.md',
    'cli/CONTRIBUTING.md',
    'cli/LICENSE',
    'LICENSE',
    'CLAUDE.md',
    'gui/README.md',
    'README.md',
    '.gitignore',
    '.gitattributes',
    '.claude/settings.json',
    '.github/workflows/release.yml',
    '.github/workflows/gui-release.yml',
  ],
  cli: ['cli/SKILL.md', 'cli/references/setup.md', 'cli/assets/template.md', 'biome.json'],
  'cli gui action': [
    'cli/src/cli.ts',
    'cli/package.json',
    'cli/test/fixtures/json-schema-1.json',
    'cli/test/fixtures/valid/roadmap/README.md',
  ],
  'gui platforms': [
    'gui/src/main.rs',
    'gui/Cargo.lock',
    // Markdown that the GUI's tests read, not documentation.
    'gui/tests/fixtures/check-problems/roadmap/README.md',
    'gui/tests/fixtures/check-problems/roadmap/done.md',
  ],
  action: ['roadmap/items/a.md', 'roadmap/README.md', 'action.yml'],
  [all]: [
    '.github/workflows/ci.yml',
    '.github/ci-areas.sh',
    '.github/ci-changes.sh',
    '.github/workflows/new.yml',
    'new-folder/file',
    'package.json',
    'docs/README.md',
    // git quotes a path with non-ASCII in it, whatever folder it is in.
    '"cli/docs/\\303\\251.md"',
  ],
};

for (const [expected, paths] of Object.entries(map)) {
  for (const path of paths) {
    test(`${path} runs ${expected || 'nothing'}`, () => assert.equal(areas(path), expected));
  }
}

test('several paths run the union of their areas', () => {
  assert.equal(areas('cli/docs/a.md', 'roadmap/a.md', 'cli/SKILL.md'), 'cli action');
  assert.equal(areas('gui/src/main.rs', 'action.yml'), 'gui platforms action');
  assert.equal(areas('new-folder/file', 'cli/docs/a.md'), all);
});

test('no path runs everything', () => {
  assert.equal(areas(), all);
  assert.equal(areas('', ''), all);
});

test('each path is logged with its areas', () => {
  assert.equal(run('gui/a\nREADME.md\n').stderr, 'gui/a: gui platforms\nREADME.md: none\n');
});

// A new folder or root file runs everything until it is mapped. Adding it
// here instead has to be a decision.
test('every tracked file that runs everything is on a short list', () => {
  const short = [
    '.github/ci-areas.sh',
    '.github/ci-areas.test.mjs',
    '.github/ci-changes.sh',
    '.github/ci-changes.test.mjs',
    '.github/ci-workflow.test.mjs',
    '.github/gui-attach.sh',
    '.github/gui-attach.test.mjs',
    '.github/gui-pack.sh',
    '.github/gui-pack.test.mjs',
    '.github/gui-release.test.mjs',
    '.github/workflow-text.mjs',
    '.github/workflows/ci.yml',
  ];
  const tracked = execFileSync('git', ['ls-files'], { cwd: join(dir, '..'), encoding: 'utf8' });
  const unlisted = run(tracked)
    .stderr.split('\n')
    .filter((l) => l.endsWith(': everything'))
    .map((l) => l.slice(0, -': everything'.length))
    .filter((p) => !short.includes(p));
  assert.deepEqual(unlisted, []);
});
