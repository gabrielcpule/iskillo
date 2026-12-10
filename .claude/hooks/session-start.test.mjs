// Tests for the SessionStart hook (#121): sample hook input on stdin, run
// through the launcher, checking what it prints and the git config it leaves.
// Each test builds iskillo-shaped git repositories in the temp folder; git's
// global config is a temp file (GIT_CONFIG_GLOBAL) and the system config is
// off, so the machine's own git identity and hooks never count. No network.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { BUDGET_MS, CALL_MS, REDIRECTING, shown } from './session-start.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const githooks = path.join(here, '..', '..', '.githooks');
const PERSON = '1234+a-person@users.noreply.github.com';
const cleanup = [];
// The checkout these tests run from keeps its git config as it was.
const ownConfig = () => spawnSync('git', ['-C', here, 'config', '--local', '--list'], { encoding: 'utf8' }).stdout;
const ownConfigBefore = ownConfig();
after(() => {
  for (const dir of cleanup) fs.rmSync(dir, { recursive: true, force: true });
  assert.equal(ownConfig(), ownConfigBefore, "the tests left this checkout's git config alone");
});

function tmp(prefix) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
  cleanup.push(dir);
  return dir;
}

// Every test folder is made directly in the temp folder, and git never looks
// above it for a repository (GIT_CEILING_DIRECTORIES): with TMPDIR inside a
// checkout, a "plain folder" must not turn out to be that checkout.
const tmpRoot = fs.realpathSync(os.tmpdir());

/**
 * A clean environment: a temp home and global git config (holding `global`,
 * git config text), no system config, no identity variables, and none of the
 * variables that point git at another repository.
 */
function environment(global = '', extra = {}) {
  const home = tmp('iskillo-start-home-');
  const globalFile = path.join(home, 'gitconfig');
  fs.writeFileSync(globalFile, global);
  const env = { ...process.env };
  for (const name of Object.keys(env)) {
    if (/^GIT_/.test(name) || ['EMAIL', 'ISKILLO_COORDINATOR'].includes(name)) delete env[name];
  }
  Object.assign(env, { HOME: home, GIT_CONFIG_GLOBAL: globalFile, GIT_CONFIG_NOSYSTEM: '1', GIT_CEILING_DIRECTORIES: tmpRoot, ISKILLO_HOOKS_STATE_DIR: tmp('iskillo-start-state-') });
  return { ...env, ...extra };
}

const PERSON_GLOBAL = `[user]\n\tname = A Person\n\temail = ${PERSON}\n`;
const AGENT_GLOBAL = '[user]\n\tname = Claude\n\temail = noreply@anthropic.com\n';

function git(env, dir, ...args) {
  const r = spawnSync('git', ['-C', dir, ...args], { env, encoding: 'utf8' });
  return { status: r.status, out: (r.stdout ?? '').trim(), err: r.stderr ?? '' };
}

function ok(env, dir, ...args) {
  const r = git(env, dir, ...args);
  assert.equal(r.status, 0, `git ${args.join(' ')}: ${r.err}`);
  return r.out;
}

/** The checkout's own (local) core.hooksPath, or null. */
function localHooksPath(env, dir) {
  const r = git(env, dir, 'config', '--local', '--get', 'core.hooksPath');
  return r.status === 0 ? r.out : null;
}

/** A committed iskillo-shaped repository carrying a copy of `.githooks/`. */
function checkout(env) {
  const root = tmp('iskillo-start-');
  ok(env, root, 'init', '-q', '-b', 'main');
  ok(env, root, 'config', 'commit.gpgsign', 'false');
  fs.mkdirSync(path.join(root, 'crates', 'iskillo-core'), { recursive: true });
  fs.writeFileSync(path.join(root, 'crates', 'iskillo-core', 'Cargo.toml'), '[package]\nname = "iskillo-core"\n');
  fs.cpSync(githooks, path.join(root, '.githooks'), { recursive: true });
  ok(env, root, 'add', '-A');
  ok(env, root, '-c', `user.email=${PERSON}`, '-c', 'user.name=A Person', 'commit', '-q', '--no-verify', '-m', 'start');
  return root;
}

