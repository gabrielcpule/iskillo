// Where the Claude Code guard (#106) meets the git hooks (#107): both must
// refuse the same session links, the same AI agent addresses, and pushes to
// the same branches with the same coordinator opt-in. The guard refuses at
// the command line, the git hooks when git runs; if one side changes alone,
// an agent hears one rule from the guard and another from git. Run:
// node --test .claude/hooks/rules.test.mjs (CI runs every *.test.mjs here).
//
// Two halves: the guard's patterns and lists against .githooks/rules.sh and
// .githooks/pre-push as text, and the same cases through both, the git hooks
// run with sh in a scratch repository.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { AGENT_ADDRESSES, AGENT_ADDRESS_SUFFIX, OPT_IN, PROTECTED_WITH_OPT_IN, SESSION_LINK, SESSION_TRAILER, check } from './guard.mjs';
import { isAgentAddress } from './session-start.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const hooks = path.join(here, '..', '..', '.githooks');
const rules = fs.readFileSync(path.join(hooks, 'rules.sh'), 'utf8');
const prePush = fs.readFileSync(path.join(hooks, 'pre-push'), 'utf8');

const cleanup = [];
after(() => {
  for (const dir of cleanup) fs.rmSync(dir, { recursive: true, force: true });
});

function shellVariable(name) {
  const m = new RegExp(`^${name}="([^"]*)"$`, 'm').exec(rules);
  assert.ok(m, `rules.sh sets ${name}`);
  return m[1];
}

// --- as text ----------------------------------------------------------------

test('the guard uses rules.sh\'s session trailer and link patterns', () => {
  // rules.sh writes a tab as $tab; the guard's regex as \t. Both match a
  // lower-cased line (the guard with the i flag).
  assert.equal(SESSION_TRAILER.source, shellVariable('SESSION_TRAILER').replaceAll('$tab', '\\t'));
  assert.equal(SESSION_LINK.source.replaceAll('\\/', '/'), shellVariable('SESSION_LINK'));
  assert.ok(SESSION_TRAILER.flags.includes('i') && SESSION_LINK.flags.includes('i'));
  assert.equal(SESSION_LINK.source.replaceAll('\\/', '/'), 'claude[.]ai/code/session_');
});

test('the guard knows exactly rules.sh\'s AI agent addresses', () => {
  const body = /^agent\(\) \{\n([\s\S]*?)\n\}/m.exec(rules);
  assert.ok(body, 'rules.sh defines agent()');
  const arms = [...body[1].matchAll(/^\t(\S+)\) AGENT=/gm)].map((m) => m[1]);
  const exact = arms.filter((a) => !a.includes('*'));
  const suffixes = arms.filter((a) => a.startsWith("*'") && a.endsWith("'")).map((a) => a.slice(2, -1));
  assert.equal(exact.length + suffixes.length, arms.length, `every arm is an address or *'<suffix>': ${arms.join(', ')}`);
  assert.deepEqual([...AGENT_ADDRESSES].sort(), exact.sort());
  assert.deepEqual([AGENT_ADDRESS_SUFFIX], suffixes);
});

test('the guard protects pre-push\'s branches with the same opt-in', () => {
  assert.equal(OPT_IN, 'ISKILLO_COORDINATOR');
  assert.match(prePush, /if \[ "\$\{ISKILLO_COORDINATOR:-\}" != 1 \]; then/);
  const arm = /^\t(refs\/heads\/[^\n]*)\)\n\t\tif \[ "\$\{ISKILLO_COORDINATOR/m.exec(prePush);
  assert.ok(arm, 'pre-push has a case arm for the opt-in branches');
  const prefixes = arm[1].split('|').map((p) => p.trim().replace(/^refs\/heads\//, '').replace(/\*$/, ''));
  assert.deepEqual(prefixes.sort(), PROTECTED_WITH_OPT_IN.map((re) => re.source.replace(/^\^/, '').replaceAll('\\/', '/')).sort());
  assert.match(prePush, /^\trefs\/heads\/main\)\n\t\trefuse /m);
});

// --- the same cases through both -------------------------------------------

function tmp(prefix) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
  cleanup.push(dir);
  return dir;
}

