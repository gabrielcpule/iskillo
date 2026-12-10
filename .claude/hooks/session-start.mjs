// The SessionStart hook (#121): turns on the iskillo git hooks in the
// session's checkout and warns when git would commit as an AI agent.
//
// Git doesn't take `core.hooksPath` from a clone, so a fresh clone (and every
// new cloud session) starts with the git hooks in `.githooks/` off, and cloud
// containers have `user.email noreply@anthropic.com` in their global config.
// This hook, in the iskillo checkout holding the hook input's `cwd`:
//
// - sets `core.hooksPath .githooks` with `git config --local` when no config
//   sets it (in a worktree that is the repository's shared `.git/config`; the
//   relative path is taken from the top of whichever worktree git runs in),
//   unless git's hooks folder holds hooks of the person's own, which it would
//   stop running;
// - leaves any other value alone, telling Claude and the person;
// - when the author or committer git would use is an AI agent's address (the
//   guard's list, which rules.test.mjs keeps equal to .githooks/rules.sh),
//   tells Claude to set the person's GitHub noreply address before
//   committing. It never writes or guesses an address.
//
// Silent when there is nothing to do. It always exits 0 (SessionStart can't
// block a session anyway), runs only git, never reaches the network, and
// writes nothing but that one local setting. Details in README.md.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { AGENT_ADDRESSES, AGENT_ADDRESS_SUFFIX } from './guard.mjs';
import { readInput } from './lib/hook.mjs';

const HOOKS = '.githooks';
const GIT_TIMEOUT_MS = 5000;

/** True for an AI agent's own address (any case), as pre-commit refuses it. */
export function isAgentAddress(address) {
  const a = String(address).toLowerCase();
  return AGENT_ADDRESSES.includes(a) || a.endsWith(AGENT_ADDRESS_SUFFIX);
}

function runGit(env, dir, args) {
  const r = spawnSync('git', ['-C', dir, ...args], { env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: GIT_TIMEOUT_MS });
  if (r.error) return { status: null, out: '' };
  return { status: r.status, out: (r.stdout ?? '').replace(/\r?\n$/, '') };
}

/** A config value or path for a message: one line, no control characters, bounded. */
function shown(text) {
  const clean = String(text).replace(/[\u0000-\u001f\u007f]/g, '?');
  return clean.length > 200 ? `${clean.slice(0, 200)}…` : clean;
}

