// Check my setup's latest result, kept for the whole session so Home and the
// first-launch walkthrough share one run. It runs on Home's first visit, when
// the setup has changed since (a change, an undo or an outside edit), and on
// "Check again". The check itself only reads.
import { useEffect, useState } from "react";
import { checkSetup, type SetupCheck } from "./bridge/core";

export type CheckState = {
  /** A run is under way. */
  running: boolean;
  /** The latest result, kept while a newer run is under way. */
  check: SetupCheck | null;
  /** Why the latest run failed. */
  failed: string | null;
  /** Nothing to ask outside the desktop app. */
  outsideDesktopApp: boolean;
};

let latest: CheckState = { running: false, check: null, failed: null, outsideDesktopApp: false };
/** The setup's version (see changes.tsx) the latest run started at. */
let checkedAt: number | null = null;
let run: Promise<void> | null = null;
let again = false;
const listeners = new Set<(state: CheckState) => void>();

function set(next: Partial<CheckState>) {
  latest = { ...latest, ...next };
  for (const listener of listeners) listener(latest);
}

async function checkOnce() {
  try {
    const check = await checkSetup();
    set(check ? { check, failed: null, outsideDesktopApp: false } : { check: null, failed: null, outsideDesktopApp: true });
  } catch (error) {
    // The earlier result may no longer be true.
    set({ check: null, failed: error instanceof Error ? error.message : String(error) });
  }
}

/** Runs the check, one run at a time: asked for during a run, it runs once more after it. */
function runCheck(version: number): Promise<void> {
  checkedAt = version;
  if (run) {
    again = true;
    return run;
  }
  set({ running: true });
  run = (async () => {
    do {
      again = false;
      await checkOnce();
    } while (again);
    run = null;
    set({ running: false });
  })();
  return run;
}

/**
 * The shared check's latest result, from wherever it last ran. Runs it only
 * while `wanted` (such as My setup's "Has findings" filter), when nothing has
 * run yet or `version` (the setup's) moved on.
 */
export function useSetupCheckWhen(version: number, wanted: boolean): CheckState {
  const [state, setState] = useState(latest);
  useEffect(() => {
    listeners.add(setState);
    if (wanted && checkedAt !== version) void runCheck(version);
    setState(latest);
    return () => {
      listeners.delete(setState);
    };
  }, [version, wanted]);
  return state;
}

/** The shared check, run when nothing has run yet or `version` (the setup's) moved on. */
export function useSetupCheck(version: number): CheckState & { checkAgain: () => Promise<void> } {
  const [state, setState] = useState(latest);
  useEffect(() => {
    listeners.add(setState);
    if (checkedAt !== version) void runCheck(version);
    setState(latest);
    return () => {
      listeners.delete(setState);
    };
  }, [version]);
  return { ...state, checkAgain: () => runCheck(version) };
}
