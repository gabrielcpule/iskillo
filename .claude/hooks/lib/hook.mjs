// Shared helpers for the hook scripts: reading the hook input, finding the
// iskillo checkout, and "warn once per session" markers in the temp folder.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

function markerPath(sessionId, key) {
  const clean = (v) => String(v).replace(/[^A-Za-z0-9_.-]/g, '_');
  const dir = process.env.ISKILLO_HOOKS_STATE_DIR || path.join(os.tmpdir(), 'iskillo-claude-hooks');
  return { dir, file: path.join(dir, `${clean(sessionId ?? 'unknown-session')}.${clean(key)}`) };
}

/** True the first time it's called for this session and key. */
export function firstTime(sessionId, key) {
  const { dir, file } = markerPath(sessionId, key);
  try {
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(file, '', { flag: 'wx' });
    return true;
  } catch (e) {
    return e?.code !== 'EEXIST';
  }
}

/** True when firstTime(sessionId, key) has already been called. */
export function seen(sessionId, key) {
  return fs.existsSync(markerPath(sessionId, key).file);
}

/** Reads the hook's JSON input from stdin; null when it isn't JSON. */
export async function readInput() {
  let input = '';
  for await (const chunk of process.stdin) input += chunk;
  try {
    return JSON.parse(input);
  } catch {
    return null;
  }
}

/** Walks up from `start` to the iskillo checkout holding it, or null. */
export function iskilloRoot(start) {
  let dir = path.resolve(start);
  for (;;) {
    if (fs.existsSync(path.join(dir, 'crates', 'iskillo-core', 'Cargo.toml'))) return dir;
    const parent = path.dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

/** A small per-session state value, or null. */
export function readState(sessionId, key) {
  try {
    return fs.readFileSync(markerPath(sessionId, key).file, 'utf8');
  } catch {
    return null;
  }
}

export function writeState(sessionId, key, value) {
  const { dir, file } = markerPath(sessionId, key);
  try {
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(file, value);
  } catch {
    // Without state the hooks only check more often.
  }
}

// Error output without quoted source: settings and code can hold secrets
// (#51), and these messages end up in Claude's context and transcripts.

/** Text up to the first quote or backtick, where compilers start quoting code. */
function beforeQuote(text) {
  const cut = text.search(/[`'"]/);
  return (cut === -1 ? text : text.slice(0, cut)).trimEnd();
}

/**
 * rustfmt's errors as their `error:` lines (cut before any quoted token) and
 * `-->` locations, without the source excerpt lines.
 */
export function rustfmtErrors(stderr, root) {
  const out = [];
  for (const line of stderr.split(/\r?\n/)) {
    const loc = /^\s*-->\s+(.+)$/.exec(line);
    if (loc) {
      const where = loc[1].trim();
      out.push(`  --> ${path.isAbsolute(where.replace(/:\d+:\d+$/, '')) ? path.relative(root, where).split(path.sep).join('/') : where}`);
    } else if (/^(error|warning)(\[[A-Z0-9]+\])?:/.test(line)) {
      out.push(beforeQuote(line));
    }
  }
  return out.length ? out.slice(0, 40).join('\n') : 'rustfmt failed without an error line to show.';
}

/** tsc's errors as `file(line,col): error TSnnnn: <message cut before any quote>`. */
export function tscErrors(output) {
  const out = [];
  for (const line of output.split(/\r?\n/)) {
    if (/^.+\(\d+,\d+\): error TS\d+/.test(line) || /^error TS\d+/.test(line)) out.push(beforeQuote(line));
  }
  if (!out.length) return 'tsc failed without an error line to show.';
  return out.length > 30 ? `${out.slice(0, 30).join('\n')}\n… and ${out.length - 30} more` : out.join('\n');
}
