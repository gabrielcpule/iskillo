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
import { changedPaths } from './check-before-stop.mjs';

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
  if (nodeModules) fs.mkdirSync(path.join(root, 'app/ui/node_modules'), { recursive: true });
  git(root, 'add', '-A');
  git(root, 'commit', '-q', '-m', 'start');
  return root;
}

/** A stand-in pnpm: `typecheck` fails when any file under src holds BAD. */
function fakePnpm() {
  const bin = tmp('iskillo-stop-bin-');
  const script = path.join(bin, 'pnpm');
  fs.writeFileSync(script, '#!/bin/sh\nif grep -rq BAD src tests 2>/dev/null; then echo "src/main.ts(1,14): error TS2322: Type \'string\' is not assignable to type \'number\'."; exit 2; fi\necho ok\n');
  fs.chmodSync(script, 0o755);
  return bin;
}

function run(input, { bin = fakePnpm(), state = tmp('iskillo-stop-state-') } = {}) {
  const env = { ...process.env, ISKILLO_HOOKS_STATE_DIR: state, PATH: `${bin}${path.delimiter}${process.env.PATH}` };
  const started = Date.now();
  const r = spawnSync('sh', [path.join(here, 'check-before-stop.sh')], { input: JSON.stringify(input), encoding: 'utf8', env });
  return { ...r, ms: Date.now() - started, json: r.stdout.trim() ? JSON.parse(r.stdout) : null };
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
  assert.match(r.json.reason, /^iskillo check-before-stop found one thing/);
  assert.match(r.json.reason, /Rust files not formatted \(rustfmt --edition 2024 --check\): crates\/iskillo-core\/src\/extra\.rs\. Run `cargo fmt --all`\./);
  assert.ok(r.ms < 5000, `took ${r.ms} ms`);
});

test('a .rs file that does not parse is reported with rustfmt\'s message', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 { let = ; }\n');
  write(root, 'app/ui/tests/fixtures/touched.json', '{}\n');
  const r = run(stop(root));
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /rustfmt could not parse a changed \.rs file:\nerror/);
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

test('a UI change runs pnpm typecheck and reports its errors', () => {
  const root = checkout();
  const bin = fakePnpm();
  write(root, 'app/ui/src/main.ts', 'export const a: number = "BAD";\n');
  const r = run(stop(root), { bin });
  assert.equal(r.json.decision, 'block');
  assert.match(r.json.reason, /`pnpm typecheck` in app\/ui failed:\nsrc\/main\.ts\(1,14\): error TS2322/);
});

test('a UI change that typechecks needs nothing', () => {
  const root = checkout();
  const bin = fakePnpm();
  write(root, 'app/ui/tests/new.spec.ts', 'export {};\n');
  const r = run(stop(root), { bin });
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
});

test('without app/ui/node_modules the typecheck is skipped with a warning, once', () => {
  const root = checkout({ nodeModules: false });
  write(root, 'app/ui/src/main.ts', 'export const a: number = "BAD";\n');
  const state = tmp('iskillo-stop-state-');
  const first = run(stop(root), { bin: fakePnpm(), state });
  assert.equal(first.json.decision, undefined);
  assert.match(first.json.systemMessage, /^iskillo check-before-stop: app\/ui changed but app\/ui\/node_modules is missing/);
  const second = run(stop(root), { bin: fakePnpm(), state });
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

test('SubagentStop runs the same checks in the subagent\'s cwd', () => {
  const root = checkout();
  write(root, 'crates/iskillo-core/src/lib.rs', 'pub fn one()->u32{11}\n');
  const r = run({ ...stop(path.join(root, 'crates')), hook_event_name: 'SubagentStop', agent_id: 'a1', agent_type: 'general-purpose' });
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
