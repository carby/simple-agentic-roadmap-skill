// ci-changes.sh in a temporary repo, with a fake gh. Run from anywhere:
// node --test .github/ci-changes.test.mjs
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'ci-changes.sh');
const all = 'cli gui platforms action';

// Answers only the one request, and with the runs as --jq would print them.
const fakeGh = `#!/usr/bin/env bash
echo called >> "$FAKE/gh-calls"
want='repos/me/repo/actions/workflows/ci.yml/runs?branch=master&status=success&per_page=100'
jq='.workflow_runs[] | "\\(.event) \\(.head_branch) \\(.conclusion) \\(.head_sha)"'
if [ $# != 4 ] || [ "$1" != api ] || [ "$2" != "$want" ] || [ "$3" != --jq ] || [ "$4" != "$jq" ]; then
  echo "fake gh: unexpected arguments: $*" >&2
  exit 2
fi
if [ -e "$FAKE/gh-fails" ]; then echo "gh: HTTP 403" >&2; exit 1; fi
cat "$FAKE/runs"
`;

// A temporary folder with a repo in it and the fake gh on PATH. Nothing of
// the user's git config or of an outer CI run reaches either.
function setup(t) {
  const tmp = mkdtempSync(join(tmpdir(), 'ci-changes-'));
  t.after(() => rmSync(tmp, { recursive: true, force: true }));
  const repo = join(tmp, 'repo');
  const bin = join(tmp, 'bin');
  mkdirSync(repo);
  mkdirSync(bin);
  writeFileSync(join(bin, 'gh'), fakeGh, { mode: 0o755 });
  writeFileSync(join(tmp, 'runs'), '');
  const env = {
    PATH: `${bin}${delimiter}${process.env.PATH}`,
    HOME: tmp,
    FAKE: tmp,
    GIT_CONFIG_GLOBAL: '/dev/null',
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_AUTHOR_NAME: 'Test',
    GIT_AUTHOR_EMAIL: 'test@example.com',
    GIT_COMMITTER_NAME: 'Test',
    GIT_COMMITTER_EMAIL: 'test@example.com',
  };
  const git = (...args) => execFileSync('git', args, { cwd: repo, env, encoding: 'utf8' }).trim();
  git('init', '-q', '-b', 'master');

  // A commit that adds or changes these files.
  let n = 0;
  const commit = (...paths) => {
    for (const path of paths) {
      mkdirSync(dirname(join(repo, path)), { recursive: true });
      writeFileSync(join(repo, path), `${++n}\n`);
    }
    git('add', '-A');
    git('commit', '-q', '--allow-empty', '-m', 'c');
    return git('rev-parse', 'HEAD');
  };

  // What gh lists, newest first.
  const runs = (...list) => {
    const lines = list.map(
      ({ sha, event = 'push', branch = 'master', conclusion = 'success' }) =>
        `${event} ${branch} ${conclusion} ${sha}\n`,
    );
    writeFileSync(join(tmp, 'runs'), lines.join(''));
  };

  const run = (event = 'push', ref = 'refs/heads/master') => {
    const output = join(tmp, 'output');
    writeFileSync(output, '');
    const r = spawnSync(script, {
      cwd: repo,
      encoding: 'utf8',
      env: {
        ...env,
        GITHUB_EVENT_NAME: event,
        GITHUB_REF: ref,
        GITHUB_REPOSITORY: 'me/repo',
        GITHUB_OUTPUT: output,
      },
    });
    const out = Object.fromEntries(
      readFileSync(output, 'utf8')
        .split('\n')
        .filter(Boolean)
        .map((l) => l.split('=')),
    );
    return {
      status: r.status,
      log: r.stdout + r.stderr,
      out,
      green: out.green,
      areas: ['cli', 'gui', 'platforms', 'action'].filter((a) => out[a] === 'true').join(' '),
    };
  };

  // Like run, but it must succeed and write exactly the five outputs.
  const ok = (...args) => {
    const r = run(...args);
    assert.equal(r.status, 0, r.log);
    assert.deepEqual(Object.keys(r.out), ['cli', 'gui', 'platforms', 'action', 'green']);
    for (const a of ['cli', 'gui', 'platforms', 'action']) assert.match(r.out[a], /^(true|false)$/);
    return r;
  };

  const asked = () => existsSync(join(tmp, 'gh-calls'));
  return { tmp, repo, bin, git, commit, runs, run, ok, asked };
}

// base, then a GUI change, then a roadmap change at HEAD.
function history(t) {
  const s = setup(t);
  const base = s.commit('cli/a', 'gui/a', 'roadmap/a');
  const gui = s.commit('gui/a');
  const head = s.commit('roadmap/a');
  return { ...s, base, gui, head };
}

test('a push to master runs what changed since the last green run', (t) => {
  const s = history(t);
  s.runs({ sha: s.gui }, { sha: s.base });
  const r = s.ok();
  assert.equal(r.green, s.gui);
  assert.equal(r.areas, 'action');
});

test('a red run in between keeps its changes in the diff', (t) => {
  const s = history(t);
  s.runs({ sha: s.gui, conclusion: 'failure' }, { sha: s.base });
  const r = s.ok();
  assert.equal(r.green, s.base);
  assert.equal(r.areas, 'gui platforms action');
});

