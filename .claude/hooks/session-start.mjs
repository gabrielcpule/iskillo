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
// writes nothing but that one local setting. It acts only on an absolute
// `cwd`, changes nothing while a variable such as GIT_DIR points git at
// another repository, and gives up quietly after BUDGET_MS in all, so the
// first prompt never waits long on it. Details in README.md.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { AGENT_ADDRESSES, AGENT_ADDRESS_SUFFIX } from './guard.mjs';
import { readInput } from './lib/hook.mjs';

const HOOKS = '.githooks';
// The whole hook's time, and each git call's at most; past it, it stops.
// The one write starts only with time left for itself and a check after it.
// ISKILLO_SESSION_START_BUDGET_MS can only shorten the budget (for tests).
export const BUDGET_MS = 8000;
export const CALL_MS = 2000;
// Variables that point git at another repository, config file, work tree or
// object store than the checkout holding `cwd` (git(1), "ENVIRONMENT
// VARIABLES"): with any set, `git config --local` could write elsewhere.
export const REDIRECTING = ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_CONFIG', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY'];

class OutOfTime extends Error {}

/** True for an AI agent's own address (any case), as pre-commit refuses it. */
export function isAgentAddress(address) {
  const a = String(address).toLowerCase();
  return AGENT_ADDRESSES.includes(a) || a.endsWith(AGENT_ADDRESS_SUFFIX);
}

/**
 * Runs git within what's left of the hook's time (or `timeout` ms, when
 * given); throws OutOfTime past it. A call that runs too long gets SIGTERM,
 * on which git removes its lock files (`.git/config.lock`); SIGKILL would
 * leave them, and every later `git config` write would then fail.
 */
function runGit(ctx, dir, args, timeout) {
  const left = ctx.deadline - Date.now();
  if (left <= 0) throw new OutOfTime();
  const r = spawnSync('git', ['-C', dir, ...args], { env: ctx.env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: timeout ?? Math.min(CALL_MS, left), killSignal: 'SIGTERM' });
  if (r.error?.code === 'ETIMEDOUT' || (r.status === null && r.signal)) throw new OutOfTime();
  if (r.error) return { status: null, out: '' };
  return { status: r.status, out: (r.stdout ?? '').replace(/\r?\n$/, '') };
}

// Control characters, and the invisible and direction-changing ones that can
// make text read as something else (bidi controls, zero-width characters,
// the soft hyphen, variation selectors, the BOM).
const HIDDEN = /[\u0000-\u001f\u007f-\u009f\u00ad\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u202a-\u202e\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\ufff0-\ufffb]/g;