// The hook runs from a temp folder outside any repository: a test whose
// input has no `cwd` must never reach the checkout the tests run from.
function run(input, env, cwd = tmp('iskillo-start-cwd-')) {
  const r = spawnSync('sh', [path.join(here, 'session-start.sh')], { cwd, input: typeof input === 'string' ? input : JSON.stringify(input), encoding: 'utf8', env });
  assert.equal(r.status, 0, `the hook exits 0 (stderr: ${r.stderr})`);
  return r;
}

const start = (cwd, source = 'startup') => ({ session_id: 'start-test', transcript_path: '/nowhere.jsonl', cwd, hook_event_name: 'SessionStart', source });

/** The hook's JSON output: its additionalContext and systemMessage. */
function output(r) {
  assert.notEqual(r.stdout, '', 'the hook printed something');
  const out = JSON.parse(r.stdout);
  if (out.hookSpecificOutput) assert.equal(out.hookSpecificOutput.hookEventName, 'SessionStart');
  return { context: out.hookSpecificOutput?.additionalContext ?? '', message: out.systemMessage ?? '' };
}

test('core.hooksPath unset: set to .githooks in the local config, and Claude is told', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  assert.equal(localHooksPath(env, root), null);
  const { context, message } = output(run(start(root), env));
  assert.equal(localHooksPath(env, root), '.githooks');
  assert.match(context, /core\.hooksPath/);
  assert.match(context, /\.githooks/);
  assert.match(message, /git config --local core\.hooksPath \.githooks/, 'the person sees their config changed');
  assert.doesNotMatch(message, /\n/);
  // Nothing in the global config.
  assert.equal(fs.readFileSync(env.GIT_CONFIG_GLOBAL, 'utf8'), PERSON_GLOBAL);
});

test('core.hooksPath already .githooks (in any spelling): nothing printed, nothing changed', () => {
  for (const value of ['.githooks', './.githooks', '.githooks/', null]) {
    const env = environment(PERSON_GLOBAL);
    const root = checkout(env);
    const spelled = value ?? path.join(root, '.githooks');
    ok(env, root, 'config', 'core.hooksPath', spelled);
    const before = fs.readFileSync(path.join(root, '.git', 'config'), 'utf8');
    for (const source of ['startup', 'resume', 'clear', 'compact']) {
      const r = run(start(root, source), env);
      assert.equal(r.stdout, '', `quiet for ${spelled} on ${source}`);
      assert.equal(r.stderr, '');
    }
    assert.equal(fs.readFileSync(path.join(root, '.git', 'config'), 'utf8'), before);
  }
});

test('the second run after setting it is quiet', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  output(run(start(root), env));
  assert.equal(run(start(root, 'resume'), env).stdout, '');
});

test('core.hooksPath set to something else: left alone, with a warning for Claude and the person', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  ok(env, root, 'config', 'core.hooksPath', 'my-hooks');
  const { context, message } = output(run(start(root), env));
  assert.equal(localHooksPath(env, root), 'my-hooks');
  assert.match(context, /my-hooks/);
  assert.match(context, /-c core\.hooksPath=\.githooks/, 'says how to run the iskillo hooks per command');
  assert.match(message, /core\.hooksPath/);
});

test('core.hooksPath set in the global config: no local one is added over it', () => {
  const env = environment(`${PERSON_GLOBAL}[core]\n\thooksPath = ~/global-hooks\n`);
  const root = checkout(env);
  const { context } = output(run(start(root), env));
  assert.equal(localHooksPath(env, root), null);
  assert.match(context, /global-hooks/);
  assert.match(context, /global/i);
});

