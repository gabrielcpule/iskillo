// Changes the user makes from any page: turning an item on or off (everywhere
// or in one project), "Use Everywhere setting", and undoing an Activity
// entry. Each goes through the core (plan, then the safe-write pipeline).
// Afterwards `version` moves on so pages that show the setup or Activity read
// it again, and a toast says what happened, with Undo. `version` also moves
// on when the app's file watcher notices an outside edit.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { fixSetupFinding, followEverywhere as followEverywhereSetting, onSetupChanged, setMcpState, setSkillState, undoActivity, type ActivityEntry, type Sharing, type Step, type TurnFailure } from "./bridge/core";
import { copy } from "./copy";
import type { HarnessId } from "./harness";

/** What the toast shows: a change (with Undo), an undo, or a failure. */
type NewToast = { kind: "changed"; entry: ActivityEntry } | { kind: "undone"; text: string } | { kind: "failed"; text: string };
export type ToastMessage = NewToast & { id: number };

type Changes = {
  /** Moves on after every change or undo, and when the setup changed outside iskillo. */
  version: number;
  toast: ToastMessage | null;
  /**
   * Turns `itemId` on or off in `harness`, everywhere or in the project in
   * `project` (saved as `sharing`, or the AI tool's default way there).
   * `from` is the control that asked, so focus can go back to it after the
   * toast's Undo. Resolves when done.
   */
  turn: (itemId: string, harness: HarnessId, on: boolean, from?: HTMLElement | null, project?: string | null, sharing?: Sharing | null) => Promise<void>;
  /** Like `turn`, for the MCP server `itemId`. */
  turnMcp: (itemId: string, harness: HarnessId, on: boolean, from?: HTMLElement | null, project?: string | null, sharing?: Sharing | null) => Promise<void>;
  /** Drops the project's own setting for `itemId` in `harness`. Resolves when done. */
  followEverywhere: (itemId: string, harness: HarnessId, project: string, from?: HTMLElement | null) => Promise<void>;
  /**
   * Makes the fix a Check my setup finding offers. Resolves with the Activity
   * entry, or rejects with the reason in words. The walkthrough shows both in
   * its own toast, since the page's is out of reach behind a dialog.
   */
  fixSetup: (findingId: string) => Promise<ActivityEntry>;
  /**
   * Undoes Activity entry `id`. Resolves with the entry, or rejects with the
   * reason (also shown in the toast when `fromToast`). `quiet` leaves the
   * page's toast alone.
   */
  undo: (id: number, fromToast?: boolean, quiet?: boolean) => Promise<ActivityEntry>;
  dismissToast: () => void;
};

const ChangesContext = createContext<Changes | null>(null);

export function ChangesProvider({ children }: { children: ReactNode }) {
  const [version, setVersion] = useState(0);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const seq = useRef(0);
  const origins = useRef(new Map<number, HTMLElement>());

  const show = useCallback((message: NewToast) => {
    seq.current += 1;
    setToast({ ...message, id: seq.current });
  }, []);

  const run = useCallback(
    async (change: () => Promise<ActivityEntry>, from?: HTMLElement | null) => {
      try {
        const entry = await change();
        if (from) origins.current.set(entry.id, from);
        setVersion((v) => v + 1);
        show({ kind: "changed", entry });
      } catch (error) {
        // Read the setup again either way: after an outside edit, this shows its current state.
        setVersion((v) => v + 1);
        show({ kind: "failed", text: turnFailureWords(error as TurnFailure) });
      }
    },
    [show],
  );

  const turn = useCallback<Changes["turn"]>(
    (itemId, harness, on, from, project, sharing) => run(() => setSkillState(itemId, harness, on, project ?? null, sharing ?? null), from),
    [run],
  );

  const turnMcp = useCallback<Changes["turnMcp"]>(
    (itemId, harness, on, from, project, sharing) => run(() => setMcpState(itemId, harness, on, project ?? null, sharing ?? null), from),
    [run],
  );

  const followEverywhere = useCallback<Changes["followEverywhere"]>(
    (itemId, harness, project, from) => run(() => followEverywhereSetting(itemId, harness, project), from),
    [run],
  );

  const fixSetup = useCallback<Changes["fixSetup"]>(async (findingId) => {
    try {
      return await fixSetupFinding(findingId);
    } catch (error) {
      throw new Error(turnFailureWords(error as TurnFailure));
    } finally {
      setVersion((v) => v + 1);
    }
  }, []);

  // The app's file watcher: another installer or a hand edit changed an AI
  // tool's files, so pages that show the setup read it again, in place.
  useEffect(() => {
    let stop: (() => void) | null = null;
    let current = true;
    onSetupChanged(() => setVersion((v) => v + 1)).then(
      (unlisten) => (current ? (stop = unlisten) : unlisten()),
      () => undefined,
    );
    return () => {
      current = false;
      stop?.();
    };
  }, []);

  const undo = useCallback<Changes["undo"]>(
    async (id, fromToast, quiet) => {
      try {
        const entry = await undoActivity(id);
        setVersion((v) => v + 1);
        if (!quiet) show({ kind: "undone", text: undoneWords(entry.steps) });
        if (fromToast) {
          // The Undo button goes away with the toast: hand focus back to the
          // switch that made the change, or to the page.
          const origin = origins.current.get(id);
          const target = origin?.isConnected ? origin : document.getElementById("main");
          target?.focus();
        }
        return entry;
      } catch (error) {
        const reason = reasonOf(error);
        if (fromToast) show({ kind: "failed", text: copy.change.undoFailed(reason) });
        throw new Error(reason);
      }
    },
    [show],
  );

  const dismissToast = useCallback(() => setToast(null), []);
  const value = useMemo(() => ({ version, toast, turn, turnMcp, followEverywhere, fixSetup, undo, dismissToast }), [version, toast, turn, turnMcp, followEverywhere, fixSetup, undo, dismissToast]);
  return <ChangesContext.Provider value={value}>{children}</ChangesContext.Provider>;
}

