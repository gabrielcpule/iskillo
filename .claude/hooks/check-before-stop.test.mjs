// Tests for the Stop / SubagentStop check (#110): sample hook input on stdin,
// checking the exit code and what it prints. Each test builds a small
// iskillo-shaped git repository; `pnpm` is a stand-in script on PATH.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { activeDirs, changedPaths } from './check-before-stop.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const cleanup = [];
after(() => {
  for (const dir of cleanup) fs.rmSync(dir, { recursive: true, force: true });
});

function tmp(prefix) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
  cleanup.push(dir);
  return dir;
}

function write(root, rel, text) {
  fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
  fs.writeFileSync(path.join(root, rel), text);
}

function git(root, ...args) {
  const r = spawnSync('git', ['-C', root, ...args], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
}

/** A committed, clean iskillo-shaped checkout. */
function checkout({ nodeModules = true } = {}) {
  const root = tmp('iskillo-stop-');
  git(root, 'init', '-q');
  git(root, 'config', 'user.email', 'test@users.noreply.github.com');
  git(root, 'config', 'user.name', 'test');
  git(root, 'config', 'commit.gpgsign', 'false');
  write(root, 'crates/iskillo-core/Cargo.toml', '[package]\nname = "iskillo-core"\n');
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 {\n    1\n}\n');
  write(root, 'app/src-tauri/src/commands.rs', 'pub fn two() -> u32 {\n    2\n}\n');
  write(root, 'app/src-tauri/tests/ui_fixtures.rs', '');
  write(root, 'app/src-tauri/tests/ui_mcp_fixtures.rs', '');
  write(root, 'app/ui/src/main.ts', 'export const a = 1;\n');
  write(root, 'app/ui/tests/fixtures/mcp-everywhere.json', '{}\n');
  write(root, '.gitignore', 'node_modules/\n');
  if (nodeModules) fakeTypeScript(root);
  git(root, 'add', '-A');
  git(root, 'commit', '-q', '-m', 'start');
  return root;
}

/**
 * A stand-in TypeScript in app/ui/node_modules: `tsc --noEmit` fails when a
 * file under src or tests holds BAD.
 */
function fakeTypeScript(root) {
  write(
    root,
    'app/ui/node_modules/typescript/bin/tsc',
    `const fs = require('fs'), path = require('path');
const walk = (d) => (fs.existsSync(d) ? fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)])) : []);
if (process.argv[2] !== '--noEmit') process.exit(9);
if ([...walk('src'), ...walk('tests')].some((f) => fs.readFileSync(f, 'utf8').includes('BAD'))) {
  console.log("src/main.ts(1,14): error TS2322: Type 'string' is not assignable to type 'number'.");
  process.exit(2);
}
`,
  );
  write(root, 'app/ui/node_modules/.modules.yaml', 'layoutVersion: 5\n');
}

/** A pnpm on PATH that only records that it ran: the hook must never run pnpm. */
function pnpmSpy() {
  const bin = tmp('iskillo-stop-bin-');
  const ran = path.join(bin, 'pnpm-ran');
  const script = path.join(bin, 'pnpm');
  fs.writeFileSync(script, `#!/bin/sh\necho "$@" >> '${ran}'\n`);
  fs.chmodSync(script, 0o755);
  return { bin, ran };
}

function run(input, { state = tmp('iskillo-stop-state-') } = {}) {
  const spy = pnpmSpy();
  const env = { ...process.env, ISKILLO_HOOKS_STATE_DIR: state, PATH: `${spy.bin}${path.delimiter}${process.env.PATH}` };
  const started = Date.now();
  const r = spawnSync('sh', [path.join(here, 'check-before-stop.sh')], { input: JSON.stringify(input), encoding: 'utf8', env });
  assert.equal(fs.existsSync(spy.ran), false, 'the hook must never run pnpm');
  let json = null;
  try {
    json = r.stdout.trim() ? JSON.parse(r.stdout) : null;
  } catch {
    // manual mode prints text
  }
  return { ...r, ms: Date.now() - started, json };
}

/** A transcript in the shape Claude Code writes (one JSON object per line). */
function transcript(uses, { cwd } = {}) {
  const dir = tmp('iskillo-stop-transcript-');
  const file = path.join(dir, 'agent-a1.jsonl');
  const lines = uses.map(([name, input], i) =>
    JSON.stringify({ type: 'assistant', cwd, uuid: `u${i}`, message: { role: 'assistant', content: [{ type: 'text', text: 'x' }, { type: 'tool_use', id: `t${i}`, name, input }] } }),
  );
  fs.writeFileSync(file, `${lines.join('\n')}\nnot json\n`);
  return file;
}

const stop = (cwd, extra = {}) => ({ session_id: 'stop-test', hook_event_name: 'Stop', stop_hook_active: false, cwd, ...extra });

test('a clean tree stops at once, silently', () => {
  const root = checkout();
  const r = run(stop(root));
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
  assert.ok(r.ms < 5000, `took ${r.ms} ms`);
});

test('an unformatted .rs file keeps the agent working, naming the file', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/extra.rs', 'pub fn x(){let a=1;}\n');
  write(root, 'app/ui/tests/fixtures/touched.json', '{}\n'); // keep the fixture reminder out of this test
  const r = run(stop(root));
  assert.equal(r.status, 0);
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /^iskillo check-before-stop found one thing to look at:/);
  assert.match(r.json.reason, /Rust files not formatted \(rustfmt --edition 2024 --check\): crates\/iskillo-core\/src\/extra\.rs\. Run `cargo fmt --all`\./);
  assert.ok(r.ms < 5000, `took ${r.ms} ms`);
});