test('hooks of the person\'s own in .git/hooks: not replaced, with a warning', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  const own = path.join(root, '.git', 'hooks', 'pre-commit');
  fs.writeFileSync(own, '#!/bin/sh\nexit 0\n', { mode: 0o755 });
  const { context, message } = output(run(start(root), env));
  assert.equal(localHooksPath(env, root), null);
  assert.match(context, /pre-commit/);
  assert.match(message, /\.git\/hooks|own hooks/);
  // git's own .sample files don't count.
  fs.rmSync(own);
  assert.ok(fs.readdirSync(path.join(root, '.git', 'hooks')).some((f) => f.endsWith('.sample')), 'git init made sample hooks');
  output(run(start(root), env));
  assert.equal(localHooksPath(env, root), '.githooks');
});

test('an AI agent\'s address as the git identity: Claude is told to set the person\'s, and nothing is written', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  ok(env, root, 'config', 'core.hooksPath', '.githooks');
  const { context, message } = output(run(start(root), env));
  assert.match(context, /noreply@anthropic\.com/);
  assert.match(context, /git config user\.email/);
  assert.match(context, /noreply address/);
  assert.match(context, /ask/i, 'says to ask rather than guess');
  assert.doesNotMatch(context, /\d+\+[a-z0-9-]+@users\.noreply\.github\.com/i, 'names no address to use');
  assert.match(message, /noreply@anthropic\.com/);
  assert.equal(git(env, root, 'config', '--local', '--get', 'user.email').status, 1, 'no address written');
  assert.equal(fs.readFileSync(env.GIT_CONFIG_GLOBAL, 'utf8'), AGENT_GLOBAL);
});

test('the agent-identity warning covers rules.sh\'s addresses, any case, and the identity variables', () => {
  for (const [extra, shown] of [
    [{ GIT_AUTHOR_EMAIL: 'NoReply@Anthropic.com' }, /GIT_AUTHOR_EMAIL/],
    [{ GIT_COMMITTER_EMAIL: 'cursoragent@cursor.com' }, /GIT_COMMITTER_EMAIL/],
    [{ GIT_AUTHOR_EMAIL: 'claude[bot]@users.noreply.github.com' }, /GIT_AUTHOR_EMAIL/],
  ]) {
    const env = environment(PERSON_GLOBAL, extra);
    const root = checkout(env);
    ok(env, root, 'config', 'core.hooksPath', '.githooks');
    const { context } = output(run(start(root), env));
    assert.match(context, shown, JSON.stringify(extra));
  }
});

test('a person\'s address in the checkout over an agent\'s global one: quiet', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  ok(env, root, 'config', 'core.hooksPath', '.githooks');
  ok(env, root, 'config', 'user.email', PERSON);
  assert.equal(run(start(root), env).stdout, '');
});

test('both at once: the hooks path is set and the identity warned about, in one context', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  const { context } = output(run(start(root), env));
  assert.equal(localHooksPath(env, root), '.githooks');
  assert.match(context, /core\.hooksPath/);
  assert.match(context, /noreply@anthropic\.com/);
});

test('not a git checkout, or not iskillo\'s: nothing printed, nothing written', () => {
  const env = environment(AGENT_GLOBAL);
  const plain = tmp('iskillo-start-plain-');
  const r = run(start(plain), env);
  assert.equal(r.stdout, '');
  assert.equal(r.stderr, '');
  assert.deepEqual(fs.readdirSync(plain), []);

  const other = tmp('iskillo-start-other-');
  ok(env, other, 'init', '-q');
  fs.mkdirSync(path.join(other, '.githooks'));
  fs.writeFileSync(path.join(other, '.githooks', 'pre-commit'), '#!/bin/sh\n');
  assert.equal(run(start(other), env).stdout, '');
  assert.equal(localHooksPath(env, other), null, 'another repository\'s .githooks is never turned on');

  const missing = path.join(plain, 'gone');
  assert.equal(run(start(missing), env).stdout, '');
});

test('a subfolder of the checkout: the checkout\'s config', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  output(run(start(path.join(root, 'crates', 'iskillo-core')), env));
  assert.equal(localHooksPath(env, root), '.githooks');
});