test('a run started by hand on master counts', (t) => {
  const s = history(t);
  s.runs({ sha: s.gui, event: 'workflow_dispatch' }, { sha: s.base });
  assert.equal(s.ok().green, s.gui);
});

for (const [name, row] of [
  ['of another branch', { branch: 'other' }],
  ['of a pull request', { event: 'pull_request' }],
  ['on a schedule', { event: 'schedule' }],
  ['that was cancelled', { conclusion: 'cancelled' }],
]) {
  test(`a run ${name} doesn't count`, (t) => {
    const s = history(t);
    s.runs({ sha: s.gui, ...row }, { sha: s.base });
    assert.equal(s.ok().green, s.base);
  });
}

test("a commit that isn't an ancestor doesn't count", (t) => {
  const s = history(t);
  s.git('checkout', '-q', '-b', 'side', s.base);
  const side = s.commit('cli/side');
  s.git('checkout', '-q', 'master');
  s.runs({ sha: side }, { sha: s.base });
  assert.equal(s.ok().green, s.base);
});

test("a commit that doesn't exist, or HEAD itself, doesn't count", (t) => {
  const s = history(t);
  s.runs({ sha: '0123456789'.repeat(4) }, { sha: s.head }, { sha: s.base });
  assert.equal(s.ok().green, s.base);
});

test('with no green run, everything runs', (t) => {
  const s = history(t);
  s.runs({ sha: s.gui, conclusion: 'failure' }, { sha: s.head });
  const r = s.ok();
  assert.equal(r.green, 'none');
  assert.equal(r.areas, all);
});

test('when gh fails, everything runs, with a warning', (t) => {
  const s = history(t);
  writeFileSync(join(s.tmp, 'gh-fails'), '');
  const r = s.ok();
  assert.equal(r.green, 'error');
  assert.equal(r.areas, all);
  assert.match(r.log, /^::warning::/m);
});

test('a push with an empty diff runs everything', (t) => {
  const s = history(t);
  s.commit();
  s.runs({ sha: s.head });
  assert.equal(s.ok().areas, all);
});

test('a file moved out of an area still runs that area', (t) => {
  const s = history(t);
  mkdirSync(join(s.repo, 'cli/docs'), { recursive: true });
  s.git('mv', 'gui/a', 'cli/docs/a');
  s.commit();
  s.runs({ sha: s.head });
  assert.equal(s.ok().areas, 'gui platforms');
});

// HEAD as GitHub makes it: master merged with the branch, master first.
function pullRequest(t) {
  const s = history(t);
  s.git('checkout', '-q', '-b', 'topic', s.gui);
  s.commit('cli/SKILL.md');
  s.git('checkout', '-q', '--detach', s.head);
  s.git('merge', '-q', '--no-ff', '-m', 'merge', 'topic');
  return s;
}

const prRef = 'refs/pull/1/merge';

test('a pull request runs what it changes, and looks up the green run', (t) => {
  const s = pullRequest(t);
  s.runs({ sha: s.base });
  const r = s.ok('pull_request', prRef);
  assert.equal(r.areas, 'cli');
  assert.equal(r.green, s.base);
  assert.ok(r.log.includes(s.base));
});

test('a pull request still runs by its paths when gh fails', (t) => {
  const s = pullRequest(t);
  writeFileSync(join(s.tmp, 'gh-fails'), '');
  const r = s.ok('pull_request', prRef);
  assert.equal(r.areas, 'cli');
  assert.equal(r.green, 'error');
});

test('a run by hand on master runs everything', (t) => {
  const s = history(t);
  s.runs({ sha: s.gui });
  const r = s.ok('workflow_dispatch');
  assert.equal(r.areas, all);
  assert.equal(r.green, s.gui);
});

test('a run by hand elsewhere runs everything, and asks nothing', (t) => {
  const s = history(t);
  s.runs({ sha: s.gui });
  const r = s.ok('workflow_dispatch', 'refs/heads/topic');
  assert.equal(r.areas, all);
  assert.equal(r.green, 'none');
  assert.equal(s.asked(), false);
});

test("a pull request whose base doesn't exist fails", (t) => {
  const s = setup(t);
  s.commit('gui/a');
  const r = s.run('pull_request', prRef);
  assert.notEqual(r.status, 0, r.log);
  assert.deepEqual(r.out, {});
});

for (const event of ['push', 'pull_request']) {
  test(`a diff that fails on a ${event} fails the script`, (t) => {
    const s = event === 'push' ? history(t) : pullRequest(t);
    s.runs({ sha: s.base });
    const real = execFileSync('bash', ['-c', 'command -v git'], { encoding: 'utf8' }).trim();
    writeFileSync(
      join(s.bin, 'git'),
      `#!/usr/bin/env bash\nif [ "$1" = diff ]; then echo "fatal: broken diff" >&2; exit 128; fi\nexec '${real}' "$@"\n`,
      { mode: 0o755 },
    );
    const r = s.run(event, event === 'push' ? 'refs/heads/master' : prRef);
    assert.notEqual(r.status, 0, r.log);
    assert.match(r.log, /broken diff/);
    assert.deepEqual(r.out, {});
  });
}
