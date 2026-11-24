// PROTOTYPE in-memory store. Toggles, installs, pins and uninstalls change React state only;
// nothing touches disk. Every change is logged to Activity with the files it would write and its own
// Undo, which reverses just that change (later changes stay).
import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import { HARNESS_META, INITIAL_OVERRIDES, ITEMS, PROJECTS, defaultStorage, harnessName, type HarnessId, type Item, type Override, type Overrides, type Storage } from "./fixtures";

type GlobalState = Record<string, Record<HarnessId, boolean | null>>;
type Pinned = Record<string, Partial<Record<HarnessId, string>>>; // itemId -> harness -> since
export type ScopeKey = "global" | string; // project id

export type Effective = { on: boolean | null; inherited: boolean; storage?: Storage };
export type ActivityEntry = { id: number; text: string; files: string[]; when: string; undoneAt?: string };

type Toast = { id: number; text: string; note?: string; entryId?: number };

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
  install: (item: Item, projectOn: { scope: ScopeKey; h: HarnessId; storage: Storage }[], text: string, files: string[], note?: string) => number;
  uninstall: (itemId: string, files: string[]) => void;
  activity: ActivityEntry[];
  undo: (entryId: number) => void;
  logChange: (text: string, files: string[], revert: () => void, note?: string) => number;
  /** Link another installer's skills (Orchestra) into an AI tool that can't see them. They start off there. */
  makeAvailable: (itemIds: string[], h: HarnessId) => void;
  opencodeDupesFixed: boolean;
  fixOpenCodeDupes: (onRevert?: () => void) => void;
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

const now = () => new Date().toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
const projectName = (id: string) => PROJECTS.find((p) => p.id === id)?.name ?? id;
const kindWord = (k: Item["kind"], n: number) => (n === 1 ? { skill: "skill", mcp: "MCP server", plugin: "plugin" }[k] : { skill: "skills", mcp: "MCP servers", plugin: "plugins" }[k]);