export function useChanges(): Changes {
  const changes = useContext(ChangesContext);
  if (!changes) throw new Error("useChanges needs a ChangesProvider");
  return changes;
}

/** The name of the project a step is for, or null for a change everywhere. */
function projectOf(step: Step): string | null {
  const path = step.project?.path;
  if (!path) return null;
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** One step in the past tense; `everywhere` adds "everywhere" to changes that aren't for a project. */
function stepWords(step: Step, everywhere: boolean): string {
  const tool = copy.harness[step.harness];
  const item = step.change.item;
  const project = projectOf(step);
  switch (step.change.kind) {
    case "useEverywhere":
      return copy.change.usedEverywhere(item, tool, project ?? "");
    case "setForProject":
      return copy.change.setForProject(item, tool, project ?? "");
    default: {
      const on = step.change.kind === "turnOn";
      if (project) return copy.change.turnedIn(on, item, tool, project);
      return everywhere ? copy.change.turnedEverywhere(on, item, tool) : copy.change.turned(on, item, tool);
    }
  }
}

/** The steps of one change, without repeating a change written to two files. */
function distinct(steps: Step[]): Step[] {
  const seen = new Set<string>();
  return steps.filter((step) => {
    const key = `${step.harness}|${step.change.kind}|${step.change.item}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** More changes than this, all alike, are summed up in one sentence. */
const SPELLED_OUT = 4;

/**
 * Many skills turned the same way everywhere (a setup fix), summed up; null
 * for anything smaller or mixed, which is spelled out.
 */
function manyOf(steps: Step[]): { on: boolean; count: number; tools: string } | null {
  const kind = steps[0]?.change.kind;
  if (steps.length <= SPELLED_OUT || (kind !== "turnOn" && kind !== "turnOff")) return null;
  if (steps.some((s) => s.change.kind !== kind || s.project)) return null;
  const tools = [...new Set(steps.map((s) => s.harness))];
  // Two copies of a skill under one name are two, as in My setup.
  const count = Math.max(...tools.map((t) => steps.filter((s) => s.harness === t).length));
  return { on: kind === "turnOn", count, tools: copy.check.list(tools.map((t) => copy.harness[t])) };
}

/** An entry's steps in the past tense, for Activity. */
export function entryWords(steps: Step[]): string {
  const many = manyOf(steps);
  if (many) return copy.change.turnedMany(many.on, many.count, many.tools, true);
  return distinct(steps)
    .map((step) => stepWords(step, true))
    .join(" ");
}

/** A change's steps in the past tense, short, for the toast. */
export function changeWords(steps: Step[]): string {
  const many = manyOf(steps);
  if (many) return copy.change.turnedMany(many.on, many.count, many.tools, false);
  return distinct(steps)
    .map((step) => stepWords(step, false))
    .join(" ");
}

/** Who a project change reaches, for the toast: Just me, or Shared via git (with OpenCode's reason). */
export function sharingNotes(steps: Step[]): string[] {
  const notes: string[] = [];
  if (steps.some((s) => s.sharing === "sharedViaGit" && s.harness === "opencode")) notes.push(copy.change.opencodeSharedNote);
  if (steps.some((s) => s.sharing === "sharedViaGit")) notes.push(copy.change.sharedNote);
  else if (steps.some((s) => s.sharing === "justMe")) notes.push(copy.change.justMeNote);
  return notes;
}

/** What an undo put back, for the toast. */
export function undoneWords(steps: Step[]): string {
  const many = manyOf(steps);
  if (many) return copy.change.undoneMany(!many.on, many.count, many.tools);
  return distinct(steps)
    .map((step) => {
      const tool = copy.harness[step.harness];
      const project = projectOf(step);
      if (project) return copy.change.undoneIn(step.change.item, tool, project);
      return copy.change.undone(step.change.kind !== "turnOn", step.change.item, tool);
    })
    .join(" ");
}

/** Why a switch change wasn't made, for the toast. */
function turnFailureWords(failure: TurnFailure): string {
  switch (failure.kind) {
    case "changed-outside":
      return copy.change.changedOutside(failure.harness ? copy.harness[failure.harness] : null, failure.file);
    case "other":
      return copy.change.failed(failure.message);
    case "desktop-only":
      return copy.change.failed(copy.setup.outsideDesktopApp);
  }
}

function reasonOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
