// Check my setup's latest result, kept for the whole session so Home and the
// first-launch walkthrough share one run. It runs on Home's first visit, when
// the setup has changed since (a change, an undo or an outside edit), and on
// "Check again". The check itself only reads.
import { useEffect, useState } from "react";
import { checkSetup, type SetupCheck, type SetupProgress } from "./bridge/core";

export type CheckState = {
  /** A run is under way. */
  running: boolean;
  /** The latest result, kept while a newer run is under way. */
  check: SetupCheck | null;
  /** Why the latest run failed. */
  failed: string | null;
  /** Nothing to ask outside the desktop app. */
  outsideDesktopApp: boolean;
  /** How far the run under way has got, as the core says; null until it says. */
  progress: SetupProgress | null;
  /** When the run under way started (ms since the epoch), for how long it's taken. */
  startedAt: number | null;
  /** The run under way is another one, because the setup changed (or "Check again" was asked) while the one before ran. */
  again: boolean;
};

let latest: CheckState = { running: false, check: null, failed: null, outsideDesktopApp: false, progress: null, startedAt: null, again: false };
/** The setup's version (see changes.tsx) the latest run started at. */
let checkedAt: number | null = null;
let run: Promise<void> | null = null;
let again = false;
/** Counts runs, so word from an earlier one arriving late is left out. */
let runs = 0;
const listeners = new Set<(state: CheckState) => void>();

function set(next: Partial<CheckState>) {
  latest = { ...latest, ...next };
  for (const listener of listeners) listener(latest);
}

async function checkOnce() {
  const thisRun = ++runs;
  try {
    const check = await checkSetup((progress) => {
      if (thisRun === runs && latest.running) set({ progress });
    });
    set(check ? { check, failed: null, outsideDesktopApp: false } : { check: null, failed: null, outsideDesktopApp: true });
  } catch (error) {
    // The earlier result may no longer be true.
    set({ check: null, failed: error instanceof Error ? error.message : String(error) });
  }
}

/**
 * Runs the check, one run at a time: asked for during a run, it runs once
 * more after it. Each result is shown as soon as it arrives; the run after
 * it replaces it only once that one is done.
 */
function runCheck(version: number): Promise<void> {
  checkedAt = version;
  if (run) {
    again = true;
    return run;
  }
  run = (async () => {
    let first = true;
    do {
      again = false;
      set({ running: true, progress: null, startedAt: Date.now(), again: !first });
      first = false;
      await checkOnce();
    } while (again);
    run = null;
    set({ running: false, progress: null, startedAt: null, again: false });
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