export function StoreProvider({ children }: { children: ReactNode }) {
  const [globals, setGlobals] = useState<GlobalState>(() => Object.fromEntries(ITEMS.map((i) => [i.id, { ...i.global }])));
  const [overrides, setOverrides] = useState<Overrides>(() => structuredClone(INITIAL_OVERRIDES));
  const [pinned, setPinned] = useState<Pinned>({ "skill:frontend-design": { codex: "Oct 14" } });
  const [version, setVersion] = useState(0);
  const [activity, setActivity] = useState<ActivityEntry[]>([]);
  const [toast, setToast] = useState<Toast | null>(null);
  const [opencodeDupesFixed, setDupesFixed] = useState(false);
  const seq = useRef(0);
  const reverts = useRef(new Map<number, () => void>());

  // Write one override cell (undefined removes it).
  const putOverride = (o: Overrides, scope: string, id: string, h: HarnessId, v: Override | undefined) => {
    o[scope] ??= {};
    o[scope][id] ??= {};
    if (v) o[scope][id][h] = { ...v };
    else delete o[scope][id][h];
  };

  const record = useCallback((text: string, files: string[], revert: () => void, note?: string) => {
    const id = ++seq.current;
    reverts.current.set(id, revert);
    setActivity((a) => [{ id, text, files: [...new Set(files)], when: now() }, ...a]);
    setToast({ id, text, note, entryId: id });
    return id;
  }, []);

  const undo = useCallback((entryId: number) => {
    const r = reverts.current.get(entryId);
    if (!r) return;
    r();
    reverts.current.delete(entryId);
    setActivity((a) => a.map((e) => (e.id === entryId ? { ...e, undoneAt: now() } : e)));
    setToast((t) => (t?.entryId === entryId ? null : t));
  }, []);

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
      let revert: () => void;
      if (scope === "global") {
        const prev = Object.fromEntries(ids.map((id) => [id, globals[id][h]]));
        setGlobals((g) => {
          const n = { ...g };
          for (const id of ids) n[id] = { ...n[id], [h]: on };
          return n;
        });
        revert = () =>
          setGlobals((g) => {
            const n = { ...g };
            for (const id of ids) if (n[id]) n[id] = { ...n[id], [h]: prev[id] };
            return n;
          });
      } else {
        const prev = Object.fromEntries(ids.map((id) => [id, overrides[scope]?.[id]?.[h]]));
        setOverrides((o) => {
          const n = structuredClone(o);
          for (const id of ids) putOverride(n, scope, id, h, { on, storage: n[scope]?.[id]?.[h]?.storage ?? st });
          return n;
        });
        revert = () =>
          setOverrides((o) => {
            const n = structuredClone(o);
            for (const id of ids) putOverride(n, scope, id, h, prev[id]);
            return n;
          });
      }
      const kinds = new Set(items.map((i) => i.kind));
      const what = ids.length === 1 ? items[0].name : kinds.size === 1 ? `${ids.length} ${kindWord(items[0].kind, ids.length)}` : `${ids.length} items`;
      const where = scope === "global" ? "everywhere" : `in ${projectName(scope)} (${st === "shared" ? "shared via git" : "just me"})`;
      record(`Turned ${on ? "on" : "off"} ${what} for ${harnessName(h)} ${where}.`, files, revert, HARNESS_META[h].effectNote);
    },
    [globals, overrides, record],
  );

  const setStorage = useCallback(
    (itemId: string, h: HarnessId, scope: ScopeKey, storage: Storage) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      const prev = overrides[scope]?.[itemId]?.[h];
      if (!prev) return;
      setOverrides((o) => {
        const n = structuredClone(o);
        putOverride(n, scope, itemId, h, { ...prev, storage });
        return n;
      });
      record(
        `Moved the ${harnessName(h)} setting for ${item.name} in ${projectName(scope)} to ${storage === "shared" ? "shared via git" : "just me"}.`,
        [fileFor(item, h, scope, "just-me"), fileFor(item, h, scope, "shared")],
        () => setOverrides((o) => { const n = structuredClone(o); putOverride(n, scope, itemId, h, prev); return n; }),
        HARNESS_META[h].effectNote,
      );
    },
    [overrides, record],
  );

  const resetOverride = useCallback(
    (itemId: string, h: HarnessId, scope: ScopeKey) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      const prev = overrides[scope]?.[itemId]?.[h];
      setOverrides((o) => {
        const n = structuredClone(o);
        putOverride(n, scope, itemId, h, undefined);
        return n;
      });
      record(
        `${item.name} in ${harnessName(h)} uses the Everywhere setting again in ${projectName(scope)}.`,
        [fileFor(item, h, scope, prev?.storage)],
        () => setOverrides((o) => { const n = structuredClone(o); putOverride(n, scope, itemId, h, prev); return n; }),
        HARNESS_META[h].effectNote,
      );
    },
    [overrides, record],
  );

  const pin = useCallback(
    (itemId: string, h: HarnessId) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      const m = HARNESS_META[h];
      const setPin = (v: string | undefined) => setPinned((p) => { const n = { ...p, [itemId]: { ...p[itemId] } }; if (v) n[itemId][h] = v; else delete n[itemId][h]; return n; });
      setPin("today");
      const files = [`${m.pinFolder}${item.name}/`];
      if (m.reads === "native") files.push(m.globalSkillFile);
      record(`Pinned a frozen copy of ${item.name} for ${harnessName(h)}.${m.reads === "native" ? ` ${harnessName(h)} stops reading the library copy, so it doesn't see two.` : ""}`, files, () => setPin(undefined), m.effectNote);
    },
    [record],
  );

  const unpin = useCallback(
    (itemId: string, h: HarnessId) => {
      const item = ITEMS.find((i) => i.id === itemId)!;
      const since = pinned[itemId]?.[h];
      const setPin = (v: string | undefined) => setPinned((p) => { const n = { ...p, [itemId]: { ...p[itemId] } }; if (v) n[itemId][h] = v; else delete n[itemId][h]; return n; });
      setPin(undefined);
      record(`Unpinned ${item.name}. ${harnessName(h)} follows the library again.`, [`${HARNESS_META[h].pinFolder}${item.name}/`], () => setPin(since), HARNESS_META[h].effectNote);
    },
    [pinned, record],
  );

  const install = useCallback(
    (item: Item, projectOn: { scope: ScopeKey; h: HarnessId; storage: Storage }[], text: string, files: string[], note?: string) => {
      ITEMS.unshift(item);
      setGlobals((g) => ({ ...g, [item.id]: { ...item.global } }));
      if (projectOn.length)
        setOverrides((o) => {
          const n = structuredClone(o);
          for (const po of projectOn) putOverride(n, po.scope, item.id, po.h, { on: true, storage: po.storage });
          return n;
        });
      setVersion((v) => v + 1);
      return record(text, files, () => {
        const idx = ITEMS.findIndex((i) => i.id === item.id);
        if (idx >= 0) ITEMS.splice(idx, 1);
        setOverrides((o) => { const n = structuredClone(o); for (const p of Object.keys(n)) delete n[p][item.id]; return n; });
        setVersion((v) => v + 1);
      }, note);
    },
    [record],
  );

  const uninstall = useCallback(
    (itemId: string, files: string[]) => {
      const idx = ITEMS.findIndex((i) => i.id === itemId);
      const item = ITEMS[idx];
      const prevOverrides = Object.fromEntries(Object.keys(overrides).map((p) => [p, overrides[p][itemId]]));
      const prevGlobal = globals[itemId];
      ITEMS.splice(idx, 1);
      setOverrides((o) => { const n = structuredClone(o); for (const p of Object.keys(n)) delete n[p][itemId]; return n; });
      setVersion((v) => v + 1);
      record(`Uninstalled ${item.name} from your library and every AI tool.`, files, () => {
        ITEMS.splice(Math.min(idx, ITEMS.length), 0, item);
        setGlobals((g) => ({ ...g, [itemId]: prevGlobal }));
        setOverrides((o) => { const n = structuredClone(o); for (const [p, v] of Object.entries(prevOverrides)) if (v) { n[p] ??= {}; n[p][itemId] = structuredClone(v); } return n; });
        setVersion((v) => v + 1);
      });
    },
    [globals, overrides, record],
  );

  const makeAvailable = useCallback(
    (itemIds: string[], h: HarnessId) => {
      const ids = itemIds.filter((id) => (globals[id]?.[h] ?? null) === null);
      if (!ids.length) return;
      const items = ids.map((id) => ITEMS.find((i) => i.id === id)!);
      const prevPlacement = Object.fromEntries(items.map((i) => [i.id, i.placement[h]]));
      // Items keep their initial availability in item.global (used for "can this AI tool see it"), so update it too.
      for (const i of items) { i.placement[h] = "linked-elsewhere"; i.global[h] = false; }
      setGlobals((g) => { const n = { ...g }; for (const id of ids) n[id] = { ...n[id], [h]: false }; return n; });
      setVersion((v) => v + 1);
      const m = HARNESS_META[h];
      const files = [...items.map((i) => `${m.pinFolder}${i.name} (link)`), m.globalSkillFile];
      record(
        `Made ${ids.length === 1 ? items[0].name : `${ids.length} Orchestra skills`} available in ${harnessName(h)}, kept off. Orchestra still owns and updates ${ids.length === 1 ? "it" : "them"}.`,
        files,
        () => {
          for (const i of items) { i.placement[h] = prevPlacement[i.id]; i.global[h] = null; }
          setGlobals((g) => { const n = { ...g }; for (const id of ids) if (n[id]) n[id] = { ...n[id], [h]: null }; return n; });
          setVersion((v) => v + 1);
        },
        m.effectNote,
      );
    },
    [globals, record],
  );

  const fixOpenCodeDupes = useCallback(
    (onRevert?: () => void) => {
      const only = ITEMS.filter((i) => i.kind === "skill" && i.placement.claude !== "linked" && i.global.opencode !== null);
      setDupesFixed(true);
      record(
        `Fixed duplicates in OpenCode: linked ${only.length} skills into OpenCode's own skills folder, then stopped OpenCode reading Claude Code's skills folder. Nothing was turned off.`,
        [`~/.config/opencode/skills/ (${only.length} links)`, HARNESS_META.opencode.globalSkillFile],
        () => { setDupesFixed(false); onRevert?.(); },
        HARNESS_META.opencode.effectNote,
      );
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
      undo,
      logChange: record,
      makeAvailable,
      opencodeDupesFixed,
      fixOpenCodeDupes,
      toast,
      dismissToast: () => setToast(null),
      notify: (text) => setToast({ id: ++seq.current, text }),
    }),
    [version, get, set, setStorage, resetOverride, pinned, pin, unpin, install, uninstall, activity, undo, record, makeAvailable, opencodeDupesFixed, fixOpenCodeDupes, toast],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStore() {
  const s = useContext(Ctx);
  if (!s) throw new Error("no store");
  return s;
}
