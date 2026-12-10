// Check before an agent stops or hands back its report (#110).
//
// Wired to Stop, SubagentStop and PreToolUse on SubagentHandback. It finds
// the iskillo checkouts the agent worked in and, for what changed in each
// working tree, runs only fast checks:
//
// - changed .rs files: `rustfmt --edition 2024 --check` (the workspace's
//   edition; there is no rustfmt.toml, so this matches `cargo fmt --check`);
// - anything changed under app/ui/src or app/ui/tests: TypeScript's own
//   `tsc --noEmit` from app/ui/node_modules (@typescript/native/bin/tsc for
//   TypeScript 7, else typescript/bin/tsc), which is what `pnpm typecheck`
//   runs, but without pnpm, which can install packages before a script;
// - core or Tauri command sources changed and no UI fixture did: a reminder,
//   once per set of changed files, to regenerate the fixtures if the
//   commands' output may have changed.
//
// Error output is shown without quoted source (#51): rustfmt's `error:`
// lines cut before any quoted token and its `-->` locations, tsc's
// `file(line,col): error TSnnnn` lines cut before any quote.
//
// Which checkouts: those the agent's transcript (whose path the hook input
// gives) shows it working in. Agents reach a worktree with `cd … &&` or
// `git -C`, which leaves `cwd` at the folder the session started in. The
// transcript's line format isn't documented, so this reads it best-effort:
// Anthropic API `tool_use` blocks anywhere in each JSON line. The main
// session (Stop) counts its `cwd` and the files it edited. A subagent counts
// the files it edited and the folders where it built, tested, formatted or
// committed, never its `cwd` (the coordinator's checkout) on its own.
//
// Findings keep the agent working once:
// - Stop / SubagentStop: {"decision":"block","reason":…} with exit 0 (an
//   exit 2 whose stderr mentions a missing file can be taken for a missing
//   script on these events). With `stop_hook_active` true it lets the stop
//   through without checking.
// - PreToolUse on SubagentHandback: a subagent with that tool delivers its
//   report through it before it stops, so SubagentStop would be too late.
//   A hand-back with findings is denied, with the findings as the reason;
//   Claude Code then tells the subagent its report wasn't delivered. The
//   hand-back after a denied one always goes through (a subagent denied
//   repeatedly ends without delivering its report); when the denial can't be
//   saved, it isn't made: the findings go in a systemMessage. The SubagentStop
//   after a hand-back that went through is skipped. A resumed subagent's
//   next hand-back is checked again.
// - Run by hand (input without hook_event_name), it checks `cwd`, prints the
//   findings and exits 1 when there are any:
//     printf '{"cwd":"/home/user/wt/<ticket>"}' | sh /home/user/wt/<ticket>/.claude/hooks/check-before-stop.sh
//
// No build, clippy or test run: CI covers those.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { firstTime, iskilloRoot, readInput, readState, rustfmtErrors, tscErrors, writeState } from './lib/hook.mjs';
import { parse } from './lib/shell.mjs';

const MAX_TRANSCRIPT_BYTES = 16 * 1024 * 1024;
const MAX_CHECKOUTS = 12;
const EDIT_TOOLS = new Set(['Edit', 'Write', 'MultiEdit', 'NotebookEdit']);

/**
 * @param {any} event the hook input
 * @returns {{ mode: string, findings: string[], warnings: string[], roots: string[] }}
 */
