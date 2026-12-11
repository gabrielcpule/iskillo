// Changes the user makes from any page: turning an item on or off (everywhere
// or in one project), "Use Everywhere setting", and undoing an Activity
// entry. Each goes through the core (plan, then the safe-write pipeline).
// Afterwards `version` moves on so pages that show the setup or Activity read
// it again, and a toast says what happened, with Undo. `version` also moves
// on when the app's file watcher notices an outside edit.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { fixSetupFinding, followEverywhere as followEverywhereSetting, makeAvailableInCodex, onSetupChanged, pinSkill, setMcpState, setPluginState, setSkillState, setSkillsState, undoActivity, type ActivityEntry, type MakeAvailableSkip, type PinAction, type PinFailure, type PlanNote, type Sharing, type SkillTurn, type Step, type TurnFailure } from "./bridge/core";
import { copy } from "./copy";
import { ShareDialog } from "./dialogs/ShareDialog";
import type { HarnessId } from "./harness";
import { pinFailureWords } from "./pins";

/** Another way to make a refused change, offered on the failure's toast. */
export type ToastAction = { label: string; run: () => void };

/** What the toast shows: a change (with Undo), an undo, or a failure (maybe with another way to make the change). */
type NewToast = { kind: "changed"; entry: ActivityEntry; notes?: string[] } | { kind: "undone"; text: string } | { kind: "failed"; text: string; action?: ToastAction };
export type ToastMessage = NewToast & { id: number };

