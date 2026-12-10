// Format each Rust file right after an agent edits it: a Claude Code
// PostToolUse hook on Edit|Write|MultiEdit (#111).
//
// For a .rs file inside an iskillo checkout (outside target/), it runs
// `rustfmt --edition 2024 --check -l` and, when that lists files, formats
// the file with `rustfmt --edition 2024`. rustfmt also formats the modules
// the file declares with `mod` (there's no stable way to stop it); those
// would fail `cargo fmt --check` anyway.
//
// - Nothing to change: silent, exit 0.
// - Reformatted: exit 0 with an additionalContext note naming the files, so
//   Claude reads them again before an Edit whose old_string includes lines
//   rustfmt changed (that Edit is refused as "modified since read").
// - rustfmt can't parse it: exit 2 with rustfmt's message on stderr, which
//   Claude Code shows to Claude after a PostToolUse hook.
// - rustfmt missing: a warning once per session, exit 0.

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { firstTime, iskilloRoot, readInput } from './lib/hook.mjs';

const MAX_OUTPUT = 4000;

/**
 * @param {any} event the hook input
 * @returns {{ exit: number, stdout?: string, stderr?: string }}
 */
export function formatFile(event) {
  const file = event?.tool_input?.file_path;
  if (typeof file !== 'string' || !file.endsWith('.rs')) return { exit: 0 };
  const abs = path.resolve(file);
  const root = iskilloRoot(path.dirname(abs));
  if (!root) return { exit: 0 };
  const rel = path.relative(root, abs).split(path.sep);
  if (rel[0] === 'target' || rel[0] === '..') return { exit: 0 };
  if (!isFile(abs)) return { exit: 0 };
  const shown = rel.join('/');

  const check = spawnSync('rustfmt', ['--edition', '2024', '--check', '-l', abs], { cwd: root, encoding: 'utf8' });
  if (check.error) {
    if (!firstTime(event?.session_id, 'no-rustfmt')) return { exit: 0 };
    return {
      exit: 0,
      stdout: JSON.stringify({ systemMessage: 'iskillo format-file: rustfmt was not found, so edited .rs files are not formatted. Install it with `rustup component add rustfmt`.' }),
    };
  }
  if (check.status === 0) return { exit: 0 };
  const listed = check.stdout.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  if (!listed.length) {
    return { exit: 2, stderr: `iskillo format-file: rustfmt could not parse ${shown}:\n${clip(check.stderr.trim())}` };
  }
  const run = spawnSync('rustfmt', ['--edition', '2024', abs], { cwd: root, encoding: 'utf8' });
  if (run.error || run.status !== 0) {
    return { exit: 2, stderr: `iskillo format-file: rustfmt failed on ${shown}:\n${clip((run.stderr ?? '').trim())}` };
  }
  const files = listed.map((p) => path.relative(root, path.resolve(root, p)).split(path.sep).join('/'));
  return {
    exit: 0,
    stdout: JSON.stringify({
      hookSpecificOutput: {
        hookEventName: 'PostToolUse',
        additionalContext: `rustfmt --edition 2024 reformatted ${files.join(', ')}. The file on disk now differs from the text just written; an Edit whose old_string includes lines rustfmt changed needs a fresh Read first.`,
      },
    }),
  };
}

function isFile(p) {
  try {
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

function clip(text) {
  return text.length <= MAX_OUTPUT ? text : `${text.slice(0, MAX_OUTPUT)}\n…`;
}

async function main() {
  const event = await readInput();
  if (!event) process.exit(0);
  const r = formatFile(event);
  if (r.stdout) process.stdout.write(`${r.stdout}\n`);
  if (r.stderr) process.stderr.write(`${r.stderr}\n`);
  process.exit(r.exit);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