test('a worktree: set in the repository\'s shared config, where it resolves to each worktree\'s own .githooks', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  const wt = path.join(tmp('iskillo-start-wt-'), 'wt');
  ok(env, root, 'worktree', 'add', '-q', wt, '-b', 'ticket/1-x');
  output(run(start(wt), env));
  assert.equal(localHooksPath(env, root), '.githooks', 'in the shared .git/config');
  assert.equal(localHooksPath(env, wt), '.githooks');
  // A relative core.hooksPath is taken from the top of the worktree git runs in.
  fs.writeFileSync(path.join(wt, '.githooks', 'pre-commit'), '#!/bin/sh\necho worktree-hook >&2\nexit 1\n', { mode: 0o755 });
  const inWt = git(env, wt, 'commit', '-q', '--allow-empty', '-m', 'x');
  assert.equal(inWt.status, 1);
  assert.match(inWt.err, /worktree-hook/);
  const inMain = git(env, root, 'commit', '-q', '--allow-empty', '-m', 'y');
  assert.equal(inMain.status, 0, inMain.err);
  // Already on in the main checkout now: quiet there.
  assert.equal(run(start(root), env).stdout, '');
});

test('unreadable input, or no absolute cwd: nothing written, even when run from inside a checkout', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  const before = fs.readFileSync(path.join(root, '.git', 'config'), 'utf8');
  for (const input of ['not json', '', '{}', '{"cwd": 5}', '{"cwd": ""}', '{"cwd": "."}', '{"cwd": "crates"}', '{"cwd": "crates/iskillo-core"}']) {
    for (const from of [root, path.join(root, 'crates')]) {
      const r = run(input, env, from);
      assert.equal(r.stdout, '', `quiet for ${input} from ${from}`);
      assert.equal(r.stderr, '');
    }
  }
  assert.equal(fs.readFileSync(path.join(root, '.git', 'config'), 'utf8'), before);
  assert.equal(localHooksPath(env, root), null);
});

test('no git: the session goes ahead, quietly', () => {
  const env = environment(PERSON_GLOBAL);
  // A PATH holding only node and what the launcher needs: no git to run.
  const bin = tmp('iskillo-start-bin-');
  fs.symlinkSync(process.execPath, path.join(bin, 'node'));
  const dirname = spawnSync('sh', ['-c', 'command -v dirname'], { encoding: 'utf8' }).stdout.trim();
  fs.symlinkSync(dirname, path.join(bin, 'dirname'));
  const root = checkout(env);
  const r = spawnSync('/bin/sh', [path.join(here, 'session-start.sh')], { cwd: root, input: JSON.stringify(start(root)), encoding: 'utf8', env: { ...env, PATH: bin } });
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
  assert.equal(localHooksPath(env, root), null);
});

test('a variable pointing git at another repository: nothing written anywhere, with a warning', () => {
  for (const name of REDIRECTING) {
    const env = environment(PERSON_GLOBAL);
    const root = checkout(env);
    const other = checkout(env);
    const value = {
      GIT_DIR: path.join(other, '.git'),
      GIT_COMMON_DIR: path.join(other, '.git'),
      GIT_WORK_TREE: other,
      GIT_CONFIG: path.join(other, '.git', 'config'),
      GIT_INDEX_FILE: path.join(other, '.git', 'index'),
      GIT_OBJECT_DIRECTORY: path.join(other, '.git', 'objects'),
    }[name];
    assert.ok(value, `a test value for ${name}`);
    const configs = () => [root, other].map((dir) => fs.readFileSync(path.join(dir, '.git', 'config'), 'utf8'));
    const before = configs();
    const { context, message } = output(run(start(root), { ...env, [name]: value }));
    assert.deepEqual(configs(), before, `${name}: both configs unchanged`);
    assert.match(context, new RegExp(name));
    assert.match(message, new RegExp(name));
  }
});