/** A project change the AI tool can save only in a file the team shares, waiting for the user to say so. */
type Asking = { harness: HarnessId; file: string; save: () => void };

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
  /**
   * Makes a bulk change the user was shown (`shown`, the preview's number from planSkillsState):
   * many skills at once, one Activity entry, one Undo. Resolves true when
   * it was made (the toast says either way).
   */
  turnMany: (turns: SkillTurn[], on: boolean, project: string | null, shown: number, from?: HTMLElement | null) => Promise<boolean>;
  /** Like `turn`, for the MCP server `itemId`. */
  turnMcp: (itemId: string, harness: HarnessId, on: boolean, from?: HTMLElement | null, project?: string | null, sharing?: Sharing | null) => Promise<void>;
  /** Like `turn`, for the plugin `pluginId`, with its AI tool's own switch. */
  turnPlugin: (pluginId: string, harness: HarnessId, on: boolean, from?: HTMLElement | null, project?: string | null) => Promise<void>;
  /**
   * Makes the skills `itemIds` (kept by Orchestra where Codex doesn't look)
   * available in Codex, turned off there: one change, one Undo. Resolves
   * true when it was made (the toast says either way).
   */
  makeAvailable: (itemIds: string[], from?: HTMLElement | null) => Promise<boolean>;
  /** Drops the project's own setting for `itemId` in `harness`. Resolves when done. */
  followEverywhere: (itemId: string, harness: HarnessId, project: string, from?: HTMLElement | null) => Promise<void>;
  /**
   * Pins a copy of the skill `itemId` for `harness` (or, with `pin` false,
   * unpins it; forgets a pin whose copy is gone; removes a copy whose
   * library skill was uninstalled): one Activity entry, with Undo on the
   * toast. Resolves when done (the toast says either way).
   */
  pin: (itemId: string, harness: HarnessId, pin: PinAction, from?: HTMLElement | null) => Promise<void>;
  /** An install the Install dialog made (or an uninstall the Uninstall dialog made): the setup is read again and the toast offers Undo. */
  installed: (entry: ActivityEntry) => void;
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
  const [asking, setAsking] = useState<Asking | null>(null);
  // Files the user agreed to save in for the team, while the app is open: asked once each.
  const sharedFiles = useRef(new Set<string>());

  const show = useCallback((message: NewToast) => {
    seq.current += 1;
    setToast({ ...message, id: seq.current });
  }, []);

  const run = useCallback(
    /** Resolves true when the change was made. */
    async (change: () => Promise<ActivityEntry | Made>, from?: HTMLElement | null, asShared?: () => void): Promise<boolean> => {
      try {
        const made = await change();
        const { entry, notes } = "entry" in made ? made : { entry: made, notes: undefined };
        if (from) origins.current.set(entry.id, from);
        setVersion((v) => v + 1);
        show({ kind: "changed", entry, notes });
        return true;
      } catch (error) {
        // Read the setup again either way: after an outside edit, this shows its current state.
        setVersion((v) => v + 1);
        const failure = error as TurnFailure;
        if (failure.kind === "choose-shared" && asShared) {
          // Nothing was written: the AI tool can only save it in a file the
          // team shares. Asked once per file; after that it's saved there.
          if (sharedFiles.current.has(failure.file)) asShared();
          else setAsking({ harness: failure.harness, file: failure.file, save: asShared });
          return false;
        }
        const action = failure.kind === "shared-through-git" && asShared ? { label: copy.change.saveShared, run: asShared } : undefined;
        show({ kind: "failed", text: turnFailureWords(failure), action });
        return false;
      }
    },
    [show],
  );

  /** Runs a switch change; refused as Just me because the file is shared through git, it offers Shared via git. */
  const runTurn = useCallback(
    (change: (sharing: Sharing | null) => Promise<ActivityEntry>, sharing: Sharing | null, from?: HTMLElement | null): Promise<void> => {
      const asShared = () => {
        // The button goes away with the toast: hand focus back to the switch.
        const target = from?.isConnected ? from : document.getElementById("main");
        target?.focus();
        void runTurn(change, "sharedViaGit", from);
      };
      return run(() => change(sharing), from, sharing === "sharedViaGit" ? undefined : asShared).then(() => undefined);
    },
    [run],
  );

  const turn = useCallback<Changes["turn"]>(
    (itemId, harness, on, from, project, sharing) => runTurn((as) => setSkillState(itemId, harness, on, project ?? null, as), sharing ?? null, from),
    [runTurn],
  );

  const turnMany = useCallback<Changes["turnMany"]>(
    (turns, on, project, shown, from) => run(() => setSkillsState(turns, on, project, shown), from),
    [run],
  );

  const turnMcp = useCallback<Changes["turnMcp"]>(
    (itemId, harness, on, from, project, sharing) => runTurn((as) => setMcpState(itemId, harness, on, project ?? null, as), sharing ?? null, from),
    [runTurn],
  );

  const turnPlugin = useCallback<Changes["turnPlugin"]>(
    (pluginId, harness, on, from, project) => runTurn((as) => setPluginState(pluginId, harness, on, project ?? null, as), null, from),
    [runTurn],
  );

  const makeAvailable = useCallback<Changes["makeAvailable"]>(
    (itemIds, from) => run(() => makeAvailableInCodex(itemIds).then((made) => ({ entry: made.entry, notes: leftAloneWords(made.skipped) })), from),
    [run],
  );

  // Taking a setting out of a file the team shares changes teammates' setup
  // too, so it's asked about like a switch.
  const followEverywhere = useCallback<Changes["followEverywhere"]>(
    (itemId, harness, project, from) => runTurn((as) => followEverywhereSetting(itemId, harness, project, as), null, from),
    [runTurn],
  );

  const pin = useCallback<Changes["pin"]>(
    async (itemId, harness, on, from) => {
      try {
        const entry = await pinSkill(itemId, harness, on);
        if (from) origins.current.set(entry.id, from);
        show({ kind: "changed", entry });
      } catch (error) {
        show({ kind: "failed", text: pinFailureWords(error as PinFailure) });
      } finally {
        // Read the setup again either way: after an outside edit, this shows its current state.
        setVersion((v) => v + 1);
      }
    },
    [show],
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

  const installed = useCallback<Changes["installed"]>(
    (entry) => {
      setVersion((v) => v + 1);
      show({ kind: "changed", entry });
    },
    [show],
  );

  const dismissToast = useCallback(() => setToast(null), []);
  const value = useMemo(
    () => ({ version, toast, turn, turnMany, turnMcp, turnPlugin, makeAvailable, followEverywhere, pin, installed, fixSetup, undo, dismissToast }),
    [version, toast, turn, turnMany, turnMcp, turnPlugin, makeAvailable, followEverywhere, pin, installed, fixSetup, undo, dismissToast],
  );
  return (
    <ChangesContext.Provider value={value}>
      {children}
      {asking && (
        <ShareDialog
          tool={copy.harness[asking.harness]}
          file={asking.file}
          onSave={() => {
            sharedFiles.current.add(asking.file);
            setAsking(null);
            asking.save();
          }}
          onClose={() => setAsking(null)}
        />
      )}
    </ChangesContext.Provider>
  );
}