export function checkBeforeStop(event) {
  const mode = modeOf(event);
  const result = { mode, findings: [], warnings: [], roots: [], unsaved: false };
  if (mode === 'skip') return result;
  const session = event?.session_id;
  const handbackKey = `handback-${event?.agent_id ?? 'unknown'}`;
  if ((mode === 'stop' || mode === 'subagent-stop') && event?.stop_hook_active === true) return result;
  if (mode === 'subagent-stop' && event?.agent_id) {
    // A hand-back that went through was checked already; the next round
    // (the subagent resumed) starts fresh.
    if (readState(session, handbackKey) === 'allowed') {
      writeState(session, handbackKey, 'stopped');
      return result;
    }
  }
  if (mode === 'handback' && readState(session, handbackKey) === 'denied') {
    // Never deny twice in a row: a subagent denied every time loses its report.
    writeState(session, handbackKey, 'allowed');
    return result;
  }

  const cwd = typeof event?.cwd === 'string' ? event.cwd : process.cwd();
  const roots = [];
  const addRoot = (dir) => {
    const root = iskilloRoot(dir);
    if (root && !roots.includes(root) && roots.length < MAX_CHECKOUTS) roots.push(root);
  };
  const subagent = mode === 'subagent-stop' || mode === 'handback';
  // A subagent's cwd is the folder the session started in (the coordinator's
  // checkout), so for subagents it counts only through the transcript.
  if (!subagent) addRoot(cwd);
  const transcript = transcriptOf(event, mode);
  if (transcript) {
    const { edited, active } = dirsFromTranscript(transcript, { cwd });
    for (const dir of edited) addRoot(dir);
    // The main session's transcript also holds the folders it only looked at
    // (the coordinator reviews worktrees other agents are still writing), so
    // for Stop only the files it edited count. For a subagent, also where it
    // built, tested or committed.
    if (subagent) for (const dir of active) addRoot(dir);
  }
  result.roots = roots;
  const label = roots.length > 1 || (roots[0] && roots[0] !== iskilloRoot(cwd));
  for (const root of roots) {
    const r = checkCheckout(root, session, mode);
    for (const f of r.findings) result.findings.push(label ? `In ${root}: ${f}` : f);
    result.warnings.push(...r.warnings);
  }
  if (mode === 'handback') {
    if (result.findings.length) {
      // Deny only once the denial is on disk: otherwise the next hand-back
      // couldn't tell, would be denied too, and the report could be lost.
      result.unsaved = !(writeState(session, handbackKey, 'denied') && readState(session, handbackKey) === 'denied');
    } else {
      writeState(session, handbackKey, 'allowed');
    }
  }
  return result;
}

function modeOf(event) {
  switch (event?.hook_event_name) {
    case undefined:
      return 'manual';
    case 'Stop':
      return 'stop';
    case 'SubagentStop':
      return 'subagent-stop';
    case 'PreToolUse':
      return event?.tool_name === 'SubagentHandback' ? 'handback' : 'skip';
    default:
      return 'skip';
  }
}

/**
 * The transcript of the agent that is stopping. SubagentStop gives
 * `agent_transcript_path`. A PreToolUse in a subagent gives the session's
 * `transcript_path` and the `agent_id`; the subagent's own transcript sits
 * beside it as <session>/subagents/agent-<agent_id>.jsonl (the layout of the
 * hooks reference's SubagentStop example), used only when it exists.
 */
function transcriptOf(event, mode) {
  const str = (v) => (typeof v === 'string' && v ? v : null);
  if (mode === 'stop') return str(event?.transcript_path);
  if (mode === 'subagent-stop') return str(event?.agent_transcript_path);
  if (mode === 'handback') {
    const main = str(event?.transcript_path);
    const id = str(event?.agent_id);
    if (!main || !id || !/^[A-Za-z0-9_-]+$/.test(id)) return null;
    const own = path.join(main.replace(/\.jsonl$/, ''), 'subagents', `agent-${id}.jsonl`);
    return fs.existsSync(own) ? own : null;
  }
  return null;
}

/**
 * Folders an agent worked in, from the last MAX_TRANSCRIPT_BYTES of its
 * transcript: `edited`, the folders of the files it edited with Edit, Write,
 * MultiEdit or NotebookEdit; `active`, the folders where its Bash commands
 * built, tested, formatted or committed (after `cd <dir>`, with `git -C`,
 * `--manifest-path`, `pnpm --dir`). Folders it only visited don't count.
 */
