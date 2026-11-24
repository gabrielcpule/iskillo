// PROTOTYPE in-memory store. Toggles, installs, pins and uninstalls change React state only;
// nothing touches disk. Every change is one snapshot, so Undo is uniform, and it's logged to Activity
// with the files it would write.
import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import { HARNESS_META, INITIAL_OVERRIDES, ITEMS, PROJECTS, defaultStorage, harnessName, type HarnessId, type Item, type Overrides, type Storage } from "./fixtures";

type GlobalState = Record<string, Record<HarnessId, boolean | null>>;
type Pinned = Record<string, Partial<Record<HarnessId, string>>>; // itemId -> harness -> since
export type ScopeKey = "global" | string; // project id

export type Effective = { on: boolean | null; inherited: boolean; storage?: Storage };
export type ActivityEntry = { id: number; text: string; files: string[]; when: string };

type Toast = { id: number; text: string; note?: string; undo?: () => void };

type Snapshot = { globals: GlobalState; overrides: Overrides; items: Item[]; pinned: Pinned };

type Store = {
  items: Item[];
  version: number;
  get: (itemId: string, h: HarnessId, scope: ScopeKey) => Effective;
  set: (itemIds: string[], h: HarnessId, scope: ScopeKey, on: boolean, storage?: Storage) => void;
  setStorage: (itemId: string, h: HarnessId, scope: ScopeKey, storage: Storage) => void;
  resetOverride: (itemId: string, h: HarnessId, scope: ScopeKey) => void;
  pinnedSince: (itemId: string, h: HarnessId) => string | undefined;
  pin: (itemId: string, h: HarnessId) => void;
  unpin: (itemId: string, h: HarnessId) => void;
  install: (item: Item, projectOn: { scope: ScopeKey; h: HarnessId; storage: Storage }[], text: string, files: string[], note?: string) => () => void;
  uninstall: (itemId: string, files: string[]) => void;
  activity: ActivityEntry[];
  toast: Toast | null;
  dismissToast: () => void;
  notify: (text: string) => void;
};

const Ctx = createContext<Store | null>(null);

export function fileFor(item: Item, h: HarnessId, scope: ScopeKey, storage?: Storage) {
  const m = HARNESS_META[h];
  if (scope === "global") return item.kind === "mcp" ? m.mcpFile : m.globalSkillFile;
  const p = PROJECTS.find((x) => x.id === scope)!;
  return storage === "shared" || !m.justMe ? m.sharedFile(p.path) : m.justMe(p.path);
}

const now = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