/**
 * Focuses the first element matching `selector` once the page shows it (the
 * setup is read again after a change), for a control that a change replaces
 * (`replaced`, which doesn't count while it's still there). Gives up after
 * about two seconds.
 */
export function focusWhenShown(selector: string, replaced: Element | null = null, tries = 40): void {
  const found = document.querySelector<HTMLElement>(selector);
  if (found && found !== replaced) found.focus();
  else if (tries > 0) window.setTimeout(() => focusWhenShown(selector, replaced, tries - 1), 50);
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

/** Whether these are an install's steps: it adds the skill to the library, or a plugin or MCP server (or, undone, removes it). */
export function isInstall(steps: Step[]): boolean {
  return steps.some((s) => ["addToLibrary", "removeFromLibrary", "addItem", "removeItem"].includes(s.change.kind));
}

/** Whether these are an uninstall's steps: it removes a library skill (or, undone, puts it back). */
export function isUninstall(steps: Step[]): boolean {
  return steps.some((s) => s.change.kind === "uninstall" || s.change.kind === "reinstall");
}

/** The Pin or Unpin step of a Pin a copy change (or its undo), if these are one. */
function pinStepOf(steps: Step[]): Step | undefined {
  const kinds = ["pin", "unpin", "forgetPin", "rememberPin", "removePinnedCopy", "restorePinnedCopy"];
  return steps.find((s) => kinds.includes(s.change.kind));
}

/** A Pin or Unpin in the past tense. `steps` are the whole change's: forgetting a Codex pin can turn the library's copy back on there. */
function pinChangeWords(step: Step, steps: Step[] = []): string {
  const tool = step.harness ? copy.harness[step.harness] : copy.install.library;
  switch (step.change.kind) {
    case "pin":
      return copy.change.pinned(step.change.item, tool);
    case "forgetPin":
      return steps.some((s) => s.change.kind === "turnOn") ? copy.change.forgotPinBackOn(step.change.item, tool) : copy.change.forgotPin(step.change.item, tool);
    case "rememberPin":
      return copy.change.forgetPinUndone(step.change.item, tool);
    case "removePinnedCopy":
      return copy.change.removedPinnedCopy(step.change.item, tool);
    case "restorePinnedCopy":
      return copy.change.removePinnedCopyUndone(step.change.item, tool);
    default:
      return copy.change.unpinned(step.change.item, tool);
  }
}

/** Whether these are Fix duplicates' steps: links made or removed in OpenCode's own skills folder, and nothing else. */
function isDuplicatesFix(steps: Step[]): boolean {
  return steps.length > 0 && !isInstall(steps) && steps.every((s) => s.harness === "opencode" && (s.change.kind === "link" || s.change.kind === "unlink"));
}

/** Fix duplicates in the past tense: the links it removed and made. */
function duplicatesWords(steps: Step[]): string {
  const count = (kind: "link" | "unlink") => steps.filter((s) => s.change.kind === kind).length;
  return copy.change.duplicatesFixed(count("unlink"), count("link"));
}

/** A change and what the toast says besides its own words. */
type Made = { entry: ActivityEntry; notes?: string[] };

/** The skills Make available left alone, each with why, for the toast. */
function leftAloneWords(skipped: MakeAvailableSkip[]): string[] {
  if (skipped.length === 0) return [];
  const why = copy.makeAvailable.why;
  const which = skipped.map(({ reason }) => {
    const because =
      reason.kind === "inTheWay" ? why.inTheWay(reason.at.shown) : reason.kind === "sameFolderName" ? why.sameFolderName(reason.other) : why[reason.kind];
    return copy.makeAvailable.leftAloneBecause(reason.item, because);
  });
  return [copy.makeAvailable.leftAlone(skipped.length, which)];
}

/** Whether these are Make available's steps: skills linked into Codex's own folder (and kept off), nothing from the library. */
function isMakeAvailable(steps: Step[]): boolean {
  return !isInstall(steps) && steps.some((s) => s.harness === "codex" && s.change.kind === "link") && steps.every((s) => s.harness === "codex" && (s.change.kind === "link" || s.change.kind === "turnOff"));
}

/** Whether these are the fix for a link Make available made whose skill its owner uninstalled. */
function isMadeAvailableRemoved(steps: Step[]): boolean {
  return steps.some((s) => s.harness === "codex" && s.change.kind === "unlink") && steps.every((s) => s.harness === "codex" && (s.change.kind === "unlink" || s.change.kind === "clearSetting"));
}

/** The skills Make available linked in. */
function linkedSkills(steps: Step[]): string[] {
  return steps.filter((s) => s.change.kind === "link").map((s) => s.change.item);
}

/** Make available (or its fix) in the past tense. */
function madeAvailableWords(steps: Step[]): string {
  const m = copy.makeAvailable;
  if (isMadeAvailableRemoved(steps)) return m.linkRemoved(steps[0]?.change.item ?? "");
  const skills = linkedSkills(steps);
  return skills.length === 1 ? m.made(skills[0]) : m.madeMany(skills.length);
}

/** What undoing Make available (or its fix) put back. */
function madeAvailableUndoneWords(steps: Step[]): string {
  const m = copy.makeAvailable;
  if (isMadeAvailableRemoved(steps)) return m.linkRemovedUndone(steps[0]?.change.item ?? "");
  const skills = linkedSkills(steps);
  return skills.length === 1 ? m.undone(skills[0]) : m.undoneMany(skills.length);
}

/** An install in the past tense: the skill, and the project when only one gets it. */
function installWords(steps: Step[]): string {
  const item = steps[0]?.change.item ?? "";
  const project = steps.map(projectOf).find((p) => p !== null) ?? null;
  return copy.change.installed(item, project);
}

/** One step in the past tense; `everywhere` adds "everywhere" to changes that aren't for a project. */
function stepWords(step: Step, everywhere: boolean): string {
  const tool = step.harness ? copy.harness[step.harness] : copy.install.library;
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

type Many = { on: boolean; count: number; tools: string; project: string | null };

/**
 * Many skills turned the same way everywhere or in one project (a setup fix,
 * a bulk change), summed up; null for anything smaller or mixed, which is
 * spelled out.
 */
function manyOf(steps: Step[]): Many | null {
  const kind = steps[0]?.change.kind;
  if (steps.length <= SPELLED_OUT || (kind !== "turnOn" && kind !== "turnOff")) return null;
  const project = projectOf(steps[0]);
  if (steps.some((s) => s.change.kind !== kind || projectOf(s) !== project || (s.kind ?? "skill") !== "skill")) return null;
  const tools = [...new Set(steps.flatMap((s) => (s.harness ? [s.harness] : [])))];
  // Everywhere, two copies of a skill under one name are two, as in My
  // setup. In a project one change can be written to two files: one skill.
  const perTool = (tool: HarnessId) => steps.filter((s) => s.harness === tool);
  const count = Math.max(...tools.map((t) => (project ? new Set(perTool(t).map((s) => s.change.item)).size : perTool(t).length)));
  if (count <= SPELLED_OUT) return null;
  return { on: kind === "turnOn", count, tools: copy.check.list(tools.map((t) => copy.harness[t])), project };
}

/** A summed-up change in the past tense; `everywhere` adds "everywhere" to one that isn't for a project. */
function manyWords(many: Many, everywhere: boolean): string {
  if (many.project) return copy.change.turnedManyIn(many.on, many.count, many.tools, many.project);
  return copy.change.turnedMany(many.on, many.count, many.tools, everywhere);
}

/** An entry's steps in the past tense, for Activity. */
export function entryWords(steps: Step[]): string {
  if (isMakeAvailable(steps) || isMadeAvailableRemoved(steps)) return madeAvailableWords(steps);
  if (isUninstall(steps)) return copy.change.uninstalled(steps[0]?.change.item ?? "");
  const pinStep = pinStepOf(steps);
  if (pinStep) return pinChangeWords(pinStep, steps);
  if (isInstall(steps)) return installWords(steps);
  if (isDuplicatesFix(steps)) return duplicatesWords(steps);
  const many = manyOf(steps);
  if (many) return manyWords(many, true);
  return distinct(steps)
    .map((step) => stepWords(step, true))
    .join(" ");
}

/** A change's steps in the past tense, short, for the toast. */
export function changeWords(steps: Step[]): string {
  if (isMakeAvailable(steps) || isMadeAvailableRemoved(steps)) return madeAvailableWords(steps);
  if (isUninstall(steps)) return copy.change.uninstalled(steps[0]?.change.item ?? "");
  const pinStep = pinStepOf(steps);
  if (pinStep) return pinChangeWords(pinStep, steps);
  if (isInstall(steps)) return installWords(steps);
  if (isDuplicatesFix(steps)) return duplicatesWords(steps);
  const many = manyOf(steps);
  if (many) return manyWords(many, false);
  return distinct(steps)
    .map((step) => stepWords(step, false))
    .join(" ");
}

/** What a change could also reach that iskillo can't check, in plain words. */
export function planNoteWords(note: PlanNote): string {
  switch (note.kind) {
    case "mayReachUnseen":
      return copy.change.mayReachUnseen(copy.harness[note.harness], note.key);
    case "appliesToRepository":
      return copy.change.appliesToRepository(copy.harness[note.harness], note.repository);
    case "npxSkillsReplacesPin":
      return copy.change.npxSkillsReplacesPin(copy.harness[note.harness]);
    case "earlierStateGuessed":
      return copy.change.earlierStateGuessed(note.skill, copy.harness[note.harness], note.on);
    case "copyLeavesOut":
      return copy.change.copyLeavesOut(copy.harness[note.harness], note.links, note.emptyFolders);
  }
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
  if (isMakeAvailable(steps) || isMadeAvailableRemoved(steps)) return madeAvailableUndoneWords(steps);
  if (isUninstall(steps)) return copy.change.uninstallUndone(steps[0]?.change.item ?? "");
  if (isInstall(steps)) return copy.change.installUndone(steps[0]?.change.item ?? "");
  const pinStep = pinStepOf(steps);
  if (pinStep) {
    // Iskillo::undo returns the entry it undid, with its own (forward)
    // steps: undoing a Pin unpins, undoing an Unpin pins again.
    const tool = pinStep.harness ? copy.harness[pinStep.harness] : copy.install.library;
    switch (pinStep.change.kind) {
      case "pin":
        return copy.change.pinUndone(pinStep.change.item, tool);
      case "forgetPin":
        return copy.change.forgetPinUndone(pinStep.change.item, tool);
      case "rememberPin":
        return copy.change.rememberPinUndone(pinStep.change.item, tool);
      case "removePinnedCopy":
        return copy.change.removePinnedCopyUndone(pinStep.change.item, tool);
      case "restorePinnedCopy":
        return copy.change.removedPinnedCopy(pinStep.change.item, tool);
      default:
        return copy.change.unpinUndone(pinStep.change.item, tool);
    }
  }
  if (isDuplicatesFix(steps)) return copy.change.duplicatesUndone;
  const many = manyOf(steps);
  if (many) return many.project ? copy.change.undoneManyIn(many.count, many.tools, many.project) : copy.change.undoneMany(!many.on, many.count, many.tools);
  return distinct(steps)
    .map((step) => {
      const tool = step.harness ? copy.harness[step.harness] : copy.install.library;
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
    case "changed-since-shown":
      return failureReason(failure);
    default:
      return copy.change.failed(failureReason(failure));
  }
}

/** Why a change can't be made, in plain words (a bulk change lists one per skill it leaves alone). */
export function failureReason(failure: TurnFailure): string {
  switch (failure.kind) {
    case "changed-outside":
      return copy.change.changedOutside(failure.harness ? copy.harness[failure.harness] : null, failure.file);
    case "changed-since-shown":
      return copy.change.changedSinceShown;
    case "nothing-to-change":
      return copy.change.nothingToChange;
    case "shared-through-git":
      return copy.change.sharedThroughGit;
    case "choose-shared":
      return `${copy.share.where(copy.harness[failure.harness])} ${failure.file}. ${copy.share.teammates}`;
    case "same-name":
      return copy.change.sameName(copy.harness[failure.harness], failure.skill, copy.check.list(failure.others), failure.others.length, failure.on);
    case "set-in-claude-code":
      return copy.change.setInClaudeCode(failure.skill, copy.setup.listing[failure.listing].toLowerCase(), failure.file);
    case "set-by-organization":
      return copy.change.setByOrganization(failure.skill, copy.harness[failure.harness]);
    case "other":
      return failure.message;
    case "desktop-only":
      return copy.setup.outsideDesktopApp;
  }
}

function reasonOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
