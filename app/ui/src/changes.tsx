// Changes the user makes from any page: turning an item on or off, and
// undoing an Activity entry. Each goes through the core (plan, then the
// safe-write pipeline). Afterwards `version` moves on so pages that show the
// setup or Activity read it again, and a toast says what happened, with Undo.
// `version` also moves on when the app's file watcher notices an outside edit.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { onSetupChanged, setSkillState, undoActivity, type ActivityEntry, type Step, type TurnFailure } from "./bridge/core";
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
   * Turns `itemId` on or off in `harness`. `from` is the control that asked,
   * so focus can go back to it after the toast's Undo. Resolves when done.
   */
  turn: (itemId: string, harness: HarnessId, on: boolean, from?: HTMLElement | null) => Promise<void>;
  /** Undoes Activity entry `id`. Resolves with the entry, or rejects with the reason (also shown in the toast when `fromToast`). */
  undo: (id: number, fromToast?: boolean) => Promise<ActivityEntry>;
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

  const turn = useCallback<Changes["turn"]>(
    async (itemId, harness, on, from) => {
      try {
        const entry = await setSkillState(itemId, harness, on);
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
    async (id, fromToast) => {
      try {
        const entry = await undoActivity(id);
        setVersion((v) => v + 1);
        show({ kind: "undone", text: undoneWords(entry.steps) });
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
  const value = useMemo(() => ({ version, toast, turn, undo, dismissToast }), [version, toast, turn, undo, dismissToast]);
  return <ChangesContext.Provider value={value}>{children}</ChangesContext.Provider>;
}

export function useChanges(): Changes {
  const changes = useContext(ChangesContext);
  if (!changes) throw new Error("useChanges needs a ChangesProvider");
  return changes;
}

/** An entry's steps in the past tense, for Activity. */
export function entryWords(steps: Step[]): string {
  return steps.map((step) => copy.change.turnedEverywhere(step.change.kind === "turnOn", step.change.item, copy.harness[step.harness])).join(" ");
}

/** A change's steps in the past tense, short, for the toast. */
export function changeWords(steps: Step[]): string {
  return steps.map((step) => copy.change.turned(step.change.kind === "turnOn", step.change.item, copy.harness[step.harness])).join(" ");
}

/** What an undo put back, for the toast. */
function undoneWords(steps: Step[]): string {
  return steps.map((step) => copy.change.undone(step.change.kind !== "turnOn", step.change.item, copy.harness[step.harness])).join(" ");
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