test('a .rs file that does not parse is reported with rustfmt\'s message', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 { let = ; }\n');
  write(root, 'app/ui/tests/fixtures/touched.json', '{}\n');
  const r = run(stop(root));
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /rustfmt reported errors on the changed \.rs files \(source lines left out\):\nerror: .*\n  --> crates\/iskillo-core\/src\/lib\.rs:1:/);
});

test('a renamed file with a space in its path is checked under its new name', () => {
  const root = checkout();
  git(root, 'mv', 'crates/iskillo-core/src/lib.rs', 'crates/iskillo-core/src/new name.rs');
  fs.appendFileSync(path.join(root, 'crates/iskillo-core/src/new name.rs'), 'fn  y ( ) {}\n');
  write(root, 'app/ui/tests/fixtures/touched.json', '{}\n');
  const r = run(stop(root));
  assert.match(r.json.reason, /crates\/iskillo-core\/src\/new name\.rs/);
});

test('a formatted .rs change outside the core needs nothing', () => {
  const root = checkout();
  write(root, 'crates/iskillo-cli/src/main.rs', 'fn main() {}\n');
  const r = run(stop(root));
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
});

test('a UI change runs tsc --noEmit (never pnpm) and reports its errors', () => {
  const root = checkout();
  write(root, 'app/ui/src/main.ts', 'export const a: number = "BAD";\n');
  const r = run(stop(root));
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /`tsc --noEmit` \(what `pnpm typecheck` runs\) failed in app\/ui \(messages cut before quoted code\):\nsrc\/main\.ts\(1,14\): error TS2322: Type$/);
});

test('a UI change that typechecks needs nothing', () => {
  const root = checkout();
  write(root, 'app/ui/tests/new.spec.ts', 'export {};\n');
  const r = run(stop(root));
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
});

test('without app/ui/node_modules the typecheck is skipped with a warning, once', () => {
  const root = checkout({ nodeModules: false });
  write(root, 'app/ui/src/main.ts', 'export const a: number = "BAD";\n');
  const state = tmp('iskillo-stop-state-');
  const first = run(stop(root), { state });
  assert.equal(first.json.decision, undefined);
  assert.match(first.json.systemMessage, /^iskillo check-before-stop: app\/ui changed but app\/ui\/node_modules is missing/);
  const second = run(stop(root), { state });
  assert.equal(second.stdout, '');
});

test('a core change without a fixture change gets the fixture reminder', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 {\n    11\n}\n');
  const r = run(stop(root));
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /Fixture reminder: crates\/iskillo-core\/src\/lib\.rs changed and nothing under app\/ui\/tests\/fixtures did\. If the commands' output may have changed, regenerate the UI fixtures/);
  assert.match(r.json.reason, /UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures\nUPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_mcp_fixtures/);
});

test('a Tauri command change with a fixture change needs no reminder', () => {
  const root = checkout();
  write(root, 'app/src-tauri/src/commands.rs', 'pub fn two() -> u32 {\n    22\n}\n');
  write(root, 'app/ui/tests/fixtures/mcp-everywhere.json', '{"changed":true}\n');
  const r = run(stop(root));
  assert.equal(r.stdout, '');
});

