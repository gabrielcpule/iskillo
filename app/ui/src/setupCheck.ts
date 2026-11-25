// Check my setup's latest result, kept for the whole session so Home and the
// first-launch walkthrough share one run. Home asks for it on its first
// visit; "Check again", and any change or outside edit while Home is open,
// run it again. Reading only: the check itself never changes anything.
import { useCallback, useEffect, useState } from "react";
import { checkSetup, type SetupCheck } from "./bridge/core";

export type CheckState =
  | { state: "idle" }
  | { state: "running"; previous: SetupCheck | null }
  | { state: "done"; check: SetupCheck }
  | { state: "outside-desktop-app" }
  | { state: "failed"; reason: string; previous: SetupCheck | null };

let latest: CheckState = { state: "idle" };
let running: Promise<void> | null = null;
const listeners = new Set<(state: CheckState) => void>();

function set(state: CheckState) {
  latest = state;
  for (const listener of listeners) listener(state);
}

function previousOf(state: CheckState): SetupCheck | null {
  if (state.state === "done") return state.check;
  if (state.state === "running" || state.state === "failed") return state.previous;
  return null;
}

/** Runs Check my setup now (once at a time) and shares the result. */
export function runSetupCheck(): Promise<void> {
  if (running) return running;
  set({ state: "running", previous: previousOf(latest) });
  running = checkSetup()
    .then(
      (check) => set(check ? { state: "done", check } : { state: "outside-desktop-app" }),
      (error: unknown) => set({ state: "failed", reason: String(error), previous: previousOf(latest) }),
    )
    .finally(() => {
      running = null;
    });
  return running;
}

/**
 * The shared check result. With `autoRun`, runs it when nothing has run yet
 * this session.
 */
export function useSetupCheck(autoRun = false): { check: CheckState; run: () => Promise<void> } {
  const [check, setCheck] = useState<CheckState>(latest);
  useEffect(() => {
    listeners.add(setCheck);
    setCheck(latest);
    if (autoRun && latest.state === "idle") void runSetupCheck();
    return () => {
      listeners.delete(setCheck);
    };
  }, [autoRun]);
  const run = useCallback(() => runSetupCheck(), []);
  return { check, run };
}

/** The findings to show for a state: the latest result, or the one before while it runs again. */
export function findingsOf(state: CheckState): SetupCheck | null {
  return previousOf(state);
}
