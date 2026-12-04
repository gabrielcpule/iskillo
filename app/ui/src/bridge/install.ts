// Install from a Safety Check, as the core serialises it
// (crates/iskillo-core/src/install.rs, app/src-tauri/src/install.rs). The
// commands themselves are in ./core.ts with the others.
import type { HarnessId } from "../harness";
import type { ActivityFile, Listing, ShownPath, Sharing, Step } from "./core";

/** One picked AI tool, with its sharing choice in a project (null for its default). */
export interface HarnessChoice {
  harness: HarnessId;
  sharing: Sharing | null;
}

/** What the user picked in the Install dialog. */
export interface InstallChoices {
  /** Which skill in the checked copy, by its SKILL.md's path; null when it has one. */
  skill: string | null;
  /** null for Everywhere, or the project's folder. */
  project: string | null;
  /** The picked AI tools; null asks the core for the defaults. */
  harnesses: HarnessChoice[] | null;
  turnOn: boolean;
  riskAcknowledged: boolean;
}

/** What to say under an AI tool. */
/** "pinnedThere": the AI tool keeps its pinned copy of a skill of this name (Pin a copy), so the install stays off there and it can't be picked. */
export type TargetNote = "turnedOffThere" | "everywhereOnly" | "noJustMe" | "pinnedThere";

/** One AI tool on this computer, in the dialog. */
export interface InstallTarget {
  harness: HarnessId;
  ticked: boolean;
  sharing: Sharing | null;
  sharingChoices: Sharing[];
  readsLibrary: boolean;
  notes: TargetNote[];
}

/** What will happen, in parts the UI words. */
export interface InstallOutcome {
  project: string | null;
  getsIt: HarnessId[];
  everywhereIn: HarnessId[];
  startsOn: boolean;
  keptOffForRisk: boolean;
  turnedOffIn: HarnessId[];
  sharedSettings: number;
}

/**
 * A folder or link a change adds, removes or moves. Uninstall moves the
 * library folder aside into iskillo's data folder ("moveAside", kept at
 * `kept` once applied); its undo moves it back ("moveBack"). Fix duplicates
 * makes the folder its links go in ("makeFolder"); its undo removes it if
 * empty ("removeEmptyFolder").
 */
export type FolderWrite =
  | { kind: "addFolder"; at: ShownPath; from: string; hash: string }
  | { kind: "removeFolder"; at: ShownPath; hash: string }
  | { kind: "addLink"; at: ShownPath; target: string }
  | { kind: "removeLink"; at: ShownPath; target: string }
  | { kind: "moveAside"; at: ShownPath; hash: string; kept?: string }
  | { kind: "moveBack"; at: ShownPath; hash: string; kept: string }
  | { kind: "makeFolder"; at: ShownPath }
  | { kind: "removeEmptyFolder"; at: ShownPath };

/** A file a plan writes. */
export interface PlanFile {
  file: ShownPath;
  format: ActivityFile["format"];
  before: string | null;
  after: string | null;
  edits: unknown[];
}

/** A change worked out but not yet made. Sent back to the core as it came. */
export interface Plan {
  summary: string;
  steps: Step[];
  files: PlanFile[];
  folders?: FolderWrite[];
  undoes?: number | null;
}

/** An install worked out but not yet made. */
export interface InstallPlan {
  choices: InstallChoices;
  skill: string;
  /** Its id in My setup once installed, for the highlight. */
  itemId: string;
  targets: InstallTarget[];
  outcome: InstallOutcome;
  plan: Plan;
  highRisk: boolean;
  at: string;
}

/** Skills an install would change besides its own, in one AI tool and place. */
export interface InstallConflict {
  harness: HarnessId;
  skills: string[];
  /** Whether it would turn them on, rather than off. */
  on: boolean;
  /** The project's name, when only there; null everywhere. */
  project: string | null;
}

/** Why an install wasn't planned or made; nothing was written. */
export type InstallFailure =
  | { kind: "unknown-check" }
  | { kind: "changed-outside"; harness: HarnessId | null; file: string }
  | { kind: "already-installed"; name: string; folder: string }
  | { kind: "already-in-harness"; name: string; harness: HarnessId; at: string }
  | { kind: "plugin-not-yet"; plugin: string }
  | { kind: "no-skill" }
  | { kind: "choose-a-skill"; skills: string[] }
  | { kind: "nested-skills"; skill: string; nested: string[] }
  | { kind: "copy-changed" }
  | { kind: "same-file-everywhere"; harness: HarnessId; file: string }
  | { kind: "nothing-picked" }
  | { kind: "sharing-not-possible"; harness: HarnessId; sharing: Sharing }
  | { kind: "shared-through-git"; file: string }
  | { kind: "would-change-others"; skill: string; conflicts: InstallConflict[]; targets: InstallTarget[] }
  | { kind: "claude-code-lists-the-name"; name: string; listing: Listing; file: string }
  | { kind: "other"; message: string }
  | { kind: "desktop-only" };