test('the second stop in a row goes through (stop_hook_active)', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one()->u32{11}\n');
  const r = run(stop(root, { stop_hook_active: true }));
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
});

test('SubagentStop counts its cwd only where its transcript shows it building there', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one()->u32{11}\n');
  const quiet = run({ ...stop(root), hook_event_name: 'SubagentStop', agent_id: 'a1', agent_type: 'general-purpose' });
  assert.equal(quiet.stdout, '', 'no transcript: the cwd alone is not the subagent\'s');
  const file = transcript([['Bash', { command: 'cargo test -p iskillo-core' }]], { cwd: path.join(root, 'crates') });
  const r = run({ ...stop(path.join(root, 'crates')), hook_event_name: 'SubagentStop', agent_id: 'a1', agent_type: 'general-purpose', agent_transcript_path: file });
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /Rust files not formatted/);
  assert.match(r.json.reason, /Fixture reminder/);
});

test('a folder outside any iskillo checkout is left alone', () => {
  const other = tmp('iskillo-stop-other-');
  git(other, 'init', '-q');
  write(other, 'bad.rs', 'fn x(){let a=1;}\n');
  assert.equal(run(stop(other)).stdout, '');
  assert.equal(run(stop(tmp('iskillo-stop-nogit-'))).stdout, '');
});

test('git status -z parsing keeps renames\' new paths and spaces', () => {
  assert.deepEqual(changedPaths(' M a b.rs\0R  new.rs\0old.rs\0?? dir/x.ts\0'), ['a b.rs', 'new.rs', 'dir/x.ts']);
});

// --- review fixes ------------------------------------------------------------

test('a parse error is reported even when another file is only unformatted', () => {
  const root = checkout();
  write(root, 'crates/iskillo-cli/src/a.rs', 'fn a(){let x=1;}\n');
  write(root, 'crates/iskillo-cli/src/b.rs', 'fn b() { let = ; }\n');
  const r = run(stop(root));
  assert.match(r.json.reason, /Rust files not formatted \(rustfmt --edition 2024 --check\): crates\/iskillo-cli\/src\/a\.rs/);
  assert.match(r.json.reason, /rustfmt reported errors on the changed \.rs files \(source lines left out\):\nerror: expected/);
});

test('the fixture reminder comes once per set of changed core files', () => {
  const root = checkout();
  const state = tmp('iskillo-stop-state-');
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 {\n    11\n}\n');
  assert.match(run(stop(root), { state }).json.reason, /Fixture reminder/);
  // A later turn, same files: no reminder.
  assert.equal(run(stop(root), { state }).stdout, '');
  // Another core file changes: the reminder is back.
  write(root, 'app/src-tauri/src/commands.rs', 'pub fn two() -> u32 {\n    22\n}\n');
  assert.match(run(stop(root), { state }).json.reason, /Fixture reminder: app\/src-tauri\/src\/commands\.rs, crates\/iskillo-core\/src\/lib\.rs changed/);
});

test('node_modules older than the lockfile: a warning, and still never pnpm', () => {
  const root = checkout();
  const old = new Date(Date.now() - 3600_000);
  fs.utimesSync(path.join(root, 'app/ui/node_modules/.modules.yaml'), old, old);
  write(root, 'app/ui/pnpm-lock.yaml', 'lockfileVersion: 9\n');
  write(root, 'app/ui/src/main.ts', 'export const a = 2;\n');
  const r = run(stop(root));
  assert.equal(r.json.decision, undefined);
  assert.match(r.json.systemMessage, /node_modules looks older than app\/ui\/pnpm-lock\.yaml/);
});

test('node_modules without TypeScript: the typecheck is skipped with a warning', () => {
  const root = checkout();
  fs.rmSync(path.join(root, 'app/ui/node_modules/typescript'), { recursive: true });
  write(root, 'app/ui/src/main.ts', 'export const a: number = "BAD";\n');
  const r = run(stop(root));
  assert.match(r.json.systemMessage, /has no TypeScript, so the typecheck was skipped/);
});