function isFile(p) {
  try {
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

/** The top of the iskillo checkout holding `cwd`, or null. */
function checkoutTop(env, cwd) {
  const top = runGit(env, cwd, ['rev-parse', '--show-toplevel']);
  if (top.status !== 0 || !top.out) return null;
  const root = path.resolve(top.out);
  // Only iskillo's own checkouts: pointing another repository's git at its
  // `.githooks` would run that repository's scripts.
  if (!isFile(path.join(root, 'crates', 'iskillo-core', 'Cargo.toml')) || !isFile(path.join(root, HOOKS, 'pre-commit'))) return null;
  return root;
}

function samePath(a, b) {
  const real = (p) => {
    try {
      return fs.realpathSync(p);
    } catch {
      return path.resolve(p);
    }
  };
  return real(a) === real(b);
}

/**
 * core.hooksPath as git reads it in `root`: null when unset, undefined when
 * it can't be read, else `{ value, where }`.
 */
function hooksPath(env, root) {
  const scoped = runGit(env, root, ['config', '--show-scope', '--show-origin', '--get', 'core.hooksPath']);
  if (scoped.status === 1) return null;
  if (scoped.status === 0) {
    const [scope, origin, ...rest] = scoped.out.split('\t');
    return { value: rest.join('\t'), where: `${scope} git config, ${origin}` };
  }
  // git before 2.26 has no --show-scope.
  const plain = runGit(env, root, ['config', '--get', 'core.hooksPath']);
  if (plain.status === 1) return null;
  if (plain.status === 0) return { value: plain.out, where: 'git config' };
  return undefined;
}

/** Hooks of the person's own in git's hooks folder (not git's `.sample` files). */
function ownHooks(env, root) {
  const dir = runGit(env, root, ['rev-parse', '--git-path', 'hooks']);
  if (dir.status !== 0 || !dir.out) return { dir: null, names: [] };
  const abs = path.resolve(root, dir.out);
  let names = [];
  try {
    names = fs
      .readdirSync(abs, { withFileTypes: true })
      .filter((e) => !e.isDirectory() && !e.name.endsWith('.sample'))
      .map((e) => e.name)
      .sort();
  } catch {
    // No hooks folder: nothing to keep.
  }
  return { dir: abs, names };
}

const PER_COMMAND = `\`git -c core.hooksPath=${HOOKS} commit …\` (the same for \`push\`) runs them for one command.`;

function turnOnHooks(env, root, notes) {
  const current = hooksPath(env, root);
  if (current === undefined) return;
  if (current) {
    if (samePath(path.resolve(root, current.value), path.join(root, HOOKS))) return;
    notes.context.push(
      `iskillo session-start: core.hooksPath is \`${shown(current.value)}\` (${shown(current.where)}), not ${HOOKS}, so the iskillo git hooks in ${HOOKS}/ don't run on their own in this checkout. The setting was left as it is. ${PER_COMMAND}`,
    );
    notes.message.push(`the iskillo git hooks (${HOOKS}/) are off in this checkout: core.hooksPath is \`${shown(current.value)}\`, left as it is.`);
    return;
  }
  const own = ownHooks(env, root);
  if (own.names.length) {
    const list = own.names.slice(0, 5).join(', ') + (own.names.length > 5 ? ', …' : '');
    notes.context.push(
      `iskillo session-start: core.hooksPath is unset and ${shown(own.dir)} holds hooks of its own (${shown(list)}), which core.hooksPath=${HOOKS} would stop running. So it was left unset, and the iskillo git hooks in ${HOOKS}/ don't run on their own in this checkout. ${PER_COMMAND}`,
    );
    notes.message.push(`the iskillo git hooks (${HOOKS}/) are off in this checkout: setting core.hooksPath would stop your own hooks in .git/hooks (${shown(list)}).`);
    return;
  }
  const set = runGit(env, root, ['config', '--local', 'core.hooksPath', HOOKS]);
  if (set.status !== 0) {
    notes.context.push(`iskillo session-start: core.hooksPath is unset and \`git config --local core.hooksPath ${HOOKS}\` failed, so the iskillo git hooks don't run on their own in this checkout. ${PER_COMMAND}`);
    return;
  }
  notes.context.push(
    `iskillo session-start: this repository's git config had no core.hooksPath; it now has core.hooksPath=${HOOKS} (local config), so git runs the iskillo git hooks (${HOOKS}/: pre-commit, commit-msg, pre-push) in this checkout and its other worktrees.`,
  );
}

/** The address in a "Name <address> 1700000000 +0000" ident, in lower case. */
function identAddress(env, root, variable) {
  const r = runGit(env, root, ['var', variable]);
  if (r.status !== 0) return null;
  const m = /<([^>]*)>/.exec(r.out);
  return m ? m[1].toLowerCase() : null;
}

function warnAboutIdentity(env, root, notes) {
  const found = [];
  for (const [who, ident, variable] of [
    ['author', 'GIT_AUTHOR_IDENT', 'GIT_AUTHOR_EMAIL'],
    ['committer', 'GIT_COMMITTER_IDENT', 'GIT_COMMITTER_EMAIL'],
  ]) {
    const address = identAddress(env, root, ident);
    if (!address || !isAgentAddress(address)) continue;
    const fromVariable = String(env[variable] ?? '').toLowerCase() === address;
    found.push({ who, address, variable: fromVariable ? variable : null });
  }
  if (!found.length) return;
  const addresses = [...new Set(found.map((f) => f.address))];
  const roles = found.map((f) => (f.variable ? `the ${f.who}, from ${f.variable} in the environment` : `the ${f.who}`)).join(' and ');
  const variables = found.filter((f) => f.variable).map((f) => f.variable);
  notes.context.push(
    [
      `iskillo session-start: git would commit in this checkout as ${addresses.map(shown).join(' and ')} (${roles}). That is an AI agent's own address (the list is in .githooks/rules.sh): it belongs only in a Co-Authored-By: trailer, AGENTS.md ("Commits") forbids it as author or committer, and the iskillo pre-commit hook refuses it.`,
      `Before committing, the GitHub noreply address (…@users.noreply.github.com) of the person you work for goes in this checkout's config with \`git config user.email <their address>\`${variables.length ? `, and ${variables.join(' and ')} is unset` : ''}. The address is never guessed: if it isn't known, ask the person for it.`,
    ].join(' '),
  );
  notes.message.push(`git in this checkout would commit as ${addresses.map(shown).join(' and ')}, an AI agent's address. Set your GitHub noreply address with \`git config user.email\` before an agent commits here.`);
}

/**
 * Runs the hook for one SessionStart input.
 * @returns {string} what to print on stdout ('' when there was nothing to do)
 */
export function sessionStart(event, env = process.env) {
  const cwd = typeof event?.cwd === 'string' && event.cwd ? event.cwd : process.cwd();
  if (!fs.existsSync(cwd)) return '';
  const root = checkoutTop(env, cwd);
  if (!root) return '';
  const notes = { context: [], message: [] };
  turnOnHooks(env, root, notes);
  warnAboutIdentity(env, root, notes);
  if (!notes.context.length) return '';
  const out = { hookSpecificOutput: { hookEventName: 'SessionStart', additionalContext: notes.context.join('\n\n') } };
  if (notes.message.length) out.systemMessage = `iskillo: ${notes.message.join(' ')}`;
  return JSON.stringify(out);
}

async function main() {
  try {
    const event = await readInput();
    const out = sessionStart(event ?? {});
    if (out) process.stdout.write(`${out}\n`);
  } catch {
    // Fail open: a session never waits on, or fails because of, this hook.
  }
  process.exit(0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
