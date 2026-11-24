// PROTOTYPE: Item detail state. In memory; every change is logged with the file it would write, and undoable.
import { useState } from 'react';
import {
  HARNESSES,
  VISIBLE_PROJECTS,
  harness,
  project,
  type DetailItem,
  type HarnessId,
  type Placement,
  type ScopeState,
  type Sharing,
} from '../fixtures';

export interface Change {
  harness: HarnessId;
  text: string;
  file: string;
  sharing?: Sharing;
}

interface Snapshot {
  states: Record<HarnessId, ScopeState | null>;
  placements: Record<HarnessId, Placement>;
  uninstalled: boolean;
}

const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

function initial(item: DetailItem): Snapshot {
  const states = {} as Snapshot['states'];
  const placements = {} as Snapshot['placements'];
  for (const h of HARNESSES) {
    states[h.id] = clone(item.harnesses[h.id].state);
    placements[h.id] = clone(item.harnesses[h.id].placement);
  }
  return { states, placements, uninstalled: false };
}

export const defaultSharing = (id: HarnessId): Sharing => (harness(id).justMeFile ? 'just-me' : 'shared');

export function fileFor(item: DetailItem, id: HarnessId, scope: string, sharing?: Sharing): string {
  const h = harness(id);
  if (item.kind === 'MCP Server' && scope === 'global') return { claude: '~/.claude.json', codex: '~/.codex/config.toml', opencode: '~/.config/opencode/opencode.jsonc' }[id];
  if (scope === 'global') return h.globalSkillFile;
  const p = project(scope);
  return sharing === 'shared' || !h.justMeFile ? h.sharedFile(p) : h.justMeFile(p);
}

export function useItem(item: DetailItem) {
  const [snap, setSnap] = useState<Snapshot>(() => initial(item));
  const [history, setHistory] = useState<{ snap: Snapshot; change: Change[] }[]>([]);

  const commit = (next: Snapshot, change: Change[]) => {
    setHistory((h) => [...h, { snap, change }]);
    setSnap(next);
  };

  const effective = (id: HarnessId, scope: string): boolean | null => {
    const s = snap.states[id];
    if (!s) return null;
    if (scope === 'global') return s.global;
    // worktrees follow their repo unless they have their own exception
    const own = s.overrides[scope];
    if (own) return own.on;
    const parent = project(scope).parent;
    if (parent && s.overrides[parent]) return s.overrides[parent].on;
    return s.global;
  };

  const override = (id: HarnessId, scope: string) => snap.states[id]?.overrides[scope];

  const setOn = (id: HarnessId, scope: string, on: boolean) => {
    const h = harness(id);
    const next = clone(snap);
    const s = next.states[id]!;
    let change: Change;
    if (scope === 'global') {
      s.global = on;
      change = { harness: id, text: `${on ? 'Turned on' : 'Turned off'} in ${h.name} everywhere`, file: fileFor(item, id, 'global') };
    } else {
      const parent = project(scope).parent;
      const inherited = parent && s.overrides[parent] ? s.overrides[parent].on : s.global;
      const sharing = s.overrides[scope]?.sharing ?? defaultSharing(id);
      if (on === inherited) delete s.overrides[scope];
      else s.overrides[scope] = { on, sharing };
      change = {
        harness: id,
        text: `${on ? 'Turned on' : 'Turned off'} in ${h.name} for ${project(scope).name}`,
        file: fileFor(item, id, scope, sharing),
        sharing,
      };
    }
    commit(next, [change]);
  };

  const setSharing = (id: HarnessId, scope: string, sharing: Sharing) => {
    const next = clone(snap);
    const o = next.states[id]!.overrides[scope];
    if (!o) return;
    o.sharing = sharing;
    commit(next, [
      {
        harness: id,
        text: `Moved the ${harness(id).name} setting for ${project(scope).name} to ${sharing === 'just-me' ? 'Just me' : 'Shared via git'}`,
        file: fileFor(item, id, scope, sharing),
        sharing,
      },
    ]);
  };

  const pin = (id: HarnessId) => {
    const h = harness(id);
    const next = clone(snap);
    const was = next.placements[id];
    next.placements[id] = { kind: 'pinned', since: 'today' };
    const change: Change[] = [{ harness: id, text: `Pinned a frozen copy for ${h.name}`, file: `${h.pinFolder}${item.name}/` }];
    if (was.kind === 'native') change.push({ harness: id, text: `Stopped ${h.name} reading the Library copy, so it doesn’t see two`, file: h.globalSkillFile });
    commit(next, change);
  };

  const unpin = (id: HarnessId) => {
    const h = harness(id);
    const next = clone(snap);
    next.placements[id] = h.reads === 'native' ? { kind: 'native' } : { kind: 'linked' };
    commit(next, [{ harness: id, text: `Unpinned. ${h.name} follows the Library again`, file: `${h.pinFolder}${item.name}/` }]);
  };

  const uninstall = () => {
    const next = clone(snap);
    next.uninstalled = true;
    commit(next, uninstallImpact(item, snap).map((i) => ({ harness: i.harness ?? 'claude', text: i.text, file: i.file })));
  };

  const undo = () => {
    const last = history[history.length - 1];
    if (!last) return;
    setSnap(last.snap);
    setHistory((h) => h.slice(0, -1));
  };

  return {
    item,
    snap,
    history,
    lastChange: history[history.length - 1]?.change ?? null,
    effective,
    override,
    setOn,
    setSharing,
    pin,
    unpin,
    uninstall,
    undo,
  };
}
export type ItemApi = ReturnType<typeof useItem>;