/** A config value or path for a message: one line, nothing hidden, bounded. */
export function shown(text) {
  const clean = String(text).replace(HIDDEN, '?');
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
function checkoutTop(ctx, cwd) {
  const top = runGit(ctx, cwd, ['rev-parse', '--show-toplevel']);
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
function hooksPath(ctx, root) {
  const scoped = runGit(ctx, root, ['config', '--show-scope', '--show-origin', '--get', 'core.hooksPath']);
  if (scoped.status === 1) return null;
  if (scoped.status === 0) {
    const [scope, origin, ...rest] = scoped.out.split('\t');
    return { value: rest.join('\t'), where: `${scope} git config, ${origin}` };
  }
  // git before 2.26 has no --show-scope.
  const plain = runGit(ctx, root, ['config', '--get', 'core.hooksPath']);
  if (plain.status === 1) return null;
  if (plain.status === 0) return { value: plain.out, where: 'git config' };
  return undefined;
}

/** Hooks of the person's own in git's hooks folder (not git's `.sample` files). */
function ownHooks(ctx, root) {
  const dir = runGit(ctx, root, ['rev-parse', '--git-path', 'hooks']);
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

function turnOnHooks(ctx, root, notes) {
  const current = hooksPath(ctx, root);
  if (current === undefined) return;
  if (current) {
    if (samePath(path.resolve(root, current.value), path.join(root, HOOKS))) return;
    notes.context.push(
      `iskillo session-start: core.hooksPath is \`${shown(current.value)}\` (${shown(current.where)}), not ${HOOKS}, so the iskillo git hooks in ${HOOKS}/ don't run on their own in this checkout. The setting was left as it is. ${PER_COMMAND}`,
    );
    notes.message.push(`the iskillo git hooks (${HOOKS}/) are off in this checkout: core.hooksPath is \`${shown(current.value)}\`, left as it is.`);
    return;
  }
  const own = ownHooks(ctx, root);
  if (own.names.length) {
    const list = own.names.slice(0, 5).join(', ') + (own.names.length > 5 ? ', …' : '');
    notes.context.push(
      `iskillo session-start: core.hooksPath is unset and ${shown(own.dir)} holds hooks of its own (${shown(list)}), which core.hooksPath=${HOOKS} would stop running. So it was left unset, and the iskillo git hooks in ${HOOKS}/ don't run on their own in this checkout. ${PER_COMMAND}`,
    );
    notes.message.push(`the iskillo git hooks (${HOOKS}/) are off in this checkout: setting core.hooksPath would stop your own hooks in .git/hooks (${shown(list)}).`);
    return;
  }
  // The write gets a whole call's time, and a check after it another one.
  if (ctx.deadline - Date.now() < 2 * CALL_MS) throw new OutOfTime();
  let set;
  try {
    set = runGit(ctx, root, ['config', '--local', 'core.hooksPath', HOOKS], CALL_MS);
  } catch (e) {
    if (!(e instanceof OutOfTime)) throw e;
    set = { status: null, timedOut: true };
  }
  // Stopped or failed: it may still have landed, so look before saying anything.
  const landed = set.status === 0 || hooksPath(ctx, root)?.value === HOOKS;
  if (!landed) {
    if (set.timedOut) throw new OutOfTime();
    notes.context.push(`iskillo session-start: core.hooksPath is unset and \`git config --local core.hooksPath ${HOOKS}\` failed, so the iskillo git hooks don't run on their own in this checkout. ${PER_COMMAND}`);
    return;
  }
  notes.context.push(
    `iskillo session-start: this repository's git config had no core.hooksPath; it now has core.hooksPath=${HOOKS} (local config), so git runs the iskillo git hooks (${HOOKS}/: pre-commit, commit-msg, pre-push) in this checkout and its other worktrees.`,
  );
  notes.message.push(`turned on the iskillo git hooks in this clone with \`git config --local core.hooksPath ${HOOKS}\` (\`git config --local --unset core.hooksPath\` turns them off again).`);
  if (set.timedOut) throw new OutOfTime();
}

/** The address in a "Name <address> 1700000000 +0000" ident, in lower case. */
function identAddress(ctx, root, variable) {
  const r = runGit(ctx, root, ['var', variable]);
  if (r.status !== 0) return null;
  const m = /<([^>]*)>/.exec(r.out);
  return m ? m[1].toLowerCase() : null;
}

function warnAboutIdentity(ctx, root, notes) {
  const found = [];
  for (const [who, ident, variable] of [
    ['author', 'GIT_AUTHOR_IDENT', 'GIT_AUTHOR_EMAIL'],
    ['committer', 'GIT_COMMITTER_IDENT', 'GIT_COMMITTER_EMAIL'],
  ]) {
    const address = identAddress(ctx, root, ident);
    if (!address || !isAgentAddress(address)) continue;
    const fromVariable = String(ctx.env[variable] ?? '').toLowerCase() === address;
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
  // Only the folder the input names: never the folder the hook happens to run in.
  const cwd = event?.cwd;
  if (typeof cwd !== 'string' || !cwd || !path.isAbsolute(cwd) || !fs.existsSync(cwd)) return '';
  // Blank counts as unset (Number('') is 0, which would turn the hook off).
  const raw = String(env.ISKILLO_SESSION_START_BUDGET_MS ?? '').trim();
  const asked = raw ? Number(raw) : NaN;
  const budget = Number.isFinite(asked) && asked >= 0 && asked < BUDGET_MS ? asked : BUDGET_MS;
  const ctx = { env, deadline: Date.now() + budget };
  const notes = { context: [], message: [] };
  try {
    // Which checkout `cwd` is in, found as git would without the redirecting variables.
    const plain = Object.fromEntries(Object.entries(env).filter(([name]) => !REDIRECTING.includes(name)));
    const root = checkoutTop({ ...ctx, env: plain }, cwd);
    if (!root) return '';
    const redirecting = REDIRECTING.filter((name) => env[name]);
    if (redirecting.length) {
      const names = redirecting.join(', ');
      const verb = redirecting.length > 1 ? 'are' : 'is';
      notes.context.push(
        `iskillo session-start: ${names} ${verb} set in the session's environment, so git may read and write files of another repository instead of this checkout's. The hook changed nothing, and didn't check core.hooksPath or the commit identity. ${PER_COMMAND}`,
      );
      notes.message.push(`${names} ${verb} set, so the SessionStart hook left git's config alone and didn't turn on the iskillo git hooks.`);
    } else {
      // The identity first: running out of time at the write must not lose
      // the warning. Its note still comes after the hooks path's.
      const identity = { context: [], message: [] };
      try {
        warnAboutIdentity(ctx, root, identity);
        turnOnHooks(ctx, root, notes);
      } finally {
        notes.context.push(...identity.context);
        notes.message.push(...identity.message);
      }
    }
  } catch (e) {
    // Out of time: report only what was already done (a setting written).
    if (!(e instanceof OutOfTime)) throw e;
  }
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