/** A scratch repository and a clean environment for the git hooks. */
function scratch() {
  const repo = tmp('iskillo-rules-');
  const home = tmp('iskillo-rules-home-');
  const env = { ...process.env, HOME: home, GIT_CONFIG_NOSYSTEM: '1' };
  for (const name of [OPT_IN, 'GIT_EDITOR', 'GIT_DIR', 'GIT_WORK_TREE', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'EMAIL']) delete env[name];
  const r = spawnSync('git', ['init', '-q', repo], { env, encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  return { repo, env };
}

function hook(name, args, { repo, env }, extra = {}, input = '') {
  // Forward slashes, which Git for Windows' sh reads as well as any other.
  const script = path.join(hooks, name).replaceAll('\\', '/');
  const r = spawnSync('sh', [script, ...args.map((a) => a.replaceAll('\\', '/'))], { cwd: repo, env: { ...env, ...extra }, input, encoding: 'utf8' });
  assert.ok(r.status === 0 || r.status === 1, `${name} ran (status ${r.status}): ${r.stderr}`);
  return r.status === 0 ? 'allow' : 'deny';
}

const guard = (command, env = {}) => (check(command, { cwd: '/home/user/wt/x', env: { HOME: '/root', ...env }, git: () => null }) ? 'deny' : 'allow');

const MESSAGES = [
  ['fix: a thing', 'allow'],
  ['fix\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>', 'allow'],
  ['fix\n\nClaude-Session: https://claude.ai/code/session_01ABC', 'deny'],
  ['fix\n\n  claude-session : abc', 'deny'],
  ['fix\n\nSee https://claude.ai/code/session_01ABC for how.', 'deny'],
  ['fix\n\nHTTPS://CLAUDE.AI/CODE/SESSION_01ABC', 'deny'],
  ['docs: say commits carry no `Claude-Session:` line', 'allow'],
  ['docs: the hooks refuse a claude.ai/code/session link', 'allow'],
  ['fix: x Claude-Session: y', 'allow'],
];

test('commit messages: the guard and commit-msg agree', () => {
  const s = scratch();
  for (const [message, expected] of MESSAGES) {
    const file = path.join(s.repo, 'MSG');
    fs.writeFileSync(file, `${message}\n`);
    // As git runs it for -m, -F and --no-edit: every line kept.
    const byHook = hook('commit-msg', [file], s, { GIT_EDITOR: ':' });
    const byGuard = guard(`git commit -F - <<'EOF'\n${message}\nEOF`);
    assert.equal(byHook, expected, `commit-msg on ${JSON.stringify(message)}`);
    assert.equal(byGuard, expected, `the guard on ${JSON.stringify(message)}`);
  }
});

const ADDRESSES = [
  ...AGENT_ADDRESSES.map((a) => [a, 'deny']),
  ['NoReply@Anthropic.com', 'deny'],
  ['dependabot[bot]@users.noreply.github.com', 'deny'],
  ['1234+a-person@users.noreply.github.com', 'allow'],
  ['person@quickship.invalid', 'allow'], // a warning from pre-commit, not a refusal
  ['[bot]@users.noreply.github.com', 'deny'],
];

test('authors and committers: the guard and pre-commit agree', () => {
  const s = scratch();
  const person = { GIT_AUTHOR_NAME: 'A Person', GIT_COMMITTER_NAME: 'A Person', GIT_AUTHOR_EMAIL: '1234+a-person@users.noreply.github.com', GIT_COMMITTER_EMAIL: '1234+a-person@users.noreply.github.com' };
  for (const [address, expected] of ADDRESSES) {
    for (const variable of ['GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_EMAIL']) {
      const byHook = hook('pre-commit', [], s, { ...person, [variable]: address });
      const byGuard = guard(`${variable}=${address} git commit -m fix`);
      assert.equal(byHook, expected, `pre-commit with ${variable}=${address}`);
      assert.equal(byGuard, expected, `the guard with ${variable}=${address}`);
    }
    // The SessionStart hook (#121) warns about exactly the identities pre-commit refuses.
    assert.equal(isAgentAddress(address) ? 'deny' : 'allow', expected, `session-start on ${address}`);
  }
});

const BRANCHES = ['main', 'integration/v0.1', 'batch/7', 'verify/batch-7', 'ticket/106-claude-hooks', 'mainline', 'feature/batch/x', 'batch'];

test('pushes: the guard and pre-push refuse the same branches, with the same opt-in', () => {
  const s = scratch();
  const zero = '0'.repeat(40);
  const someone = '1'.repeat(40);
  for (const branch of BRANCHES) {
    for (const optIn of [false, true]) {
      const extra = optIn ? { [OPT_IN]: '1' } : {};
      // A deletion: pre-push decides on the branch alone, with no commits to check.
      const byHook = hook('pre-push', ['origin'], s, extra, `(delete) ${zero} refs/heads/${branch} ${someone}\n`);
      const byGuard = guard(`git push origin --delete ${branch}`, extra);
      const expected = branch === 'main' || (!optIn && /^(integration|batch|verify)\//.test(branch)) ? 'deny' : 'allow';
      assert.equal(byHook, expected, `pre-push deleting ${branch}${optIn ? ' with the opt-in' : ''}`);
      assert.equal(byGuard, expected, `the guard deleting ${branch}${optIn ? ' with the opt-in' : ''}`);
    }
  }
});