/**
 * A `git` on PATH: one Node process that waits `wait` seconds before each
 * call, then runs the real git, and logs each call's arguments to `log`.
 * `write` changes the hook's one write, `config --local core.hooksPath
 * .githooks`:
 * - `{ lock: true }`: takes `.git/config.lock` and hangs, removing the lock
 *   on SIGTERM as git does (and leaving it on SIGKILL, as git must);
 * - `{ after: s }`: runs the real write, then hangs for `s` seconds.
 */
function fakeGit({ wait = 0, write = null } = {}) {
  const bin = tmp('iskillo-start-fake-git-');
  const log = path.join(bin, 'calls.log');
  const real = spawnSync('sh', ['-c', 'command -v git'], { encoding: 'utf8' }).stdout.trim();
  const script = `#!${process.execPath}
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const args = process.argv.slice(2);
fs.appendFileSync(${JSON.stringify(log)}, args.join(' ') + '\\n');
const pause = (s) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, s * 1000);
pause(${wait});
const write = ${JSON.stringify(write)};
const isWrite = args.join(' ').endsWith('config --local core.hooksPath .githooks');
const realGit = () => spawnSync(${JSON.stringify(real)}, args, { stdio: 'inherit' }).status ?? 1;
if (write && isWrite) {
  if (write.lock) {
    const lock = path.join(args[args.indexOf('-C') + 1], '.git', 'config.lock');
    fs.writeFileSync(lock, '', { flag: 'wx' });
    process.on('SIGTERM', () => { fs.rmSync(lock, { force: true }); process.exit(143); });
    setInterval(() => {}, 1000);
  } else {
    const status = realGit();
    setTimeout(() => process.exit(status), write.after * 1000);
  }
} else {
  process.exit(realGit());
}
`;
  fs.writeFileSync(path.join(bin, 'git'), script, { mode: 0o755 });
  return { bin, calls: () => (fs.existsSync(log) ? fs.readFileSync(log, 'utf8').trim().split('\n') : []) };
}

const withGit = (env, fake, extra = {}) => ({ ...env, PATH: `${fake.bin}${path.delimiter}${env.PATH}`, ...extra });
// The hook's design is at most BUDGET_MS of git calls, a call stopped at the
// deadline taking a moment to exit; around that, the test measures `sh`, Node
// and fake-git process starts, slow on some machines (macOS CI). So time
// bounds give START_MS on top of what the design allows, and the tests that
// matter assert which calls ran, not how long they took.
const START_MS = 2500;

const writes = (fake) => fake.calls().filter((c) => c.endsWith('config --local core.hooksPath .githooks'));

test('a git that hangs: each call stops after about 2 s, and the hook quietly gives up', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  const began = Date.now();
  const fake30 = fakeGit({ wait: 30 });
  const r = run(start(root), withGit(env, fake30));
  const took = Date.now() - began;
  assert.equal(r.stdout, '');
  // The first call is stopped at CALL_MS, and the hook stops with it.
  assert.ok(took < CALL_MS + START_MS, `gave up in ${took} ms`);
  assert.equal(fake30.calls().length, 1, 'no call after the one that hung');
  assert.equal(localHooksPath(env, root), null);
});

test('a slow git: the write never starts without time for it and a check after it', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  const began = Date.now();
  // Before the write come five reads: rev-parse --show-toplevel, git var
  // GIT_AUTHOR_IDENT and GIT_COMMITTER_IDENT (the identity check runs
  // first), config --get core.hooksPath and rev-parse --git-path hooks. At
  // 1 s each they take at least 5 s of the 8, leaving less than the
  // 2 * CALL_MS a write and its check need, however fast processes start;
  // each stays under CALL_MS, so none is stopped on a normal machine. git
  // before 2.26 has no --show-scope, so a sixth read (config --get without
  // it) comes before the last one there.
  const fake = fakeGit({ wait: 1 });
  const r = run(start(root), withGit(env, fake));
  const took = Date.now() - began;
  assert.deepEqual(writes(fake), [], 'the write never started');
  const calls = fake.calls();
  assert.ok(calls.length >= 5 && calls.length <= 6, `only the reads ran: ${calls.join('; ')}`);
  assert.match(calls.at(-1), /rev-parse --git-path hooks$/, 'it reached the point where the write is decided');
  assert.ok(took < BUDGET_MS + START_MS, `stopped in ${took} ms`);
  assert.equal(r.stdout, '');
  assert.equal(localHooksPath(env, root), null);
  // The same with a short budget and a fast git.
  const quick = fakeGit();
  assert.equal(run(start(root), withGit(env, quick, { ISKILLO_SESSION_START_BUDGET_MS: '3000' })).stdout, '');
  assert.deepEqual(writes(quick), []);
  assert.ok(quick.calls().length >= 2, 'it read the setting first');
});

