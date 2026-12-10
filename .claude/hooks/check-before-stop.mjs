// Check before an agent stops or hands back its report (#110).
//
// Wired to Stop, SubagentStop and PreToolUse on SubagentHandback. It finds
// the iskillo checkouts the agent worked in and, for what changed in each
// working tree, runs only fast checks:
//
// - changed .rs files: `rustfmt --edition 2024 --check` (the workspace's
//   edition; there is no rustfmt.toml, so this matches `cargo fmt --check`);
// - anything changed under app/ui/src or app/ui/tests: TypeScript's own
//   `tsc --noEmit` from app/ui/node_modules (what `pnpm typecheck` runs, but
//   without pnpm, which can install packages before running a script);
// - core or Tauri command sources changed and no UI fixture did: a reminder,
//   once per set of changed files, to regenerate the fixtures if the
//   commands' output may have changed.
//
// Which checkouts: the hook input's `cwd`, plus those the agent's transcript
// shows it working in. Agents reach a worktree with `cd … &&` or `git -C`,
// which leaves `cwd` at the folder the session started in. The transcript's
// line format isn't documented, so this reads it best-effort: Anthropic API
// `tool_use` blocks anywhere in each JSON line, Edit/Write file paths, and
// for a subagent also `cd <dir>`, `git -C <dir>` and `--manifest-path` in
// its Bash commands.
//
// Findings keep the agent working once:
// - Stop / SubagentStop: {"decision":"block","reason":…} with exit 0 (an
//   exit 2 whose stderr mentions a missing file can be taken for a missing
//   script on these events). With `stop_hook_active` true it lets the stop
//   through without checking.
// - PreToolUse on SubagentHandback: a subagent with that tool delivers its
//   report through it before it stops, so SubagentStop would be too late.
//   The first hand-back with findings is denied with the findings as the
//   reason; Claude Code then tells the subagent its report wasn't delivered.
//   Every later hand-back by that subagent goes through (a subagent denied
//   repeatedly ends without delivering its report), and its SubagentStop is
//   then skipped.
// - Run by hand (input without hook_event_name), it prints the findings and
//   exits 1 when there are any:
//     printf '{"cwd":"/home/user/wt/<ticket>"}' | sh /home/user/wt/<ticket>/.claude/hooks/check-before-stop.sh
//
// No build, clippy or test run: CI covers those.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { firstTime, iskilloRoot, readInput, seen } from './lib/hook.mjs';
import { parse } from './lib/shell.mjs';

const MAX_OUTPUT = 4000;
const MAX_TRANSCRIPT_BYTES = 16 * 1024 * 1024;
const MAX_CHECKOUTS = 12;
const EDIT_TOOLS = new Set(['Edit', 'Write', 'MultiEdit', 'NotebookEdit']);

/**
 * @param {any} event the hook input
 * @returns {{ mode: string, findings: string[], warnings: string[], roots: string[] }}
 */
