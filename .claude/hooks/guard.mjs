// The agent guard: a Claude Code PreToolUse hook on Bash (#106).
//
// Reads the hook's JSON from stdin, splits `tool_input.command` into simple
// commands (lib/shell.mjs) and refuses, by exiting 2 with one line on stderr,
// the commands this repository says never to run. Anything else exits 0 and
// the normal permission flow applies. The rules and their exact limits are in
// README.md beside this file; guard.test.mjs holds a case for each.
//
// It only sees the command text. `bash -c '…'`, `eval`, a script file, a
// variable used as the program name or `git commit -F <file>` get past it:
// it catches honest mistakes, and the git hooks (#107) are the backstop for
// commits and pushes.

import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { parse, ShellSyntaxError } from './lib/shell.mjs';

export const OPT_IN = 'ISKILLO_COORDINATOR';
const HARNESS_PROGRAMS = new Set(['claude', 'codex', 'opencode']);
const HARNESS_PACKAGES = new Set(['@anthropic-ai/claude-code', '@openai/codex', 'opencode-ai']);
const ISKILLO_WRITES = new Set(['off', 'on', 'undo', 'uninstall', 'pin', 'unpin', 'make-available', 'install', 'clear-history']);
export const PROTECTED_WITH_OPT_IN = [/^integration\//, /^batch\//, /^verify\//];

// The same rules as the git hooks' .githooks/rules.sh (#107), so an agent
// hears the refusal before git does. rules.test.mjs fails when one side
// changes alone.
//
// A session link, for one line of a message: a Claude-Session trailer at a
// line's start, or a claude.ai/code/session_<id> link anywhere. Prose about
// the rule ("no `Claude-Session:` line", "the claude.ai/code/session link")
// matches neither, as in the git hooks.
export const SESSION_TRAILER = /^[ \t]*claude-session[ \t]*:/i;
export const SESSION_LINK = /claude[.]ai\/code\/session_/i;
// An AI agent's own address, which belongs in a Co-Authored-By trailer and
// never as a commit's author or committer (sources in .githooks/rules.sh).
export const AGENT_ADDRESSES = ['noreply@anthropic.com', 'noreply@openai.com', 'cursoragent@cursor.com', '198982749+copilot@users.noreply.github.com'];
export const AGENT_ADDRESS_SUFFIX = '[bot]@users.noreply.github.com';
const IDENTITY_VARIABLES = ['GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_EMAIL', 'EMAIL'];
const IDENTITY_CONFIG = ['user.email', 'author.email', 'committer.email'];
// `git config` options that take the next word as their value.
const CONFIG_VALUE = ['-f', '--file', '--blob', '--type', '--default', '--comment', '--value', '--url'];

/**
 * Decides on one Bash command line.
 * @param {string} command the Bash tool's `command`
 * @param {{ cwd?: string, env?: Record<string, string | undefined>, git?: (dir: string, args: string[]) => string | null }} [context]
 * @returns {string | null} the refusal reason, or null to allow
 */
export function check(command, context = {}) {
  const env = context.env ?? process.env;
  const git = context.git ?? runGit;
  let commands;
  try {
    commands = parse(command);
  } catch (e) {
    // A shell refuses this text too, so nothing in it runs.
    if (e instanceof ShellSyntaxError) return null;
    throw e;
  }
  // The shell state the guard follows (cd, HOME, the opt-in, and the
  // variables git reads an identity from), per subshell: a change inside
  // ( … ) or $( … ), or in one part of a pipeline, doesn't reach the commands
  // after it. { …; } runs in the current shell. A scope is copied shallowly,
  // so `vars` is replaced, never changed in place.
  const scopes = new Map([
    [
      0,
      {
        cwd: context.cwd ?? process.cwd(),
        home: env.HOME,
        optIn: env[OPT_IN] === '1',
        vars: { ...env },
      },
    ],
  ]);
  for (const cmd of commands) {
    if (!scopes.has(cmd.scope)) scopes.set(cmd.scope, { ...(scopes.get(cmd.parentScope) ?? scopes.get(0)) });
    const shared = scopes.get(cmd.scope);
    const state = cmd.piped || cmd.pipeIn ? { ...shared } : shared;
    const reason = checkCommand(cmd, state, git);
    if (reason) return reason;
  }
  return null;
}

function checkCommand(cmd, state, git) {
  const words = cmd.words;
  let i = 0;
  const assigned = {};
  // Leading assignments and reserved words.
  for (;;) {
    const w = words[i];
    if (!w) break;
    const a = assignment(w);
    if (a) {
      assigned[a.name] = a.value;
      i++;
    } else if (w.plain && ['!', '{', 'if', 'then', 'else', 'elif', 'do', 'while', 'until'].includes(w.value)) {
      i++;
    } else if (w.plain && w.value === 'function') {
      // `function NAME { …; }`: the body's commands follow the name.
      i += 2;
    } else if (w.plain && w.value === 'coproc') {
      // `coproc CMD` or `coproc NAME { …; }`.
      i += words[i + 2]?.plain && words[i + 2].value === '{' ? 2 : 1;
    } else {
      break;
    }
  }
  if (i >= words.length) {
    // A bare assignment changes the shell's own variables. HOME is already
    // exported, so a new value reaches later commands; the opt-in needs export.
    if ('HOME' in assigned) state.home = assigned.HOME;
    state.vars = { ...state.vars, ...assigned };
    return null;
  }

  const inv = unwrap(words, i, assigned);
  if (!inv) return null;
  const { program, args } = inv;
  const name = programName(program);
  // Every assignment on the line, as the rules other than iskillo's read them.
  const all = { ...inv.before, ...assigned };
  const env = {
    home: 'HOME' in all ? all.HOME : state.home,
    optIn: state.optIn || all[OPT_IN] === '1',
    vars: { ...state.vars, ...all },
  };
  // What an iskillo command really gets: after `env -i`, only what follows.
  const iskilloEnv = inv.cleared ? { home: assigned.HOME, vars: { ...assigned } } : env;

  if (inv.packageName && HARNESS_PACKAGES.has(inv.packageName)) return harnessReason(inv.packageName);
  if (HARNESS_PROGRAMS.has(name)) return harnessReason(name);

  switch (name) {
    case 'cd':
      if (!program.dynamic) changeDirectory(state, args);
      return null;
    case 'export':
      for (const w of args) {
        const a = assignment(w);
        if (!a) continue;
        if (a.name === 'HOME') state.home = a.value;
        if (a.name === OPT_IN) state.optIn = a.value === '1';
        state.vars = { ...state.vars, [a.name]: a.value };
      }
      return null;
    case 'unset':
      for (const w of args) {
        if (w.value === OPT_IN) state.optIn = false;
        state.vars = { ...state.vars, [w.value]: undefined };
      }
      return null;
    case 'git':
      return checkGit(args, [...cmd.data, ...pipedText(cmd)], state, env, git);
    case 'iskillo':
      return checkIskillo(args.map((w) => w.value), iskilloEnv, 'iskillo');
    case 'cargo':
      return checkCargo(args.map((w) => w.value), iskilloEnv);
    default:
      return null;
  }
}

/** The words and data of the commands piped into `cmd` (for git commit -F -). */
function pipedText(cmd) {
  const out = [];
  for (let up = cmd.pipeIn, n = 0; up && n < 32; up = up.pipeIn, n++) {
    out.push(...up.words.map((w) => w.value), ...up.data);
  }
  return out;
}

function harnessReason(what) {
  return `iskillo guard: refused to run ${what}. Never run Claude Code, Codex or OpenCode here, not even --version; read their source as text or through gh api (AGENTS.md, docs/agents/implementer-brief.md "Safety").`;
}

// --- programs and wrappers -------------------------------------------------

function assignment(w) {
  const m = /^([A-Za-z_][A-Za-z0-9_]*)=/.exec(w.value);
  if (!m) return null;
  return { name: m[1], value: w.value.slice(m[0].length) };
}

function programName(w) {
  if (w.dynamic) return '';
  const base = w.value.split(/[\\/]/).pop() ?? '';
  return base.replace(/\.(exe|cmd|bat)$/i, '').toLowerCase();
}

/**
 * Skips wrappers that run their arguments as a command (env, sudo, timeout,
 * npx, …) and returns the program actually run, or null when the command
 * only looks a program up (command -v).
 */
function unwrap(words, i, assigned) {
  let packageName = null;
  let cleared = false;
  const before = {};
  for (let guard = 0; guard < 16 && i < words.length; guard++) {
    const w = words[i];
    if (w.plain && (w.value === '{' || w.value === '!')) {
      // A group or negation after a wrapper: `time { claude; }`.
      i++;
      continue;
    }
    const name = programName(w);
    const next = () => words.slice(i + 1);
    let rest;
    switch (name) {
      case 'env': {
        const options = next();
        rest = skipOptions(options, { value: ENV_VALUE });
        if (rest[0]?.value === '-') rest = rest.slice(1);
        if (clearsEnvironment(options.slice(0, options.length - rest.length))) {
          // `env -i`: the command sees only the assignments that follow. The
          // ones before still count for the other rules (`before`).
          Object.assign(before, assigned);
          for (const name of Object.keys(assigned)) delete assigned[name];
          cleared = true;
        }
        while (rest.length && assignment(rest[0])) {
          const a = assignment(rest[0]);
          assigned[a.name] = a.value;
          rest = rest.slice(1);
        }
        break;
      }
      case 'sudo':
      case 'doas':
        rest = skipOptions(next(), { value: ['-u', '-g', '-C', '-D', '-h', '-p', '-r', '-t', '-U', '-T'] });
        while (rest.length && assignment(rest[0])) {
          const a = assignment(rest[0]);
          assigned[a.name] = a.value;
          rest = rest.slice(1);
        }
        break;
      case 'command':
      case 'builtin':
        if (words[i + 1] && /^-[vV]+$/.test(words[i + 1].value)) return null;
        rest = skipOptions(next(), {});
        break;
      case 'exec':
        rest = skipOptions(next(), { value: ['-a'] });
        break;
      case 'nohup':
      case 'noglob':
      case 'setsid':
        rest = skipOptions(next(), {});
        break;
      case 'time':
        rest = skipOptions(next(), { value: ['-f', '--format', '-o', '--output'] });
        break;
      case 'nice':
        rest = skipOptions(next(), { value: ['-n', '--adjustment'] });
        break;
      case 'ionice':
        rest = skipOptions(next(), { value: ['-c', '-n', '-p', '-P', '-u'] });
        break;
      case 'stdbuf':
        rest = skipOptions(next(), { value: ['-i', '-o', '-e'] });
        break;
      case 'timeout':
        rest = skipOptions(next(), { value: ['-k', '--kill-after', '-s', '--signal'] }).slice(1);
        break;
      case 'watch':
        rest = skipOptions(next(), { value: ['-n', '--interval', '-d', '-q'] });
        break;
      case 'xargs':
        rest = skipOptions(next(), { value: ['-a', '-d', '-E', '-I', '-i', '-L', '-l', '-n', '-P', '-s', '--arg-file', '--delimiter', '--max-args', '--max-procs', '--max-lines', '--max-chars', '--replace'] });
        break;
      case 'npx':
      case 'pnpx':
      case 'bunx': {
        const opts = skipOptions(next(), { value: ['-p', '--package', '-c', '--call'], collect: true });
        for (const p of opts.collected) packageName ??= pkg(p);
        rest = opts;
        if (rest.length) packageName ??= pkg(rest[0].value);
        break;
      }
      case 'pnpm':
      case 'npm':
      case 'yarn':
      case 'bun': {
        const r = skipOptions(next(), { value: ['-C', '--dir', '--filter', '-F', '--prefix', '-w', '--workspace'] });
        const sub = r[0]?.value;
        if (!['exec', 'dlx', 'x'].includes(sub ?? '')) return { program: w, args: next(), packageName, cleared, before };
        const opts = skipOptions(r.slice(1), { value: ['-p', '--package', '-c', '--call'], collect: true });
        for (const p of opts.collected) packageName ??= pkg(p);
        rest = opts;
        if (rest.length) packageName ??= pkg(rest[0].value);
        break;
      }
      default:
        return { program: w, args: next(), packageName, cleared, before };
    }
    if (!rest.length) return packageName ? { program: { value: '', dynamic: true }, args: [], packageName, cleared, before } : null;
    i = words.length - rest.length;
  }
  return null;
}

/** Whether `env`'s options (and a bare `-`) start from an empty environment. */
function clearsEnvironment(options) {
  for (let j = 0; j < options.length; j++) {
    const v = options[j].value;
    if (v === '-' || v === '--ignore-environment') return true;
    if (ENV_VALUE.includes(v)) {
      j++; // its value isn't an option
    } else if (/^-[^-]/.test(v)) {
      // Short options run together until one that takes a value: -vi, -iu X.
      for (const c of v.slice(1)) {
        if (c === 'i') return true;
        if ('uCS'.includes(c)) break;
      }
    }
  }
  return false;
}

const ENV_VALUE = ['-u', '--unset', '-C', '--chdir', '-S', '--split-string'];

/**
 * Skips leading options. `value` lists options that take the next word as
 * their value (unless written --opt=value or -ovalue). Stops at `--`
 * (consumed) or at the first word that isn't an option.
 */
function skipOptions(words, { value = [], collect = false }) {
  let j = 0;
  const collected = [];
  while (j < words.length) {
    const v = words[j].value;
    if (v === '--') {
      j++;
      break;
    }
    if (!v.startsWith('-') || v === '-') break;
    if (value.includes(v)) {
      if (collect && words[j + 1]) collected.push(words[j + 1].value);
      j += 2;
      continue;
    }
    const eq = v.indexOf('=');
    if (collect && eq > 0 && value.includes(v.slice(0, eq))) collected.push(v.slice(eq + 1));
    j++;
  }
  const rest = words.slice(j);
  rest.collected = collected;
  return rest;
}

/** An npm package spec without its version: @scope/name@1 -> @scope/name. */
function pkg(spec) {
  if (spec.startsWith('@')) {
    const at = spec.indexOf('@', 1);
    return (at === -1 ? spec : spec.slice(0, at)).toLowerCase();
  }
  const at = spec.indexOf('@');
  return (at === -1 ? spec : spec.slice(0, at)).toLowerCase();
}

function changeDirectory(state, args) {
  const target = args.find((w) => !w.value.startsWith('-') || w.value === '-');
  if (!target) {
    if (state.home) state.cwd = state.home;
    return;
  }
  if (target.dynamic || target.value === '-') return;
  state.cwd = resolveDir(state, target.value);
}

function resolveDir(state, p) {
  if (p === '~' || p.startsWith('~/')) p = (state.home ?? '~') + p.slice(1);
  return path.resolve(state.cwd, p);
}

// --- iskillo ---------------------------------------------------------------

function checkIskillo(args, env, shown) {
  const sub = args.find((a) => !a.startsWith('-'));
  if (args.some((a) => a === '--help' || a === '-h' || a === '--version' || a === '-V')) return null;
  if (!sub || !ISKILLO_WRITES.has(sub)) return null;
  if (args.some((a) => a === '--dry-run' || a.startsWith('--dry-run='))) return null;
  if (!isThrowawayHome(env.home)) {
    return `iskillo guard: refused \`${shown} ${sub}\` against your real home. Add --dry-run, or point it at a throwaway home: env -i HOME=/tmp/<fake-home> … (AGENTS.md).`;
  }
  // These move Codex's and OpenCode's folders and iskillo's data out of HOME
  // (#84, #46), so each must be unset, empty or throwaway too.
  const moved = MOVED_BY.find((name) => env.vars[name] && !isThrowawayHome(env.vars[name]));
  if (moved) {
    return `iskillo guard: refused \`${shown} ${sub}\`: ${moved} names a real folder, so it would write there. Start from an empty environment: env -i HOME=/tmp/<fake-home> … (AGENTS.md).`;
  }
  return null;
}

const MOVED_BY = ['CODEX_HOME', 'XDG_CONFIG_HOME', 'XDG_STATE_HOME', 'XDG_DATA_HOME'];

function isThrowawayHome(home) {
  if (!home || home.includes('$')) return false;
  if (!/^(\/private)?\/tmp\/./.test(home)) return false;
  return !home.split('/').includes('..');
}

const CARGO_GLOBAL_VALUE = ['--color', '--config', '-Z', '-C', '--explain'];
const CARGO_RUN_VALUE = [
  '-p', '--package', '--bin', '--example', '-F', '--features', '--target', '--target-dir', '--profile', '-j', '--jobs',
  '--manifest-path', '--color', '--config', '--message-format', '-Z', '--lockfile-path', '--timings',
];

function checkCargo(args, env) {
  let j = 0;
  if (args[j]?.startsWith('+')) j++;
  while (j < args.length && args[j].startsWith('-')) {
    j += CARGO_GLOBAL_VALUE.includes(args[j]) ? 2 : 1;
  }
  if (args[j] !== 'run' && args[j] !== 'r') return null;
  j++;
  let pkgName = null;
  let bin = null;
  let example = false;
  const binArgs = [];
  for (; j < args.length; j++) {
    const a = args[j];
    if (a === '--') {
      binArgs.push(...args.slice(j + 1));
      break;
    }
    const eq = a.startsWith('--') ? a.indexOf('=') : -1;
    const opt = eq > 0 ? a.slice(0, eq) : a;
    const inline = eq > 0 ? a.slice(eq + 1) : null;
    let val = inline;
    if (CARGO_RUN_VALUE.includes(opt) && inline === null) {
      val = args[j + 1];
      j++;
    } else if (/^-p./.test(a)) {
      val = a.slice(2);
    } else if (a.startsWith('-') && !CARGO_RUN_VALUE.includes(opt)) {
      continue;
    } else if (!a.startsWith('-')) {
      binArgs.push(a);
      continue;
    }
    if (opt === '-p' || opt === '--package' || /^-p./.test(a)) pkgName = val;
    if (opt === '--bin') bin = val;
    if (opt === '--example') example = true;
  }
  if (example) return null;
  if (pkgName && pkgName !== 'iskillo-cli') return null;
  if (bin && bin !== 'iskillo') return null;
  return checkIskillo(binArgs, env, 'cargo run -p iskillo-cli --');
}

// --- git -------------------------------------------------------------------

const GIT_GLOBAL_VALUE = ['-C', '-c', '--git-dir', '--work-tree', '--namespace', '--super-prefix', '--config-env', '--exec-path', '--list-cmds', '--attr-source'];

function checkGit(words, data, state, env, git) {
  const args = words.map((w) => w.value);
  let dir = state.cwd;
  let j = 0;
  const configs = [];
  while (j < args.length && args[j].startsWith('-')) {
    const a = args[j];
    if (a === '-C' && args[j + 1] !== undefined) dir = resolveDir(state, args[j + 1]);
    if (a === '-c' && args[j + 1] !== undefined) configs.push({ text: args[j + 1] });
    if (a === '--config-env' && args[j + 1] !== undefined) configs.push({ text: args[j + 1], fromEnv: true });
    if (a.startsWith('--config-env=')) configs.push({ text: a.slice('--config-env='.length), fromEnv: true });
    j += GIT_GLOBAL_VALUE.includes(a) ? 2 : 1;
  }
  const sub = args[j];
  const rest = words.slice(j + 1);
  if (sub === 'push') return checkPush(rest.map((w) => w.value), dir, env, git);
  const identity = checkIdentity(sub, rest.map((w) => w.value), configs, env);
  if (identity) return identity;
  if (sub === 'commit') return checkCommit(rest, data);
  return null;
}

/** Whether an address (or a "Name <address>" ident) is an AI agent's own. */
export function isAgentAddress(text) {
  const m = /<([^>]*)>/.exec(text ?? '');
  const address = (m ? m[1] : text ?? '').trim().toLowerCase();
  return AGENT_ADDRESSES.includes(address) || address.endsWith(AGENT_ADDRESS_SUFFIX);
}

function identityReason(how) {
  return `iskillo guard: refused ${how}: that address is an AI agent's own, and belongs only in a Co-Authored-By: trailer. Commit as the person you work for, with their GitHub noreply address (AGENTS.md "Commits").`;
}

/**
 * Any git command run with an agent's address as the author or committer:
 * GIT_AUTHOR_EMAIL, GIT_COMMITTER_EMAIL or EMAIL; user.email, author.email
 * or committer.email given by `-c`, `--config-env` or GIT_CONFIG_KEY_<n> /
 * GIT_CONFIG_VALUE_<n>; a commit with `--author` (or a prefix of it git
 * accepts) naming one; and `git config` (`set`, `-f <file>`, …) setting one.
 */
function checkIdentity(sub, args, configs, env) {
  const vars = env.vars ?? {};
  for (const name of IDENTITY_VARIABLES) {
    if (isAgentAddress(vars[name])) return identityReason(`git with ${name} set to an agent's address`);
  }
  for (const [name, key] of Object.entries(vars)) {
    const n = /^GIT_CONFIG_KEY_(\d+)$/.exec(name)?.[1];
    if (n !== undefined && IDENTITY_CONFIG.includes(String(key).toLowerCase()) && isAgentAddress(vars[`GIT_CONFIG_VALUE_${n}`])) {
      return identityReason(`git with GIT_CONFIG_KEY_${n}=${String(key).toLowerCase()} and an agent's address`);
    }
  }
  for (const { text, fromEnv } of configs) {
    const eq = text.indexOf('=');
    if (eq <= 0 || !IDENTITY_CONFIG.includes(text.slice(0, eq).toLowerCase())) continue;
    const value = fromEnv ? vars[text.slice(eq + 1)] : text.slice(eq + 1);
    if (isAgentAddress(value)) return identityReason(`git ${fromEnv ? '--config-env' : '-c'} ${text.slice(0, eq)}=<an agent's address>`);
  }
  if (sub === 'commit') {
    for (let k = 0; k < args.length; k++) {
      const a = args[k];
      if (a === '--') break;
      const eq = a.indexOf('=');
      const opt = eq > 0 ? a.slice(0, eq) : a;
      // git takes any unambiguous prefix: --au (git 2.43) up to --author.
      if (opt.length < 4 || !'--author'.startsWith(opt)) continue;
      const author = eq > 0 ? a.slice(eq + 1) : args[k + 1];
      if (isAgentAddress(author)) return identityReason('git commit --author with an agent\'s address');
    }
  }
  if (sub === 'config') {
    // Skip the options that take a value, and `set` (git 2.46+).
    const positional = [];
    for (let k = 0; k < args.length; k++) {
      const a = args[k];
      if (CONFIG_VALUE.includes(a)) k++;
      else if (!a.startsWith('-')) positional.push(a);
    }
    if (positional[0] === 'set') positional.shift();
    const key = positional[0]?.toLowerCase();
    if (IDENTITY_CONFIG.includes(key) && positional.slice(1).some(isAgentAddress)) {
      return identityReason(`git config ${key} with an agent's address`);
    }
  }
  return null;
}

const PUSH_VALUE = ['--push-option', '--repo', '--receive-pack', '--exec'];
const PUSH_FORCE = ['--force', '--force-with-lease', '--force-if-includes'];
const PUSH_EVERY = ['--mirror', '--all', '--branches'];

/**
 * git accepts any unambiguous prefix of a long option (--force-w for
 * --force-with-lease). A long option of three or more characters that is a
 * prefix of one in `names` counts as that option; an ambiguous one makes git
 * refuse the command anyway.
 */
function longOption(opt, names) {
  return opt.length >= 3 ? names.find((n) => n.startsWith(opt)) ?? null : null;
}

function checkPush(args, dir, env, git) {
  const positional = [];
  for (let j = 0; j < args.length; j++) {
    const a = args[j];
    if (a === '--') {
      positional.push(...args.slice(j + 1));
      break;
    }
    if (a.startsWith('--')) {
      const opt = a.split('=')[0];
      const force = longOption(opt, PUSH_FORCE);
      if (force) {
        return `iskillo guard: refused a force push (${opt}). Never force-push; push a new commit instead (AGENTS.md).`;
      }
      const every = longOption(opt, PUSH_EVERY);
      if (every) {
        return `iskillo guard: refused \`git push ${opt}\`: it pushes every branch, main included. Push your one branch by name.`;
      }
      if (!a.includes('=') && longOption(opt, PUSH_VALUE) && opt.length >= 4) j++;
      continue;
    }
    if (a.startsWith('-') && a !== '-') {
      const letters = a.slice(1);
      for (let k = 0; k < letters.length; k++) {
        if (letters[k] === 'f') {
          return 'iskillo guard: refused a force push (-f). Never force-push; push a new commit instead (AGENTS.md).';
        }
        if (letters[k] === 'o') {
          if (k === letters.length - 1) j++;
          break;
        }
      }
      continue;
    }
    positional.push(a);
  }
  const refspecs = positional.slice(1);
  const targets = [];
  for (const spec of refspecs) {
    if (spec === ':') {
      return 'iskillo guard: refused `git push <remote> :`: it pushes every matching branch, main included. Push your one branch by name.';
    }
    if (spec.startsWith('+')) {
      return `iskillo guard: refused a force push (+ refspec ${spec}). Never force-push; push a new commit instead (AGENTS.md).`;
    }
    const colon = spec.indexOf(':');
    const src = colon === -1 ? spec : spec.slice(0, colon);
    let dst = colon === -1 ? spec : spec.slice(colon + 1);
    if (colon !== -1 && dst === '') continue; // "src:" is rare; git picks the destination from config
    if (colon === -1 && spec.startsWith('refs/tags/')) continue;
    // HEAD and @ name the current branch.
    if (dst === 'HEAD' || dst === '@' || (colon === -1 && (src === 'HEAD' || src === '@'))) {
      const cur = currentBranch(dir, git);
      if (!cur) continue;
      dst = cur;
    }
    targets.push(dst);
  }
  if (!refspecs.length) {
    // A bare `git push [remote]` pushes the current branch, to its upstream
    // when push.default is upstream.
    const cur = currentBranch(dir, git);
    if (cur) {
      targets.push(cur);
      const mode = git(dir, ['config', '--get', 'push.default']);
      if (mode === 'upstream' || mode === 'tracking') {
        const merge = git(dir, ['config', '--get', `branch.${cur}.merge`]);
        if (merge) targets.push(merge);
      }
    }
  }
  for (const t of targets) {
    // git expands heads/x to refs/heads/x.
    const branch = t.replace(/^refs\/heads\//, '').replace(/^heads\//, '');
    if (branch === 'main') {
      return 'iskillo guard: refused a push to main. main changes only through a pull request; push your ticket/<n>-<slug> branch (AGENTS.md).';
    }
    if (PROTECTED_WITH_OPT_IN.some((re) => re.test(branch)) && !env.optIn) {
      return `iskillo guard: refused a push to ${branch}. Only the maintainer's coordinator pushes integration/*, batch/* and verify/*; it opts in with ${OPT_IN}=1 before git push. From a ticket session, push ticket/<n>-<slug> (AGENTS.md).`;
    }
  }
  return null;
}

function currentBranch(dir, git) {
  return git(dir, ['symbolic-ref', '--short', '-q', 'HEAD']);
}

/**
 * Whether a text holds a session link, line by line as the git hooks read a
 * message. The guard sees command text, not the message git will keep, so a
 * `\n` or `\r` escape (printf, echo -e) also starts a line.
 */
export function hasSessionLink(text) {
  return text.split(/\r?\n|\r|\\n|\\r/).some((line) => SESSION_TRAILER.test(line) || SESSION_LINK.test(line));
}

function checkCommit(words, data) {
  const values = words.map((w) => w.value);
  const texts = [...values, ...data];
  // `--trailer Claude-Session=x` becomes the line "Claude-Session: x".
  for (let k = 0; k < values.length; k++) {
    const a = values[k];
    const trailer = a === '--trailer' ? values[k + 1] : a.startsWith('--trailer=') ? a.slice('--trailer='.length) : null;
    if (trailer != null) texts.push(trailer.replace(/^([ \t]*claude-session[ \t]*)=/i, '$1:'));
  }
  for (const t of texts) {
    if (hasSessionLink(t)) {
      return 'iskillo guard: refused a commit message with a Claude-Session: trailer or a claude.ai/code/session_ link. Keep the Co-Authored-By: trailer and drop the session link (AGENTS.md "Commits").';
    }
  }
  return null;
}

function runGit(dir, args) {
  try {
    const out = execFileSync('git', ['-C', dir, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 3000 });
    return out.trim() || null;
  } catch {
    return null;
  }
}

// --- the hook --------------------------------------------------------------

async function main() {
  let input = '';
  for await (const chunk of process.stdin) input += chunk;
  let event;
  try {
    event = JSON.parse(input);
  } catch {
    process.stderr.write('iskillo guard: could not read the hook input; allowing.\n');
    process.exit(0);
  }
  const command = event?.tool_input?.command;
  if (typeof command !== 'string') process.exit(0);
  const reason = check(command, { cwd: typeof event.cwd === 'string' ? event.cwd : process.cwd() });
  if (reason) {
    process.stderr.write(reason + '\n');
    process.exit(2);
  }
  process.exit(0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
