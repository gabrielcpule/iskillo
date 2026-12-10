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
