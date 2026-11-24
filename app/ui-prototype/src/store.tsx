// PROTOTYPE in-memory store. Toggles change React state only; nothing touches disk.
import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import { INITIAL_OVERRIDES, ITEMS, harnessName, type HarnessId, type Item, type Overrides, type Storage } from "./fixtures";

type GlobalState = Record<string, Record<HarnessId, boolean | null>>;
export type ScopeKey = "global" | string; // project id

export type Effective = { on: boolean | null; inherited: boolean; storage?: Storage };

type Toast = { id: number; text: string; undo?: () => void };

type Store = {
  items: Item[];
  get: (itemId: string, h: HarnessId, scope: ScopeKey) => Effective;
  set: (itemIds: string[], h: HarnessId, scope: ScopeKey, on: boolean, storage?: Storage) => void;
  resetOverride: (itemId: string, h: HarnessId, scope: ScopeKey) => void;
  toast: Toast | null;
  dismissToast: () => void;
  notify: (text: string) => void;
};

const Ctx = createContext<Store | null>(null);

export function StoreProvider({ children }: { children: ReactNode }) {
  const [globals, setGlobals] = useState<GlobalState>(() => Object.fromEntries(ITEMS.map((i) => [i.id, { ...i.global }])));
  const [overrides, setOverrides] = useState<Overrides>(() => structuredClone(INITIAL_OVERRIDES));
  const [toast, setToast] = useState<Toast | null>(null);
  const seq = useRef(0);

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
    (itemIds: string[], h: HarnessId, scope: ScopeKey, on: boolean, storage: Storage = "just-me") => {
      const prevG = globals;
      const prevO = overrides;
      const ids = itemIds.filter((id) => (globals[id]?.[h] ?? null) !== null);
      if (!ids.length) return;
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
            n[scope][id][h] = { on, storage };
          }
          return n;
        });
      }
      const kinds = new Set(ids.map((id) => ITEMS.find((i) => i.id === id)!.kind));
      const kindWord = kinds.size === 1 ? { skill: "Skills", mcp: "MCP Servers", plugin: "Plugins" }[[...kinds][0]] : "items";
      const what = ids.length === 1 ? ITEMS.find((i) => i.id === ids[0])!.name : `${ids.length} ${kindWord}`;
      const where = scope === "global" ? "everywhere" : `in this Project (${storage === "shared" ? "Shared via git" : "Just me"})`;
      setToast({
        id: ++seq.current,
        text: `Turned ${on ? "on" : "off"} ${what} for ${harnessName(h)} ${where}. Takes effect in new ${harnessName(h)} sessions.`,
        undo: () => {
          setGlobals(prevG);
          setOverrides(prevO);
          setToast(null);
        },
      });
    },
    [globals, overrides],
  );

  const resetOverride = useCallback((itemId: string, h: HarnessId, scope: ScopeKey) => {
    setOverrides((o) => {
      const n = structuredClone(o);
      if (n[scope]?.[itemId]) delete n[scope][itemId][h];
      return n;
    });
  }, []);

  const value = useMemo<Store>(
    () => ({
      items: ITEMS,
      get,
      set,
      resetOverride,
      toast,
      dismissToast: () => setToast(null),
      notify: (text) => setToast({ id: ++seq.current, text }),
    }),
    [get, set, resetOverride, toast],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStore() {
  const s = useContext(Ctx);
  if (!s) throw new Error("no store");
  return s;
}