test('a write stopped mid-way leaves no config.lock, and says nothing when it did not land', () => {
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  const fake = fakeGit({ write: { lock: true } });
  const began = Date.now();
  const r = run(start(root), withGit(env, fake));
  const took = Date.now() - began;
  assert.equal(writes(fake).length, 1, 'the write started');
  // Fast reads, the write stopped at CALL_MS, one fast check: this test
  // doesn't need the budget's room, and a write given longer than CALL_MS
  // (an overrun of the design) fails here.
  assert.ok(took < 2 * CALL_MS + START_MS, `stopped in ${took} ms`);
  assert.ok(!fs.existsSync(path.join(root, '.git', 'config.lock')), 'no config.lock left behind');
  assert.equal(r.stdout, '');
  assert.equal(localHooksPath(env, root), null);
  // git config writes still work, such as the user.email the warning asks for.
  ok(env, root, 'config', 'user.email', PERSON);
});

test('a write that landed but ran out of time is reported', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  const fake = fakeGit({ write: { after: 30 } });
  const r = run(start(root), withGit(env, fake));
  assert.equal(localHooksPath(env, root), '.githooks');
  assert.ok(!fs.existsSync(path.join(root, '.git', 'config.lock')));
  const { context, message } = output(r);
  assert.match(context, /core\.hooksPath=\.githooks/);
  assert.match(message, /git config --local core\.hooksPath \.githooks/);
});

test('a write that ran out of time keeps the agent-identity warning', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  // The write lands, then hangs past its time.
  const r = run(start(root), withGit(env, fakeGit({ write: { after: 30 } })));
  const { context, message } = output(r);
  assert.match(context, /core\.hooksPath=\.githooks/);
  assert.match(context, /noreply@anthropic\.com/);
  assert.ok(context.indexOf('core.hooksPath=.githooks') < context.indexOf('noreply@anthropic.com'), 'the hooks path first');
  assert.match(message, /noreply@anthropic\.com/);
  // A git too slow for the write still gets the warning out.
  const slow = output(run(start(checkout(env)), withGit(env, fakeGit({ wait: 1 }))));
  assert.match(slow.context, /noreply@anthropic\.com/);
});

test('a blank ISKILLO_SESSION_START_BUDGET_MS counts as unset', () => {
  for (const value of ['', '  ', '\t']) {
    const env = environment(PERSON_GLOBAL, { ISKILLO_SESSION_START_BUDGET_MS: value });
    const root = checkout(env);
    output(run(start(root), env));
    assert.equal(localHooksPath(env, root), '.githooks', `budget ${JSON.stringify(value)}`);
  }
  // Zero is a budget of nothing: no write.
  const env = environment(PERSON_GLOBAL, { ISKILLO_SESSION_START_BUDGET_MS: '0' });
  const root = checkout(env);
  assert.equal(run(start(root), env).stdout, '');
  assert.equal(localHooksPath(env, root), null);
});

test('values in messages show no hidden or direction-changing characters', () => {
  assert.equal(shown('a\u202eb\u200bc\u2066d\u00ade\ufeff\n\u0007f'), 'a?b?c?d?e???f');
  const env = environment(PERSON_GLOBAL);
  const root = checkout(env);
  ok(env, root, 'config', 'core.hooksPath', 'hooks\u202eskoog.');
  const { context, message } = output(run(start(root), env));
  assert.doesNotMatch(context + message, /\u202e/);
  assert.match(context, /hooks\?skoog\./);
});

