import { createContext, useCallback, useContext, useEffect, useState } from "react";
import { checkItemUpdates, inDesktopApp, itemUpdates, onItemUpdatesChanged, onSetupChanged, type ItemUpdate, type ItemUpdates } from "./bridge/core";

/** The last Item Update check, as the page reads it. */
export type LoadedUpdates =
  | { state: "loading" }
  | { state: "outside-desktop-app" }
  | { state: "found"; updates: ItemUpdates | null; checking: boolean; failure: string | null };

/**
 * The last Item Update check's results, read again when a background check
 * keeps new ones or the setup changes (an update taken outside iskillo makes a
 * result stale). `checkNow` asks GitHub; the page never waits for it.
 */
export function useItemUpdates(): [LoadedUpdates, () => void] {
  const [loaded, setLoaded] = useState<LoadedUpdates>({ state: "loading" });
  useEffect(() => {
    if (!inDesktopApp()) {
      setLoaded({ state: "outside-desktop-app" });
      return;
    }
    let live = true;
    const read = () =>
      itemUpdates().then(
        (updates) => live && setLoaded((now) => ({ state: "found", updates, checking: now.state === "found" && now.checking, failure: null })),
        (reason) => live && setLoaded({ state: "found", updates: null, checking: false, failure: String(reason) }),
      );
    void read();
    const stops = [onItemUpdatesChanged(read), onSetupChanged(read)];
    return () => {
      live = false;
      for (const stop of stops) void stop.then((f) => f());
    };
  }, []);
  const checkNow = useCallback(() => {
    setLoaded((now) => (now.state === "found" ? { ...now, checking: true, failure: null } : now));
    checkItemUpdates().then(
      (updates) => setLoaded({ state: "found", updates, checking: false, failure: null }),
      (reason) => setLoaded((now) => (now.state === "found" ? { ...now, checking: false, failure: String(reason) } : now)),
    );
  }, []);
  return [loaded, checkNow];
}

/** The ids of every My setup row with an update available. */
export function availableIds(updates: ItemUpdates | null): ReadonlySet<string> {
  const ids = new Set<string>();
  for (const update of updates?.items ?? []) if (update.state.state === "available") for (const id of update.itemIds ?? []) ids.add(id);
  return ids;
}

/** The name people know an item by: a skill's folder name, a plugin's name without its marketplace. */
export function updateName(update: ItemUpdate): string {
  return update.item.kind === "skill" ? update.item.name : update.item.key.slice(0, update.item.key.lastIndexOf("@") > 0 ? update.item.key.lastIndexOf("@") : undefined);
}

/** The My setup rows with an update available, for their "Update available" marker. */
export const AvailableUpdatesContext = createContext<ReadonlySet<string>>(new Set());

/** Whether the row `id` has an update available. */
export function useUpdateAvailable(id: string): boolean {
  return useContext(AvailableUpdatesContext).has(id);
}
