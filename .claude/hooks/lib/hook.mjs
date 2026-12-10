// Shared helpers for the hook scripts: reading the hook input, finding the
// iskillo checkout, and "warn once per session" markers in the temp folder.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** True the first time it's called for this session and key. */
export function firstTime(sessionId, key) {
  const session = String(sessionId ?? 'unknown-session').replace(/[^A-Za-z0-9_.-]/g, '_');
  const dir = path.join(process.env.ISKILLO_HOOKS_STATE_DIR || path.join(os.tmpdir(), 'iskillo-claude-hooks'));
  const marker = path.join(dir, `${session}.${key}`);
  try {
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(marker, '', { flag: 'wx' });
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