test('end to end: in a fresh clone, after the hook, pre-commit refuses a commit as noreply@anthropic.com', () => {
  const env = environment(AGENT_GLOBAL);
  const origin = checkout(env);
  const clone = path.join(tmp('iskillo-start-clone-'), 'iskillo');
  ok(env, path.dirname(clone), 'clone', '-q', origin, clone);
  // Before: hooks off, so the agent's commit would go through.
  assert.equal(localHooksPath(env, clone), null);
  const { context } = output(run(start(clone), env));
  assert.match(context, /noreply@anthropic\.com/);
  assert.equal(localHooksPath(env, clone), '.githooks');
  const refused = git(env, clone, 'commit', '--allow-empty', '-m', 'fix: a thing');
  assert.equal(refused.status, 1);
  assert.match(refused.err, /iskillo pre-commit: refused: the author is noreply@anthropic\.com/);
  // As the person, once their address is set, the commit goes through.
  ok(env, clone, 'config', 'user.email', PERSON);
  ok(env, clone, 'commit', '-q', '--allow-empty', '-m', 'fix: a thing');
  assert.equal(run(start(clone, 'resume'), env).stdout, '');
});

test('.claude/settings.json runs it on every SessionStart source', () => {
  const settings = JSON.parse(fs.readFileSync(path.join(here, '..', 'settings.json'), 'utf8'));
  const groups = settings.hooks.SessionStart;
  assert.equal(groups.length, 1);
  // No matcher: startup, resume, clear, compact and fork all run it.
  assert.equal(groups[0].matcher, undefined);
  assert.deepEqual(
    groups[0].hooks.map((h) => [h.type, h.command]),
    [['command', 'sh "$CLAUDE_PROJECT_DIR/.claude/hooks/session-start.sh"']],
  );
});

// Batch 8, where #121 meets #109: ship-ticket runs the stop check by hand
// before committing (step 6) and expects exit 0 on a clean worktree, and both
// ship skills keep `git -c core.hooksPath=.githooks` as "redundant once the
// SessionStart hook has set it, and harmless".
test('batch 8: after the hook, the stop check finds nothing, and the skills\' per-command setting runs the same hooks', () => {
  const env = environment(AGENT_GLOBAL);
  const root = checkout(env);
  const wt = path.join(tmp('iskillo-start-wt-'), '1-x');
  ok(env, root, 'worktree', 'add', '-q', '-b', 'ticket/1-x', wt);
  // A session started in the main checkout, as the maintainer's are.
  const { context } = output(run(start(root), env));
  assert.match(context, /noreply@anthropic\.com/);
  assert.equal(localHooksPath(env, root), '.githooks');
  // The hook wrote only git's config: neither checkout has anything to show.
  for (const dir of [root, wt]) {
    assert.equal(ok(env, dir, 'status', '--porcelain', '--untracked-files=all'), '', `${dir} is clean`);
    const stop = spawnSync('sh', [path.join(here, 'check-before-stop.sh')], { input: JSON.stringify({ cwd: dir }), encoding: 'utf8', env });
    assert.equal(stop.status, 0, `the stop check passes in ${dir}: ${stop.stdout}${stop.stderr}`);
    assert.equal(stop.stdout.trim(), `iskillo check-before-stop: nothing to fix in ${dir}.`);
  }
  // In the worktree, with or without the skills' `-c`, its own pre-commit runs.
  for (const extra of [[], ['-c', 'core.hooksPath=.githooks']]) {
    const refused = git(env, wt, ...extra, 'commit', '--allow-empty', '-m', 'fix: a thing');
    assert.equal(refused.status, 1, `refused with ${extra.join(' ') || 'no -c'}`);
    assert.match(refused.err, /iskillo pre-commit: refused: the author is noreply@anthropic\.com/);
  }
});
