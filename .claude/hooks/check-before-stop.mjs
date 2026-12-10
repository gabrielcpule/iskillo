// Check before an agent stops: a Claude Code Stop and SubagentStop hook (#110).
//
// Looks only at what changed in the working tree of the checkout the agent
// is in (the hook input's `cwd`), and runs only fast checks:
//
// - changed .rs files: `rustfmt --edition 2024 --check` (the workspace's
//   edition; there is no rustfmt.toml, so this matches `cargo fmt --check`);
// - anything changed under app/ui/src or app/ui/tests: `pnpm typecheck`;
// - core or Tauri command sources changed and no UI fixture did: a reminder
//   to regenerate the fixtures if the commands' output may have changed.
//
// Findings keep the agent working: it prints {"decision":"block","reason":…}
// and exits 0, which Claude Code documents for Stop and SubagentStop (an
// exit 2 whose stderr mentions a missing file can be taken for a missing
// script). When `stop_hook_active` is true it lets the stop through at once,
// so it blocks at most once in a row and can't loop. No build, clippy or
// test run: CI covers those.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { firstTime, iskilloRoot, readInput } from './lib/hook.mjs';

const MAX_OUTPUT = 4000;

/**
 * @param {any} event the hook input
 * @returns {{ findings: string[], warnings: string[] }}
 */
export function checkBeforeStop(event) {
  const findings = [];
  const warnings = [];
  if (event?.stop_hook_active === true) return { findings, warnings };
  const cwd = typeof event?.cwd === 'string' ? event.cwd : process.cwd();
  const top = git(cwd, ['rev-parse', '--show-toplevel']);
  if (!top) return { findings, warnings };
  const root = path.resolve(top.trim());
  if (iskilloRoot(root) !== root) return { findings, warnings };
  const status = git(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all']);
  if (status === null) return { findings, warnings };
  const changed = changedPaths(status);
  if (!changed.length) return { findings, warnings };

  const rust = changed.filter((p) => p.endsWith('.rs') && isFile(path.join(root, p)));
  if (rust.length) rustCheck(root, rust, event, findings, warnings);

  if (changed.some((p) => p.startsWith('app/ui/src/') || p.startsWith('app/ui/tests/'))) {
    typecheck(root, event, findings, warnings);
  }

  const core = changed.filter((p) => p.startsWith('crates/iskillo-core/src/') || p.startsWith('app/src-tauri/src/'));
  if (core.length && !changed.some((p) => p.startsWith('app/ui/tests/fixtures/'))) {
    findings.push(fixtureReminder(root, core));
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

function rustCheck(root, files, event, findings, warnings) {
  const listed = [];
  const errors = [];
  for (let i = 0; i < files.length; i += 100) {
    const r = spawnSync('rustfmt', ['--edition', '2024', '--check', '-l', ...files.slice(i, i + 100)], { cwd: root, encoding: 'utf8' });
    if (r.error) {
      if (firstTime(event?.session_id, 'no-rustfmt')) {
        warnings.push('rustfmt was not found, so changed .rs files were not checked. Install it with `rustup component add rustfmt`.');
      }
      return;
    }
    for (const line of r.stdout.split(/\r?\n/)) if (line.trim()) listed.push(relative(root, line.trim()));
    if (r.status !== 0 && !r.stdout.trim() && r.stderr.trim()) errors.push(r.stderr.trim());
  }
  if (listed.length) {
    findings.push(`Rust files not formatted (rustfmt --edition 2024 --check): ${[...new Set(listed)].join(', ')}. Run \`cargo fmt --all\`.`);
  }
  if (errors.length) {
    findings.push(`rustfmt could not parse a changed .rs file:\n${clip(errors.join('\n'))}`);
  }
}

function typecheck(root, event, findings, warnings) {
  const ui = path.join(root, 'app', 'ui');
  if (!fs.existsSync(path.join(ui, 'node_modules'))) {
    if (firstTime(event?.session_id, 'no-node-modules')) {
      warnings.push('app/ui changed but app/ui/node_modules is missing, so `pnpm typecheck` was skipped. Run `pnpm install --frozen-lockfile` in app/ui to turn it on.');
    }
    return;
  }
  const r = spawnSync('pnpm', ['typecheck'], { cwd: ui, encoding: 'utf8', shell: process.platform === 'win32' });
  if (r.error) {
    if (firstTime(event?.session_id, 'no-pnpm')) warnings.push('pnpm was not found, so `pnpm typecheck` was skipped.');
    return;
  }
  if (r.status !== 0) {
    findings.push(`\`pnpm typecheck\` in app/ui failed:\n${clip(`${r.stdout}\n${r.stderr}`.trim(), true)}`);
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
  return `Fixture reminder: ${shown} changed and nothing under app/ui/tests/fixtures did. If the commands' output may have changed, regenerate the UI fixtures (AGENTS.md):\n${commands}\nIf it can't have, carry on; this reminder doesn't come back on the next stop.`;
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
  const { findings, warnings } = checkBeforeStop(event);
  const out = {};
  if (findings.length) {
    out.decision = 'block';
    out.reason = `iskillo check-before-stop found ${findings.length === 1 ? 'one thing' : `${findings.length} things`} to look at before stopping:\n\n${findings.map((f) => `- ${f}`).join('\n\n')}`;
  }
  if (warnings.length) out.systemMessage = `iskillo check-before-stop: ${warnings.join(' ')}`;
  if (Object.keys(out).length) process.stdout.write(`${JSON.stringify(out)}\n`);
  process.exit(0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