export function StoreProvider({ children }: { children: ReactNode }) {
  const [globals, setGlobals] = useState<GlobalState>(() => Object.fromEntries(ITEMS.map((i) => [i.id, { ...i.global }])));
  const [overrides, setOverrides] = useState<Overrides>(() => structuredClone(INITIAL_OVERRIDES));
  const [pinned, setPinned] = useState<Pinned>({ "skill:frontend-design": { codex: "Oct 14" } });
  const [version, setVersion] = useState(0);
  const [activity, setActivity] = useState<ActivityEntry[]>([]);
  const [toast, setToast] = useState<Toast | null>(null);
  const seq = useRef(0);
  const snapRef = useRef<Snapshot>({ globals, overrides, items: ITEMS.slice(), pinned });
  snapRef.current = { globals, overrides, items: ITEMS.slice(), pinned };

  const restore = useCallback((s: Snapshot) => {
    ITEMS.splice(0, ITEMS.length, ...s.items);
    setGlobals(s.globals);
    setOverrides(s.overrides);
    setPinned(s.pinned);
    setVersion((v) => v + 1);
  }, []);

  // One change: remember the state before, log it, and offer Undo.
  const record = useCallback(
    (text: string, files: string[], note?: string) => {
      const before = structuredClone({ ...snapRef.current, items: [] as Item[] });
      before.items = snapRef.current.items;
      const id = ++seq.current;
      setActivity((a) => [{ id, text, files: [...new Set(files)], when: now() }, ...a]);
      const undo = () => {
        restore(before);
        setActivity((a) => [{ id: ++seq.current, text: `Undid: ${text}`, files: [...new Set(files)], when: now() }, ...a]);
        setToast(null);
      };
      setToast({ id, text, note, undo });
      return undo;
    },
    [restore],
  );

  const get = useCallback(
    (itemId: string, h: HarnessId, scope: ScopeKey): Effective => {
      const g = globals[itemId]?.[h] ?? null;
      if (scope === "global" || g === null) return { on: g, inherited: false };
      const o = overrides[scope]?.[itemId]?.[h];
      return o ? { on: o.on, inherited: false, storage: o.storage } : { on: g, inherited: true };
    },
    [globals, overrides],
  );

  const set = useCallback(
    (itemIds: string[], h: HarnessId, scope: ScopeKey, on: boolean, storage?: Storage) => {
      const ids = itemIds.filter((id) => (globals[id]?.[h] ?? null) !== null);
      if (!ids.length) return;
      const st = storage ?? defaultStorage(h);
      const items = ids.map((id) => ITEMS.find((i) => i.id === id)!);
      const files = items.map((i) => fileFor(i, h, scope, scope === "global" ? undefined : overrides[scope]?.[i.id]?.[h]?.storage ?? st));
      if (scope === "global") {
        setGlobals((g) => {
          const n = { ...g };
          for (const id of ids) n[id] = { ...n[id], [h]: on };
          return n;
        });
      } else {
        setOverrides((o) => {
          const n = structuredClone(o);
          n[scope] ??= {};
          for (const id of ids) {
            n[scope][id] ??= {};
            const keep = n[scope][id][h]?.storage;
            n[scope][id][h] = { on, storage: keep ?? st };
          }
          return n;
        });
      }
      const kinds = new Set(items.map((i) => i.kind));
      const kindWord = kinds.size === 1 ? { skill: "Skills", mcp: "MCP Servers", plugin: "Plugins" }[[...kinds][0]] : "items";
      const what = ids.length === 1 ? items[0].name : `${ids.length} ${kindWord}`;
      const where = scope === "global" ? "everywhere" : `in ${PROJECTS.find((p) => p.id === scope)?.name} (${st === "shared" ? "Shared via git" : "Just me"})`;
      record(`Turned ${on ? "on" : "off"} ${what} for ${harnessName(h)} ${where}.`, files, HARNESS_META[h].effectNote);
    },
    [globals, overrides, record],
  );

  const setStorage = useCallback(
    (itemId: string, h: HarnessId, scope: ScopeKey, storage: Storage) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      setOverrides((o) => {
        const n = structuredClone(o);
        const cur = n[scope]?.[itemId]?.[h];
        if (cur) cur.storage = storage;
        return n;
      });
      record(`Moved the ${harnessName(h)} setting for ${item.name} in ${PROJECTS.find((p) => p.id === scope)?.name} to ${storage === "shared" ? "Shared via git" : "Just me"}.`, [fileFor(item, h, scope, "just-me"), fileFor(item, h, scope, "shared")], HARNESS_META[h].effectNote);
    },
    [record],
  );

  const resetOverride = useCallback(
    (itemId: string, h: HarnessId, scope: ScopeKey) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      const st = overrides[scope]?.[itemId]?.[h]?.storage;
      setOverrides((o) => {
        const n = structuredClone(o);
        if (n[scope]?.[itemId]) delete n[scope][itemId][h];
        return n;
      });
      record(`${item.name} in ${harnessName(h)} now follows Everywhere in ${PROJECTS.find((p) => p.id === scope)?.name}.`, [fileFor(item, h, scope, st)], HARNESS_META[h].effectNote);
    },
    [overrides, record],
  );

  const pin = useCallback(
    (itemId: string, h: HarnessId) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      const m = HARNESS_META[h];
      setPinned((p) => ({ ...p, [itemId]: { ...p[itemId], [h]: "today" } }));
      const files = [`${m.pinFolder}${item.name}/`];
      if (m.reads === "native") files.push(m.globalSkillFile);
      record(`Pinned a frozen copy of ${item.name} for ${harnessName(h)}.${m.reads === "native" ? ` ${harnessName(h)} stops reading the Library copy, so it doesn't see two.` : ""}`, files, m.effectNote);
    },
    [record],
  );

  const unpin = useCallback(
    (itemId: string, h: HarnessId) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      setPinned((p) => {
        const n = { ...p, [itemId]: { ...p[itemId] } };
        delete n[itemId][h];
        return n;
      });
      record(`Unpinned ${item.name}. ${harnessName(h)} follows the Library again.`, [`${HARNESS_META[h].pinFolder}${item.name}/`], HARNESS_META[h].effectNote);
    },
    [record],
  );

  const install = useCallback(
    (item: Item, projectOn: { scope: ScopeKey; h: HarnessId; storage: Storage }[], text: string, files: string[], note?: string) => {
      ITEMS.unshift(item);
      setGlobals((g) => ({ ...g, [item.id]: { ...item.global } }));
      if (projectOn.length)
        setOverrides((o) => {
          const n = structuredClone(o);
          for (const po of projectOn) {
            n[po.scope] ??= {};
            n[po.scope][item.id] ??= {};
            n[po.scope][item.id][po.h] = { on: true, storage: po.storage };
          }
          return n;
        });
      setVersion((v) => v + 1);
      return record(text, files, note);
    },
    [record],
  );

  const uninstall = useCallback(
    (itemId: string, files: string[]) => {
      const idx = ITEMS.findIndex((i) => i.id === itemId);
      const item = ITEMS[idx];
      record(`Uninstalled ${item.name} from your Library and every AI tool.`, files);
      ITEMS.splice(idx, 1);
      setOverrides((o) => {
        const n = structuredClone(o);
        for (const p of Object.keys(n)) delete n[p][itemId];
        return n;
      });
      setVersion((v) => v + 1);
    },
    [record],
  );

  const value = useMemo<Store>(
    () => ({
      items: ITEMS,
      version,
      get,
      set,
      setStorage,
      resetOverride,
      pinnedSince: (id, h) => pinned[id]?.[h],
      pin,
      unpin,
      install,
      uninstall,
      activity,
      toast,
      dismissToast: () => setToast(null),
      notify: (text) => setToast({ id: ++seq.current, text }),
    }),
    [version, get, set, setStorage, resetOverride, pinned, pin, unpin, install, uninstall, activity, toast],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStore() {
  const s = useContext(Ctx);
  if (!s) throw new Error("no store");
  return s;
}
