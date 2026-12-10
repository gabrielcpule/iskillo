// Tests for the format-after-edit hook (#111): sample PostToolUse input on
// stdin, checking the exit code, what it prints and the file on disk.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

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

/** An iskillo-shaped folder holding `rel` with `text`; returns its path. */
function fileIn(rel, text) {
  const root = tmp('iskillo-fmt-');
  fs.mkdirSync(path.join(root, 'crates/iskillo-core'), { recursive: true });
  fs.writeFileSync(path.join(root, 'crates/iskillo-core/Cargo.toml'), '[package]\nname = "iskillo-core"\n');
  const file = path.join(root, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
  return file;
}

function run(input, { env = {}, state = tmp('iskillo-fmt-state-') } = {}) {
  return spawnSync('sh', [path.join(here, 'format-file.sh')], {
    input: JSON.stringify(input),
    encoding: 'utf8',
    env: { ...process.env, ISKILLO_HOOKS_STATE_DIR: state, ...env },
  });
}

const edit = (file, tool = 'Edit') => ({ session_id: 'fmt-test', hook_event_name: 'PostToolUse', tool_name: tool, tool_input: { file_path: file } });

test('a well-formed edit: silent, file untouched', () => {
  const text = 'pub fn one() -> u32 {\n    1\n}\n';
  const file = fileIn('crates/iskillo-core/src/lib.rs', text);
  const r = run(edit(file));
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
  assert.equal(r.stderr, '');
  assert.equal(fs.readFileSync(file, 'utf8'), text);
});

test('a badly formatted edit: formatted in place, and Claude is told', () => {
  const file = fileIn('crates/iskillo-core/src/lib.rs', 'pub fn one()->u32{1}\n');
  const r = run(edit(file, 'Write'));
  assert.equal(r.status, 0);
  assert.equal(fs.readFileSync(file, 'utf8'), 'pub fn one() -> u32 {\n    1\n}\n');
  const out = JSON.parse(r.stdout);
  assert.equal(out.hookSpecificOutput.hookEventName, 'PostToolUse');
  assert.match(out.hookSpecificOutput.additionalContext, /^rustfmt --edition 2024 reformatted crates\/iskillo-core\/src\/lib\.rs\. .*needs a fresh Read first\.$/);
});

test('a module it declares is formatted too, and named', () => {
  const file = fileIn('crates/iskillo-core/src/lib.rs', 'mod child;\n');
  fs.writeFileSync(path.join(path.dirname(file), 'child.rs'), 'fn x(){}\n');
  const r = run(edit(file, 'MultiEdit'));
  assert.equal(r.status, 0);
  assert.match(JSON.parse(r.stdout).hookSpecificOutput.additionalContext, /reformatted crates\/iskillo-core\/src\/child\.rs\./);
  assert.equal(fs.readFileSync(path.join(path.dirname(file), 'child.rs'), 'utf8'), 'fn x() {}\n');
});

test('an edit with a syntax error: exit 2 with rustfmt\'s message, file untouched', () => {
  const text = 'pub fn one() -> u32 { let = ; }\n';
  const file = fileIn('crates/iskillo-core/src/lib.rs', text);
  const r = run(edit(file));
  assert.equal(r.status, 2);
  assert.match(r.stderr, /^iskillo format-file: rustfmt could not parse crates\/iskillo-core\/src\/lib\.rs \(source lines left out\):\nerror: .*\n  --> crates\/iskillo-core\/src\/lib\.rs:1:/);
  assert.equal(fs.readFileSync(file, 'utf8'), text);
});

test('anything but a .rs file in an iskillo checkout is left alone at once', () => {
  const ts = fileIn('app/ui/src/a.ts', 'const  a=1\n');
  assert.equal(run(edit(ts)).status, 0);
  assert.equal(fs.readFileSync(ts, 'utf8'), 'const  a=1\n');

  const generated = fileIn('target/debug/build/out.rs', 'fn x(){}\n');
  assert.equal(run(edit(generated)).stdout, '');
  assert.equal(fs.readFileSync(generated, 'utf8'), 'fn x(){}\n');

  const elsewhere = path.join(tmp('iskillo-fmt-other-'), 'x.rs');
  fs.writeFileSync(elsewhere, 'fn x(){}\n');
  assert.equal(run(edit(elsewhere)).stdout, '');
  assert.equal(fs.readFileSync(elsewhere, 'utf8'), 'fn x(){}\n');

  assert.equal(run({ tool_input: {} }).status, 0);
});

test('without rustfmt it allows and warns once per session', (t) => {
  const file = fileIn('crates/iskillo-core/src/lib.rs', 'pub fn one()->u32{1}\n');
  const bin = tmp('iskillo-fmt-bin-');
  fs.symlinkSync(process.execPath, path.join(bin, 'node'));
  const state = tmp('iskillo-fmt-state-');
  const env = { PATH: `${bin}${path.delimiter}/usr/bin${path.delimiter}/bin` };
  // Make sure /usr/bin and /bin hold no rustfmt on this machine.
  if (['/usr/bin/rustfmt', '/bin/rustfmt'].some((p) => fs.existsSync(p))) return t.skip('rustfmt is in /usr/bin or /bin here');
  const first = run(edit(file), { env, state });
  assert.equal(first.status, 0);
  assert.match(JSON.parse(first.stdout).systemMessage, /^iskillo format-file: rustfmt was not found/);
  const second = run(edit(file), { env, state });
  assert.equal(second.status, 0);
  assert.equal(second.stdout, '');
  assert.equal(fs.readFileSync(file, 'utf8'), 'pub fn one()->u32{1}\n');
});

test('a planted secret in a file that does not parse stays out of the message', () => {
  const file = fileIn('crates/iskillo-core/src/lib.rs', 'pub fn one() -> u32 {\n    let token = "sk-PLANTED-0042" let;\n    1\n}\n');
  const r = run(edit(file));
  assert.equal(r.status, 2);
  assert.match(r.stderr, /\n  --> crates\/iskillo-core\/src\/lib\.rs:2:/);
  assert.doesNotMatch(r.stderr, /PLANTED/);
});