test('SubagentStop checks the worktrees its transcript shows, not only cwd', () => {
  const main = checkout(); // the folder the session started in: clean
  const cdTarget = checkout();
  const gitC = checkout();
  const edited = checkout();
  write(cdTarget, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  write(gitC, 'crates/iskillo-cli/src/y.rs', 'fn y(){let a=1;}\n');
  write(edited, 'crates/iskillo-cli/src/z.rs', 'fn z(){let a=1;}\n');
  const file = transcript(
    [
      ['Bash', { command: `cd ${cdTarget} && cargo test -p iskillo-cli` }],
      ['Bash', { command: `git -C ${gitC} status && git -C ${gitC} log -1` }],
      ['Edit', { file_path: path.join(edited, 'crates/iskillo-cli/src/z.rs'), old_string: 'a', new_string: 'b' }],
      ['Read', { file_path: '/etc/hosts' }],
    ],
    { cwd: main },
  );
  const r = run({ ...stop(main), hook_event_name: 'SubagentStop', agent_id: 'a1', agent_transcript_path: file });
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, new RegExp(`In ${cdTarget}: Rust files not formatted.*x\\.rs`));
  assert.doesNotMatch(r.json.reason, new RegExp(gitC), 'git -C … status only looks');
  assert.match(r.json.reason, new RegExp(`In ${edited}: Rust files not formatted.*z\\.rs`));
});