export function checkBeforeStop(event) {
  const mode = modeOf(event);
  const result = { mode, findings: [], warnings: [], roots: [] };
  if (mode === 'skip') return result;
  const session = event?.session_id;
  if ((mode === 'stop' || mode === 'subagent-stop') && event?.stop_hook_active === true) return result;
  if (mode === 'subagent-stop' && event?.agent_id && seen(session, `handback-${event.agent_id}`)) return result;
  if (mode === 'handback' && !firstTime(session, `handback-${event?.agent_id ?? 'unknown'}`)) return result;

  const cwd = typeof event?.cwd === 'string' ? event.cwd : process.cwd();
  const roots = [];
  const addRoot = (dir) => {
    const root = iskilloRoot(dir);
    if (root && !roots.includes(root) && roots.length < MAX_CHECKOUTS) roots.push(root);
  };
  addRoot(cwd);
  const transcript = transcriptOf(event, mode);
  if (transcript) {
    // The main session's own transcript also holds the folders it only looked
    // at (the coordinator reviews worktrees other agents are still writing),
    // so for Stop only the files it edited count.
    for (const dir of dirsFromTranscript(transcript, { cwd, commands: mode !== 'stop' })) addRoot(dir);
  }
  result.roots = roots;
  const label = roots.length > 1 || (roots[0] && roots[0] !== iskilloRoot(cwd));
  for (const root of roots) {
    const r = checkCheckout(root, session, mode);
    for (const f of r.findings) result.findings.push(label ? `In ${root}: ${f}` : f);
    result.warnings.push(...r.warnings);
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
 * transcript: the folders of the files it edited and, with `commands`, the
 * targets of `cd`, `git -C` and `--manifest-path` in its Bash commands.
 */
export function dirsFromTranscript(file, { cwd, commands }) {
  let text;
  try {
    const st = fs.statSync(file);
    if (!st.isFile()) return [];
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
    return [];
  }
  const dirs = new Set();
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
        if (typeof p === 'string' && path.isAbsolute(p)) dirs.add(path.dirname(p));
      } else if (commands && use.name === 'Bash' && typeof use.input.command === 'string') {
        for (const d of dirsFromCommand(use.input.command, base)) dirs.add(d);
      }
    }
  }
  return [...dirs];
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

/** Folders a Bash command line works in: cd, git -C and --manifest-path targets. */
export function dirsFromCommand(command, cwd) {
  let commands;
  try {
    commands = parse(command);
  } catch {
    return [];
  }
  const out = [];
  let here = cwd;
  const resolve = (p) => path.resolve(here, p);
  for (const cmd of commands) {
    const words = cmd.words;
    let i = 0;
    while (words[i] && /^[A-Za-z_][A-Za-z0-9_]*=/.test(words[i].value)) i++;
    const first = words[i];
    if (!first || first.dynamic) continue;
    if (first.value === 'cd') {
      const target = words.slice(i + 1).find((w) => !w.value.startsWith('-'));
      if (target && !target.dynamic && !target.value.startsWith('~')) {
        here = resolve(target.value);
        out.push(here);
      }
    }
    for (let j = i + 1; j < words.length; j++) {
      const w = words[j];
      const next = words[j + 1];
      if (w.dynamic) continue;
      if (first.value === 'git' && w.value === '-C' && next && !next.dynamic) out.push(resolve(next.value));
      if (w.value === '--manifest-path' && next && !next.dynamic) out.push(path.dirname(resolve(next.value)));
      if (w.value.startsWith('--manifest-path=')) out.push(path.dirname(resolve(w.value.slice('--manifest-path='.length))));
    }
  }
  return out;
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
    findings.push(`rustfmt reported errors on the changed .rs files:\n${clip(errors.join('\n'))}`);
  }
}

function typecheck(root, session, findings, warnings) {
  const ui = path.join(root, 'app', 'ui');
  const modules = path.join(ui, 'node_modules');
  const tsc = path.join(modules, 'typescript', 'bin', 'tsc');
  const install = 'Run `pnpm install --frozen-lockfile` in app/ui to turn it on.';
  if (!fs.existsSync(modules)) {
    if (firstTime(session, 'no-node-modules')) warnings.push(`app/ui changed but app/ui/node_modules is missing, so the typecheck was skipped. ${install}`);
    return;
  }
  if (!isFile(tsc)) {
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
    findings.push(`\`tsc --noEmit\` (what \`pnpm typecheck\` runs) failed in app/ui:\n${clip(`${r.stdout}\n${r.stderr}`.trim(), true)}`);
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

function clip(text, keepEnd = false) {
  if (text.length <= MAX_OUTPUT) return text;
  return keepEnd ? `…\n${text.slice(-MAX_OUTPUT)}` : `${text.slice(0, MAX_OUTPUT)}\n…`;
}

async function main() {
  const event = await readInput();
  if (!event) process.exit(0);
  const { mode, findings, warnings, roots } = checkBeforeStop(event);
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
  if (findings.length) {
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