export function dirsFromTranscript(file, { cwd }) {
  const edited = new Set();
  const active = new Set();
  let text;
  try {
    const st = fs.statSync(file);
    if (!st.isFile()) return { edited: [], active: [] };
    const fd = fs.openSync(file, 'r');
    try {
      const len = Math.min(st.size, MAX_TRANSCRIPT_BYTES);
      const buf = Buffer.alloc(len);
      fs.readSync(fd, buf, 0, len, st.size - len);
      text = buf.toString('utf8');
      if (len < st.size) text = text.slice(text.indexOf('\n') + 1);
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return { edited: [], active: [] };
  }
  for (const line of text.split('\n')) {
    if (!line.trim()) continue;
    let entry;
    try {
      entry = JSON.parse(line);
    } catch {
      continue;
    }
    const base = typeof entry?.cwd === 'string' && path.isAbsolute(entry.cwd) ? entry.cwd : cwd;
    for (const use of toolUses(entry, 0)) {
      if (EDIT_TOOLS.has(use.name)) {
        const p = use.input.file_path ?? use.input.notebook_path;
        if (typeof p === 'string' && path.isAbsolute(p)) edited.add(path.dirname(p));
      } else if (use.name === 'Bash' && typeof use.input.command === 'string') {
        for (const d of activeDirs(use.input.command, base)) active.add(d);
      }
    }
  }
  return { edited: [...edited], active: [...active] };
}

function* toolUses(node, depth) {
  if (depth > 8 || node === null || typeof node !== 'object') return;
  if (Array.isArray(node)) {
    for (const n of node) yield* toolUses(n, depth + 1);
    return;
  }
  if (node.type === 'tool_use' && typeof node.name === 'string' && node.input && typeof node.input === 'object') {
    yield node;
    return;
  }
  for (const v of Object.values(node)) if (v && typeof v === 'object') yield* toolUses(v, depth + 1);
}

const CARGO_WORK = new Set(['build', 'b', 'test', 't', 'clippy', 'fmt', 'check', 'c', 'run', 'r', 'bench', 'nextest']);
const CARGO_VALUE = ['--manifest-path', '-C', '--config', '--color', '-Z', '--target-dir', '-j', '--jobs', '-p', '--package', '-F', '--features', '--profile', '--target', '--bin', '--test', '--example'];
const GIT_WORK = new Set(['add', 'commit', 'mv', 'rm', 'apply', 'am', 'merge', 'cherry-pick', 'revert', 'restore', 'stash']);
// node, npm and npx aren't counted: agents run them anywhere (npm view, a
// one-off script), so they say nothing about the checkout.
const TOOL_WORK = new Set(['pnpm', 'rustfmt', 'tsc', 'playwright']);
const SHELLS = new Set(['sh', 'bash', 'zsh', 'dash']);

/**
 * Folders where a Bash command line builds, tests, formats or commits:
 * cargo (in `-C` or the folder of `--manifest-path`, if given), pnpm,
 * rustfmt, tsc and playwright (in `pnpm --dir`/`-C`), git's writing
 * subcommands (in `git -C`), and a script under a `scripts/` folder run with
 * sh/bash or by path (in that script's checkout). Each is relative to the
 * folder the last `cd` moved to in the same subshell; a `cd` inside ( … )
 * stays inside it. Leading assignments and env, timeout, time and nice are
 * looked through.
 */
export function activeDirs(command, cwd) {
  let commands;
  try {
    commands = parse(command);
  } catch {
    return [];
  }
  const out = [];
  const where = new Map([[0, cwd]]);
  for (const cmd of commands) {
    if (!where.has(cmd.scope)) where.set(cmd.scope, where.get(cmd.parentScope) ?? cwd);
    const { words, dir: envDir } = unwrapWork(cmd.words);
    const here = envDir ? path.resolve(where.get(cmd.scope), envDir) : where.get(cmd.scope);
    const resolve = (p) => path.resolve(here, p);
    // Each part of a pipeline runs in a subshell of its own.
    const inPipeline = cmd.piped || cmd.pipeIn;
    const first = words[0];
    if (!first || first.dynamic) continue;
    const name = first.value.split(/[\\/]/).pop();
    const rest = words.slice(1);
    if (name === 'cd') {
      const target = rest.find((w) => !w.value.startsWith('-'));
      if (target && !target.dynamic && !target.value.startsWith('~') && !inPipeline) where.set(cmd.scope, resolve(target.value));
    } else if (name === 'cargo') {
      let j = rest[0]?.value.startsWith('+') ? 1 : 0;
      while (j < rest.length && rest[j].value.startsWith('-')) j += CARGO_VALUE.includes(rest[j].value) ? 2 : 1;
      if (rest[j] && CARGO_WORK.has(rest[j].value)) {
        const dir = valueOf(rest, ['-C']);
        const base = dir ? resolve(dir) : here;
        const manifest = valueOf(rest, ['--manifest-path']);
        out.push(manifest ? path.dirname(path.resolve(base, manifest)) : base);
      }
    } else if (name === 'git') {
      let dir = here;
      let j = 0;
      while (j < rest.length && rest[j].value.startsWith('-')) {
        if (rest[j].value === '-C' && rest[j + 1] && !rest[j + 1].dynamic) dir = resolve(rest[j + 1].value);
        j += ['-C', '-c', '--git-dir', '--work-tree'].includes(rest[j].value) ? 2 : 1;
      }
      if (rest[j] && GIT_WORK.has(rest[j].value)) out.push(dir);
    } else if (TOOL_WORK.has(name)) {
      const dir = name === 'pnpm' ? valueOf(rest, ['--dir', '-C']) : null;
      out.push(dir ? resolve(dir) : here);
    } else if (SHELLS.has(name)) {
      const script = rest.find((w) => !w.value.startsWith('-'));
      if (script && !script.dynamic && isScript(script.value)) out.push(path.dirname(resolve(script.value)));
    } else if (first.value.includes('/') && isScript(first.value)) {
      out.push(path.dirname(resolve(first.value)));
    }
  }
  return out;
}

/** A path into a `scripts/` folder (scripts/x.sh, ./scripts/x, /wt/scripts/x). */
function isScript(p) {
  return /(^|[\\/])scripts[\\/][^\\/]+$/.test(p);
}

function valueOf(words, names) {
  for (let j = 0; j < words.length; j++) {
    const w = words[j];
    if (w.dynamic) continue;
    if (names.includes(w.value) && words[j + 1] && !words[j + 1].dynamic) return words[j + 1].value;
    const eq = w.value.indexOf('=');
    if (eq > 0 && names.includes(w.value.slice(0, eq))) return w.value.slice(eq + 1);
  }
  return null;
}

const RESERVED = new Set(['{', '!', 'if', 'then', 'else', 'elif', 'do', 'while', 'until']);

/**
 * The words from the program actually run, past assignments, reserved words
 * ({ runs in the current shell), env (and the folder `env -C` moves to),
 * timeout, time and nice.
 */
function unwrapWork(words) {
  let i = 0;
  let dir = null;
  for (let guard = 0; guard < 16; guard++) {
    while (words[i] && /^[A-Za-z_][A-Za-z0-9_]*=/.test(words[i].value)) i++;
    const w = words[i];
    const v = w?.dynamic ? '' : w?.value;
    if (w?.plain && RESERVED.has(v)) {
      i++;
    } else if (v === 'env') {
      i++;
      while (words[i] && (words[i].value.startsWith('-') || /^[A-Za-z_][A-Za-z0-9_]*=/.test(words[i].value))) {
        const o = words[i].value;
        if ((o === '-C' || o === '--chdir') && words[i + 1] && !words[i + 1].dynamic) dir = words[i + 1].value;
        if (o.startsWith('--chdir=')) dir = o.slice('--chdir='.length);
        i += ['-u', '-C', '-S', '--chdir', '--unset'].includes(o) ? 2 : 1;
      }
    } else if (v === 'timeout') {
      i++;
      while (words[i]?.value.startsWith('-')) i += ['-k', '-s'].includes(words[i].value) ? 2 : 1;
      i++; // the duration
    } else if (v === 'time') {
      i++;
      while (words[i]?.value.startsWith('-')) i++;
    } else if (v === 'nice') {
      i++;
      while (words[i]?.value.startsWith('-')) i += words[i].value === '-n' ? 2 : 1;
    } else {
      break;
    }
  }
  return { words: words.slice(i), dir };
}

/** The checks for one checkout's working tree. */
function checkCheckout(root, session, mode) {
  const findings = [];
  const warnings = [];
  const status = git(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all']);
  if (status === null) return { findings, warnings };
  const changed = changedPaths(status);
  if (!changed.length) return { findings, warnings };

  const rust = changed.filter((p) => p.endsWith('.rs') && isFile(path.join(root, p)));
  if (rust.length) rustCheck(root, rust, session, findings, warnings);

  if (changed.some((p) => p.startsWith('app/ui/src/') || p.startsWith('app/ui/tests/'))) {
    typecheck(root, session, findings, warnings);
  }

  const core = changed.filter((p) => p.startsWith('crates/iskillo-core/src/') || p.startsWith('app/src-tauri/src/')).sort();
  if (core.length && !changed.some((p) => p.startsWith('app/ui/tests/fixtures/'))) {
    // Once per set of changed files, so it doesn't come back every turn.
    const key = `fixtures-${hash(`${root}\0${core.join('\0')}`)}`;
    if (mode === 'manual' || firstTime(session, key)) findings.push(fixtureReminder(root, core));
  }
  return { findings, warnings };
}

/** Paths from `git status --porcelain=v1 -z`, renames as their new path. */
export function changedPaths(status) {
  const fields = status.split('\0');
  const out = [];
  for (let i = 0; i < fields.length; i++) {
    const f = fields[i];
    if (f.length < 4) continue;
    const xy = f.slice(0, 2);
    out.push(f.slice(3));
    // A rename or copy is followed by its original path.
    if (xy.includes('R') || xy.includes('C')) i++;
  }
  return out;
}

function rustCheck(root, files, session, findings, warnings) {
  const listed = [];
  const errors = [];
  for (let i = 0; i < files.length; i += 100) {
    const r = spawnSync('rustfmt', ['--edition', '2024', '--check', '-l', ...files.slice(i, i + 100)], { cwd: root, encoding: 'utf8' });
    if (r.error) {
      if (firstTime(session, 'no-rustfmt')) {
        warnings.push('rustfmt was not found, so changed .rs files were not checked. Install it with `rustup component add rustfmt`.');
      }
      return;
    }
    for (const line of r.stdout.split(/\r?\n/)) if (line.trim()) listed.push(relative(root, line.trim()));
    // A parse error in one file is reported even when others only need formatting.
    if (r.status !== 0 && r.stderr.trim()) errors.push(r.stderr.trim());
  }
  if (listed.length) {
    findings.push(`Rust files not formatted (rustfmt --edition 2024 --check): ${[...new Set(listed)].join(', ')}. Run \`cargo fmt --all\`.`);
  }
  if (errors.length) {
    findings.push(`rustfmt reported errors on the changed .rs files (source lines left out):\n${errors.map((e) => rustfmtErrors(e, root)).join('\n')}`);
  }
}

function typecheck(root, session, findings, warnings) {
  const ui = path.join(root, 'app', 'ui');
  const modules = path.join(ui, 'node_modules');
  // TypeScript 7 is @typescript/native (bin/tsc); before it, typescript/bin/tsc.
  const tsc = [path.join(modules, '@typescript', 'native', 'bin', 'tsc'), path.join(modules, 'typescript', 'bin', 'tsc')].find(isFile);
  const install = 'Run `pnpm install --frozen-lockfile` in app/ui to turn it on.';
  if (!fs.existsSync(modules)) {
    if (firstTime(session, 'no-node-modules')) warnings.push(`app/ui changed but app/ui/node_modules is missing, so the typecheck was skipped. ${install}`);
    return;
  }
  if (!tsc) {
    if (firstTime(session, 'no-typescript')) warnings.push(`app/ui changed but app/ui/node_modules has no TypeScript, so the typecheck was skipped. ${install}`);
    return;
  }
  const lock = mtime(path.join(ui, 'pnpm-lock.yaml'));
  const installed = mtime(path.join(modules, '.modules.yaml'));
  if (lock && installed && lock > installed && firstTime(session, `stale-${hash(root)}`)) {
    warnings.push('app/ui/node_modules looks older than app/ui/pnpm-lock.yaml, so the typecheck may be wrong. Run `pnpm install --frozen-lockfile` in app/ui.');
  }
  const r = spawnSync(process.execPath, [tsc, '--noEmit'], { cwd: ui, encoding: 'utf8' });
  if (r.error) {
    warnings.push('tsc could not be started, so the typecheck was skipped.');
    return;
  }
  if (r.status !== 0) {
    findings.push(`\`tsc --noEmit\` (what \`pnpm typecheck\` runs) failed in app/ui (messages cut before quoted code):\n${tscErrors(`${r.stdout}\n${r.stderr}`)}`);
  }
}

function fixtureReminder(root, core) {
  const testsDir = path.join(root, 'app', 'src-tauri', 'tests');
  let tests = [];
  try {
    tests = fs.readdirSync(testsDir).filter((f) => /^ui_.*fixtures\.rs$/.test(f)).map((f) => f.slice(0, -3)).sort();
  } catch {
    // No tests folder: name the pattern only.
  }
  const shown = core.slice(0, 5).join(', ') + (core.length > 5 ? `, and ${core.length - 5} more` : '');
  const commands = tests.length
    ? tests.map((t) => `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ${t}`).join('\n')
    : 'UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_*';
  return `Fixture reminder: ${shown} changed and nothing under app/ui/tests/fixtures did. If the commands' output may have changed, regenerate the UI fixtures (AGENTS.md):\n${commands}\nIf it can't have, carry on; this reminder comes back only when the set of changed files does.`;
}

function git(dir, args) {
  const r = spawnSync('git', ['-C', dir, ...args], { encoding: 'utf8' });
  return r.status === 0 ? r.stdout : null;
}

function isFile(p) {
  try {
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

function mtime(p) {
  try {
    return fs.statSync(p).mtimeMs;
  } catch {
    return null;
  }
}

function hash(text) {
  return createHash('sha256').update(text).digest('hex').slice(0, 16);
}

function relative(root, p) {
  return path.isAbsolute(p) ? path.relative(root, p).split(path.sep).join('/') : p;
}

async function main() {
  const event = await readInput();
  if (!event) process.exit(0);
  const { mode, findings, warnings, roots, unsaved } = checkBeforeStop(event);
  const summary = () =>
    `iskillo check-before-stop found ${findings.length === 1 ? 'one thing' : `${findings.length} things`} to look at:\n\n${findings.map((f) => `- ${f}`).join('\n\n')}`;
  if (mode === 'manual') {
    if (warnings.length) process.stderr.write(`iskillo check-before-stop: ${warnings.join(' ')}\n`);
    if (findings.length) {
      process.stdout.write(`${summary()}\n`);
      process.exit(1);
    }
    process.stdout.write(`iskillo check-before-stop: nothing to fix in ${roots.join(', ') || 'this folder (not an iskillo checkout)'}.\n`);
    process.exit(0);
  }
  const out = {};
  if (unsaved) {
    warnings.unshift(`found problems but couldn't save its state, so it let the hand-back through. ${summary()}`);
  } else if (findings.length) {
    if (mode === 'handback') {
      out.hookSpecificOutput = {
        hookEventName: 'PreToolUse',
        permissionDecision: 'deny',
        permissionDecisionReason: `${summary()}\n\nFix these, or say in your report why one doesn't apply, then hand back again; the next hand-back goes through.`,
      };
    } else {
      out.decision = 'block';
      out.reason = summary();
    }
  }
  if (warnings.length) out.systemMessage = `iskillo check-before-stop: ${warnings.join(' ')}`;
  if (Object.keys(out).length) process.stdout.write(`${JSON.stringify(out)}\n`);
  process.exit(0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