test('the git hooks\' tests leave nothing to flag in the checkout they ran from (batch 7)', () => {
  // scripts/test-githooks.sh makes commits with agent addresses and session
  // links, but in a scratch repository under the temp folder. Its checkout
  // counts (a script under scripts/), and stays clean, so a clean one stops
  // at once; with an unformatted file it is reported like any checkout.
  const main = checkout();
  const wt = checkout();
  const file = transcript([['Bash', { command: `cd ${wt} && sh scripts/test-githooks.sh` }]], { cwd: main });
  const r = run({ ...stop(main), hook_event_name: 'SubagentStop', agent_id: 'a1', agent_transcript_path: file });
  assert.equal(r.status, 0);
  assert.equal(r.json, null, r.stdout);
  write(wt, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  const again = run({ ...stop(main), hook_event_name: 'SubagentStop', agent_id: 'a2', agent_transcript_path: file });
  assert.match(again.json.reason, new RegExp(`In ${wt}: Rust files not formatted.*x\\.rs`));
});

test('Stop reads only the files the main session edited from its transcript', () => {
  const main = checkout();
  const looked = checkout();
  const edited = checkout();
  write(looked, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  write(edited, 'crates/iskillo-cli/src/z.rs', 'fn z(){let a=1;}\n');
  const file = transcript([
    ['Bash', { command: `cd ${looked} && git diff` }],
    ['Write', { file_path: path.join(edited, 'crates/iskillo-cli/src/z.rs'), content: '' }],
  ]);
  const r = run(stop(main, { transcript_path: file }));
  assert.match(r.json.reason, new RegExp(`In ${edited}: `));
  assert.doesNotMatch(r.json.reason, new RegExp(looked));
});

test('a SubagentHandback with findings is denied once, then goes through, and SubagentStop is skipped', () => {
  const main = checkout();
  const wt = checkout();
  write(wt, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  // The subagent's transcript, where Claude Code keeps it beside the session's.
  const sessionDir = tmp('iskillo-stop-session-');
  const sessionFile = path.join(sessionDir, 's1.jsonl');
  fs.writeFileSync(sessionFile, '');
  fs.mkdirSync(path.join(sessionDir, 's1', 'subagents'), { recursive: true });
  fs.copyFileSync(transcript([['Bash', { command: `cd ${wt} && cargo build` }]]), path.join(sessionDir, 's1', 'subagents', 'agent-a7.jsonl'));
  const state = tmp('iskillo-stop-state-');
  const handback = { session_id: 's1', hook_event_name: 'PreToolUse', tool_name: 'SubagentHandback', tool_input: { message: 'done' }, cwd: main, transcript_path: sessionFile, agent_id: 'a7', agent_type: 'general-purpose' };

  const first = run(handback, { state });
  assert.equal(first.status, 0);
  const out = first.json.hookSpecificOutput;
  assert.equal(out.hookEventName, 'PreToolUse');
  assert.equal(out.permissionDecision, 'deny');
  assert.match(out.permissionDecisionReason, new RegExp(`In ${wt}: Rust files not formatted`));
  assert.match(out.permissionDecisionReason, /the next hand-back goes through\.$/);

  const second = run(handback, { state });
  assert.equal(second.status, 0);
  assert.equal(second.stdout, '');

  const subagentStop = run({ session_id: 's1', hook_event_name: 'SubagentStop', stop_hook_active: false, cwd: main, agent_id: 'a7', agent_transcript_path: path.join(sessionDir, 's1', 'subagents', 'agent-a7.jsonl') }, { state });
  assert.equal(subagentStop.stdout, '');
});

test('other PreToolUse calls are left alone', () => {
  const root = checkout();
  write(root, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  const r = run({ session_id: 's', hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: 'ls' }, cwd: root });
  assert.equal(r.stdout, '');
});

test('run by hand: prints the findings and exits 1, or says there is nothing to fix', () => {
  const root = checkout();
  const clean = run({ cwd: root });
  assert.equal(clean.status, 0);
  assert.match(clean.stdout, /^iskillo check-before-stop: nothing to fix in /);
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one()->u32{11}\n');
  const state = tmp('iskillo-stop-state-');
  for (let i = 0; i < 2; i++) {
    const r = run({ cwd: root }, { state });
    assert.equal(r.status, 1);
    assert.match(r.stdout, /^iskillo check-before-stop found 2 things to look at:/);
    assert.match(r.stdout, /Fixture reminder/); // every time, by hand
  }
});

// --- second review -------------------------------------------------------------

/** A tsc stand-in at `rel` under app/ui/node_modules that always fails with `line`. */
function failingTsc(root, rel, line) {
  write(root, `app/ui/node_modules/${rel}`, `console.log(${JSON.stringify(line)}); process.exit(2);\n`);
}

test('TypeScript 7 layout: @typescript/native/bin/tsc is used, and preferred', () => {
  const root = checkout();
  // #113's layout: typescript is TypeScript 6 with only bin/tsc6.
  fs.rmSync(path.join(root, 'app/ui/node_modules/typescript/bin/tsc'));
  failingTsc(root, 'typescript/bin/tsc6', 'src/a.ts(1,1): error TS6666: from tsc6');
  failingTsc(root, '@typescript/native/bin/tsc', 'src/a.ts(2,3): error TS7777: from native');
  write(root, 'app/ui/src/main.ts', 'export const a = 2;\n');
  const r = run(stop(root));
  assert.match(r.json.reason, /src\/a\.ts\(2,3\): error TS7777: from native/);
  // Both present: native first.
  failingTsc(root, 'typescript/bin/tsc', 'src/a.ts(1,1): error TS5555: from typescript');
  assert.match(run(stop(root)).json.reason, /TS7777/);
});

test('a planted secret in a .rs file that does not parse stays out of the findings', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 {\n    let token = "sk-PLANTED-0042" let;\n    1\n}\n');
  const r = run(stop(root));
  assert.match(r.json.reason, /rustfmt reported errors.*\nerror: expected.*\n  --> crates\/iskillo-core\/src\/lib\.rs:2:/);
  assert.doesNotMatch(r.stdout, /PLANTED/);
});

test('a planted secret quoted by tsc stays out of the findings', () => {
  const root = checkout();
  failingTsc(root, 'typescript/bin/tsc', "src/main.ts(4,7): error TS2322: Type '\"sk-PLANTED-0042\"' is not assignable to type 'number'.\n  4 | const k = 'sk-PLANTED-0042';");
  write(root, 'app/ui/src/main.ts', 'export const a = 2;\n');
  const r = run(stop(root));
  assert.match(r.json.reason, /src\/main\.ts\(4,7\): error TS2322: Type$/);
  assert.doesNotMatch(r.stdout, /PLANTED/);
});

test('a subagent is not blamed for the coordinator\'s checkout', () => {
  const main = checkout();
  const wt = checkout();
  write(main, 'crates/iskillo-cli/src/m.rs', 'fn m(){let a=1;}\n'); // the coordinator's own unfinished work
  write(wt, 'crates/iskillo-cli/src/w.rs', 'fn w(){let a=1;}\n');
  const file = transcript(
    [
      ['Bash', { command: `git -C ${main} worktree add ${wt} -b ticket/9-x origin/integration/v0.1` }],
      ['Bash', { command: `cd ${main} && git log -1 && cat AGENTS.md` }],
      ['Bash', { command: `cd ${wt} && cargo test -p iskillo-cli` }],
    ],
    { cwd: main },
  );
  const r = run({ ...stop(main), hook_event_name: 'SubagentStop', agent_id: 'a1', agent_transcript_path: file });
  assert.match(r.json.reason, new RegExp(`In ${wt}: Rust files not formatted.*w\\.rs`));
  assert.doesNotMatch(r.json.reason, new RegExp(`In ${main}:`));
  // Editing a file there makes it the subagent's too.
  const edited = transcript([['Edit', { file_path: path.join(main, 'crates/iskillo-cli/src/m.rs') }]], { cwd: main });
  const r2 = run({ ...stop(main), hook_event_name: 'SubagentStop', agent_id: 'a2', agent_transcript_path: edited });
  assert.match(r2.json.reason, /m\.rs/);
});

test('a resumed subagent is checked again, and never denied twice in a row', () => {
  const main = checkout();
  const wt = checkout();
  write(wt, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  const sessionDir = tmp('iskillo-stop-session-');
  const sessionFile = path.join(sessionDir, 's2.jsonl');
  fs.writeFileSync(sessionFile, '');
  fs.mkdirSync(path.join(sessionDir, 's2', 'subagents'), { recursive: true });
  const agentFile = path.join(sessionDir, 's2', 'subagents', 'agent-b1.jsonl');
  fs.copyFileSync(transcript([['Bash', { command: `cd ${wt} && cargo build` }]]), agentFile);
  const state = tmp('iskillo-stop-state-');
  const handback = { session_id: 's2', hook_event_name: 'PreToolUse', tool_name: 'SubagentHandback', tool_input: { message: 'done' }, cwd: main, transcript_path: sessionFile, agent_id: 'b1' };
  const subagentStop = { session_id: 's2', hook_event_name: 'SubagentStop', stop_hook_active: false, cwd: main, agent_id: 'b1', agent_transcript_path: agentFile };
  const denied = (r) => r.json?.hookSpecificOutput?.permissionDecision === 'deny';

  // Round 1: denied, then delivered; its SubagentStop is skipped.
  assert.ok(denied(run(handback, { state })));
  assert.equal(run(handback, { state }).stdout, '');
  assert.equal(run(subagentStop, { state }).stdout, '');
  // Round 2 (resumed, findings still there): checked again.
  assert.ok(denied(run(handback, { state })));
  assert.equal(run(handback, { state }).stdout, '');
  assert.equal(run(subagentStop, { state }).stdout, '');
  // Round 3 ends without a hand-back: its SubagentStop checks.
  assert.equal(run(subagentStop, { state }).json.decision, 'block');
  // A hand-back right after that block is checked (no hand-back was denied),
  // and the one after a denied hand-back always goes through.
  assert.ok(denied(run(handback, { state })));
  assert.equal(run(handback, { state }).stdout, '');
});

// --- third review ----------------------------------------------------------------


/** A subagent hand-back over a worktree with an unformatted file. */
function handbackSetup() {
  const main = checkout();
  const wt = checkout();
  write(wt, 'crates/iskillo-cli/src/x.rs', 'fn x(){let a=1;}\n');
  const sessionDir = tmp('iskillo-stop-session-');
  const sessionFile = path.join(sessionDir, 's3.jsonl');
  fs.writeFileSync(sessionFile, '');
  fs.mkdirSync(path.join(sessionDir, 's3', 'subagents'), { recursive: true });
  fs.copyFileSync(transcript([['Bash', { command: `cd ${wt} && cargo build` }]]), path.join(sessionDir, 's3', 'subagents', 'agent-c1.jsonl'));
  return { session_id: 's3', hook_event_name: 'PreToolUse', tool_name: 'SubagentHandback', tool_input: { message: 'done' }, cwd: main, transcript_path: sessionFile, agent_id: 'c1' };
}

function assertFailsOpen(r) {
  assert.equal(r.status, 0);
  assert.equal(r.json.hookSpecificOutput, undefined, 'never denied');
  assert.match(r.json.systemMessage, /couldn't save its state, so it let the hand-back through\. iskillo check-before-stop found one thing to look at:\n\n- In .*Rust files not formatted/);
}

test('an unwritable state folder lets every hand-back through, with the findings in a systemMessage', () => {
  const handback = handbackSetup();
  const file = path.join(tmp('iskillo-stop-state-'), 'a-file');
  fs.writeFileSync(file, '');
  for (let i = 0; i < 4; i++) assertFailsOpen(run(handback, { state: path.join(file, 'state') }));
});

test('a state folder that is a link is not used', () => {
  const handback = handbackSetup();
  const real = tmp('iskillo-stop-real-');
  const link = path.join(tmp('iskillo-stop-state-'), 'link');
  fs.symlinkSync(real, link);
  assertFailsOpen(run(handback, { state: link }));
  assertFailsOpen(run(handback, { state: link }));
  assert.deepEqual(fs.readdirSync(real), [], 'nothing written through the link');
});

test('a state folder owned by another user is not used', (t) => {
  const handback = handbackSetup();
  const other = tmp('iskillo-stop-other-state-');
  try {
    fs.chownSync(other, 65534, 65534);
  } catch {
    return t.skip('changing a folder\'s owner needs root here');
  }
  fs.chmodSync(other, 0o777);
  assertFailsOpen(run(handback, { state: other }));
  assert.deepEqual(fs.readdirSync(other), []);
});

test('the default state folder is per user and owner-only', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 {\n    11\n}\n');
  const temp = tmp('iskillo-stop-tmp-');
  const env = { ...process.env, TMPDIR: temp };
  delete env.ISKILLO_HOOKS_STATE_DIR;
  delete env.XDG_RUNTIME_DIR;
  const input = JSON.stringify(stop(root));
  const first = spawnSync('sh', [path.join(here, 'check-before-stop.sh')], { input, encoding: 'utf8', env });
  assert.match(first.stdout, /Fixture reminder/);
  const dir = path.join(temp, `iskillo-claude-hooks-${process.getuid()}`);
  assert.equal(fs.statSync(dir).mode & 0o777, 0o700);
  // The marker it keeps there holds the reminder back next time.
  assert.equal(spawnSync('sh', [path.join(here, 'check-before-stop.sh')], { input, encoding: 'utf8', env }).stdout, '');
});

test('checkouts are found through wrappers, cargo\'s global options and scripts', () => {
  const at = (cmd) => activeDirs(cmd, '/main');
  assert.deepEqual(at('cd /wt && env FOO=1 cargo test'), ['/wt']);
  assert.deepEqual(at('timeout 600 cargo test -p x'), ['/main']);
  assert.deepEqual(at('time nice -n 5 cargo clippy'), ['/main']);
  assert.deepEqual(at('cargo --manifest-path /wt/Cargo.toml test'), ['/wt']);
  assert.deepEqual(at('cargo -C /wt test'), ['/wt']);
  assert.deepEqual(at('cargo +stable --locked test'), ['/main']);
  assert.deepEqual(at('cd /wt && sh scripts/check.sh'), ['/wt/scripts']);
  assert.deepEqual(at('bash /wt/scripts/third-party-notices.sh'), ['/wt/scripts']);
  assert.deepEqual(at('cd /wt && ./scripts/check-updater.sh'), ['/wt/scripts']);
  assert.deepEqual(at('cargo metadata'), []);
});

test('a cd inside ( … ) stays inside it, and node, npm and npx do not count', () => {
  const at = (cmd) => activeDirs(cmd, '/main');
  assert.deepEqual(at('(cd /wt && cargo test); cargo build'), ['/wt', '/main']);
  assert.deepEqual(at('(cd /wt); cargo build'), ['/main']);
  assert.deepEqual(at('(cd /a && cargo test) && (cargo build)'), ['/a', '/main']);
  assert.deepEqual(at('echo "$(cd /wt && cargo test)"; cargo fmt'), ['/wt', '/main']);
  assert.deepEqual(at('node x.mjs; npm view typescript version; npx some-tool'), []);
});

test('env -C, { …; } and pipelines move the folder as a shell would', () => {
  const at = (cmd) => activeDirs(cmd, '/main');
  assert.deepEqual(at('env -C /wt cargo test'), ['/wt']);
  assert.deepEqual(at('env --chdir=/wt FOO=1 cargo test'), ['/wt']);
  assert.deepEqual(at('{ cd /wt; }; cargo test'), ['/wt']);
  assert.deepEqual(at('cd /wt | cargo test'), ['/main']);
  assert.deepEqual(at('cd /wt; cargo test | tee log'), ['/wt']);
});