export function pinAvailability(api: ItemApi, id: HarnessId): { can: boolean; why?: string } {
  const h = harness(id);
  const p = api.snap.placements[id];
  if (api.item.kind !== 'Skill') return { can: false, why: 'Only Skills can be pinned.' };
  if (p.kind === 'managed') return { can: false, why: `${p.by} manages this copy.` };
  if (p.kind === 'none') return { can: false, why: p.why };
  if (!h.pinFolder) return { can: false, why: h.pinUnavailableWhy };
  return { can: true };
}

export function uninstallImpact(item: DetailItem, snap: Snapshot) {
  const rows: { harness?: HarnessId; text: string; file: string }[] = [];
  if (item.kind === 'Skill') rows.push({ text: `Remove ${item.name} from your Library`, file: `~/.agents/skills/${item.name}/` });
  for (const h of HARNESSES) {
    const s = snap.states[h.id];
    const p = snap.placements[h.id];
    if (!s) continue;
    if (p.kind === 'linked') rows.push({ harness: h.id, text: `Remove the link in ${h.name}`, file: `~/.claude/skills/${item.name}` });
    if (p.kind === 'pinned') rows.push({ harness: h.id, text: `Delete the pinned copy in ${h.name} (frozen since ${p.since})`, file: `${h.pinFolder}${item.name}/` });
    if (p.kind === 'native') rows.push({ harness: h.id, text: `${h.name} stops seeing it, because it’s gone from the Library`, file: h.globalSkillFile });
    for (const [pid, o] of Object.entries(s.overrides))
      rows.push({
        harness: h.id,
        text: `Clear the ${o.on ? 'on' : 'off'} setting for ${project(pid).name}${o.sharing === 'shared' ? '. Teammates will see this change in git' : ''}`,
        file: fileFor(item, h.id, pid, o.sharing),
      });
  }
  return rows;
}

/** Plain-language one-liner per AI tool, used by variant C. */
export function sentence(api: ItemApi, id: HarnessId): string {
  const s = api.snap.states[id];
  if (!s) return 'Not available.';
  const exceptions = Object.entries(s.overrides).filter(([, o]) => o.on !== s.global);
  const names = exceptions.map(([pid]) => project(pid).name);
  const list = names.length <= 1 ? names.join('') : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
  if (!exceptions.length) return s.global ? 'On everywhere.' : 'Off everywhere.';
  return s.global ? `On everywhere except ${list}.` : `Off, except in ${list}.`;
}

export const ALL_SCOPES = ['global', ...VISIBLE_PROJECTS.map((p) => p.id)];
