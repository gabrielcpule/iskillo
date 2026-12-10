// Shared helpers for the hook scripts: reading the hook input, finding the
// iskillo checkout, and "warn once per session" markers in the temp folder.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const NOFOLLOW = fs.constants.O_NOFOLLOW ?? 0;

/**
 * The folder for the hooks' markers and state, or null when it can't be used.
 * By default `iskillo-claude-hooks-<uid>` in $XDG_RUNTIME_DIR or the system
 * temp folder, created owner-only (0700). It is refused when it is a link or
 * a non-folder, or (where the OS has user ids) owned by another user; the
 * hooks then keep no state and fail open.
 */
export function stateDir() {
  const id = typeof process.getuid === 'function' ? process.getuid() : os.userInfo().username;
  const dir = process.env.ISKILLO_HOOKS_STATE_DIR || path.join(process.env.XDG_RUNTIME_DIR || os.tmpdir(), `iskillo-claude-hooks-${id}`);
  try {
    fs.mkdirSync(dir, { mode: 0o700 });
  } catch (e) {
    if (e?.code !== 'EEXIST') return null;
  }
  try {
    const st = fs.lstatSync(dir);
    if (!st.isDirectory()) return null;
    if (typeof process.getuid === 'function' && st.uid !== process.getuid()) return null;
    if (process.platform !== 'win32' && (st.mode & 0o077) !== 0) fs.chmodSync(dir, 0o700);
    return dir;
  } catch {
    return null;
  }
}

function markerFile(sessionId, key) {
  const clean = (v) => String(v).replace(/[^A-Za-z0-9_.-]/g, '_');
  const dir = stateDir();
  return dir ? path.join(dir, `${clean(sessionId ?? 'unknown-session')}.${clean(key)}`) : null;
}

/**
 * True the first time it's called for this session and key, and whenever
 * the marker can't be written (so a warning repeats rather than vanishes).
 */
export function firstTime(sessionId, key) {
  const file = markerFile(sessionId, key);
  if (!file) return true;
  try {
    // O_EXCL never follows a link at the marker's place.
    fs.closeSync(fs.openSync(file, fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_EXCL, 0o600));
    return true;
  } catch (e) {
    return e?.code !== 'EEXIST';
  }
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

/** A small per-session state value, or null (none, or it can't be read). */
export function readState(sessionId, key) {
  const file = markerFile(sessionId, key);
  if (!file) return null;
  try {
    const fd = fs.openSync(file, fs.constants.O_RDONLY | NOFOLLOW);
    try {
      return fs.readFileSync(fd, 'utf8');
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return null;
  }
}

/** Saves a state value without following a link; false when it couldn't. */
export function writeState(sessionId, key, value) {
  const file = markerFile(sessionId, key);
  if (!file) return false;
  try {
    const fd = fs.openSync(file, fs.constants.O_WRONLY | fs.constants.O_CREAT | fs.constants.O_TRUNC | NOFOLLOW, 0o600);
    try {
      fs.writeSync(fd, value);
    } finally {
      fs.closeSync(fd);
    }
    return true;
  } catch {
    return false;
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
