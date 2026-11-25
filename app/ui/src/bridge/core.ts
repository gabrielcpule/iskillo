// The UI's only way to reach iskillo-core: one typed function per Tauri
// command in app/src-tauri/src/commands.rs. Components call these, never
// `invoke` directly, so command names and argument shapes live in one place.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { HarnessId } from "../harness";
import type { CheckFailure, CheckResult, FileContents, ReadFailure } from "./safety";
import type { ExplainFailure, Explanation } from "./safety";

/** True inside the desktop app; false in a plain browser (the Vite dev server, UI tests). */
export function inDesktopApp(): boolean {
  return isTauri();
}

/** The version of iskillo's core, or null outside the desktop app. */
export async function coreVersion(): Promise<string | null> {
  if (!inDesktopApp()) return null;
  return invoke<string>("core_version");
}

/** A file or folder, with the form shown to people (`~/.codex/config.toml`). */
export interface ShownPath {
  path: string;
  shown: string;
}

/** One supported AI tool (Harness), installed or not. */
export interface DetectedHarness {
  harness: HarnessId;
  installed: boolean;
  /** The version it reports; null when it couldn't be asked. */
  version: string | null;
  /** Where its settings live, most important first. */
  config: ShownPath[];
  /** Its official install page. */
  installUrl: string;
}

/** An AI tool iskillo noticed but doesn't support yet, such as Continue. */
export interface UnsupportedTool {
  name: string;
  folder: ShownPath;
}

export interface Detection {
  /** Every supported AI tool, in the order Claude Code, Codex, OpenCode. */
  harnesses: DetectedHarness[];
  unsupported: UnsupportedTool[];
}

/**
 * The AI tools on this computer, or null outside the desktop app. Rejects
 * with the core's message if detection fails.
 */
export async function detectTools(): Promise<Detection | null> {
  if (!inDesktopApp()) return null;
  return invoke<Detection>("detect_tools");
}

// --- Inventory (list_inventory) ---------------------------------------------

/** Where the inventory is taken. Only "global" (shown as "Everywhere") so far. */
export type Scope = "global";

/** Where a group of items came from. The UI words each kind (see copy.setup.source). */
export type Source =
  | { kind: "npxSkills"; repository: string; url: string | null }
  | { kind: "library" }
  | { kind: "orchestra" }
  | { kind: "folder" }
  | { kind: "plugin"; plugin: string; marketplace: string };

export type ItemState = "on" | "off";

/** How an item reaches an AI tool. "managedElsewhere" items are shown but never switched here. */
export type Placement = "native" | "linked" | "ownFolder" | "managedElsewhere";

/** How one AI tool sees an item. */
export interface HarnessEntry {
  harness: HarnessId;
  state: ItemState;
  placement: Placement;
  /** Every path the AI tool reaches it through, its own folder first. */
  seenAt: ShownPath[];
}

export interface InventoryItem {
  /** Stable and unique in the inventory. */
  id: string;
  kind: "skill";
  name: string;
  description: string | null;
  /** Orchestra's category folder, like "01-data-tools". */
  category: string | null;
  /** Where its files really are. */
  folder: ShownPath;
  /** One entry per AI tool that sees it. */
  harnesses: HarnessEntry[];
  /** For each AI tool with a column but no entry, why it can't see this item. */
  unseen: Unseen[];
}

/** Why an AI tool can't see an item (worded by copy.setup.unseen). */
export type UnseenReason =
  | { kind: "orchestraFolder" }
  | { kind: "plugin"; harness: HarnessId }
  | { kind: "onlyIn"; folder: ShownPath };

export interface Unseen {
  harness: HarnessId;
  reason: UnseenReason;
}

/** "x of y on" for one AI tool. Items managed elsewhere are counted on their own. */
export interface GroupCount {
  harness: HarnessId;
  on: number;
  of: number;
  managedElsewhere: number;
}

export interface SourceGroup {
  id: string;
  source: Source;
  /** The folder these items live in, as secondary text. */
  place: ShownPath | null;
  items: InventoryItem[];
  counts: GroupCount[];
}

export type InventoryProblem =
  | { kind: "danglingLink"; harness: HarnessId; link: ShownPath; target: string }
  | { kind: "unreadableFile"; file: ShownPath; reason: string };

export interface Inventory {
  scope: Scope;
  /** The AI tools whose columns are filled. */
  harnesses: HarnessId[];
  /** Skills, one group per Source, in the order they're shown. */
  skills: SourceGroup[];
  problems: InventoryProblem[];
  /** How many skills each AI tool reaches through more than one path, one per AI tool in `harnesses`. */
  seenTwice: SeenTwice[];
}

/** How many skills one AI tool sees twice (OpenCode reads the library and Claude Code's folder, which links back into it). */
export interface SeenTwice {
  harness: HarnessId;
  skills: number;
}

/**
 * The skills each AI tool loads everywhere, grouped by Source, or null
 * outside the desktop app. Rejects with the core's message if it fails.
 */
export async function listInventory(): Promise<Inventory | null> {
  if (!inDesktopApp()) return null;
  return invoke<Inventory>("list_inventory");
}

/**
 * Runs a Safety Check on a GitHub link. The checked copy stays in the app
 * under the result's id. Rejects with a {@link CheckFailure}.
 */
export async function checkSource(link: string): Promise<CheckResult> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies CheckFailure;
  try {
    return await invoke<CheckResult>("check_source", { link });
  } catch (error) {
    throw asFailure<CheckFailure>(error);
  }
}

/** Reads one file from a check's copy, read-only. Rejects with a {@link ReadFailure}. */
export async function readCheckedFile(id: string, path: string): Promise<FileContents> {
  try {
    return await invoke<FileContents>("read_checked_file", { id, path });
  } catch (error) {
    throw asFailure<ReadFailure>(error);
  }
}

/**
 * The AI tool Explain this would use: `harness` if given and usable, or the
 * first found of Claude Code and Codex. Rejects with an {@link ExplainFailure}
 * ("no-harness" when there's none).
 */
export async function explainHarness(harness: HarnessId | null = null): Promise<HarnessId> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies ExplainFailure;
  try {
    return await invoke<HarnessId>("explain_harness", { harness });
  } catch (error) {
    throw asFailure<ExplainFailure>(error);
  }
}

/**
 * Explain this: asks the AI tool to explain check `id`'s copy, read-only and
 * with no tools. Takes up to the core's time limit. Rejects with an
 * {@link ExplainFailure} ("unknown-check" once the check is no longer kept).
 */
export async function explainCheck(id: string, harness: HarnessId | null = null): Promise<Explanation> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies ExplainFailure;
  try {
    return await invoke<Explanation>("explain_check", { id, harness });
  } catch (error) {
    throw asFailure<ExplainFailure>(error);
  }
}

// --- Turn on / off and Activity (set_skill_state, list_activity, undo_activity)

/** What one step of a change does to an item. */
export type Change = { kind: "turnOn"; item: string } | { kind: "turnOff"; item: string };

/** Who a project setting reaches; null for the user's own settings (Everywhere). */
export type Sharing = "justMe" | "sharedViaGit";

/** One step of a change: an item in one AI tool, written to one file. */
export interface Step {
  harness: HarnessId;
  change: Change;
  file: ShownPath;
  sharing: Sharing | null;
}

/** A file an Activity entry wrote. */
export interface ActivityFile {
  file: ShownPath;
  format: "json" | "jsonc" | "toml";
  /** Backup of the file from before the change, relative to iskillo's data folder; null if the change created it. */
  backup: string | null;
  /** The file as the change left it, relative to iskillo's data folder. */
  written: string | null;
}

/** One change iskillo made. */
export interface ActivityEntry {
  /** Counts up from 1. */
  id: number;
  /** When it was made (RFC 3339, UTC). */
  at: string;
  /** The core's one-line summary, in English. The UI words entries from `steps`. */
  summary: string;
  steps: Step[];
  /** Every file it wrote ("Show files (N)"). */
  files: ActivityFile[];
  /** When it was undone, if it was (RFC 3339, UTC). */
  undoneAt: string | null;
}

/**
 * Why a switch change wasn't made; nothing was written. "changed-outside":
 * `file`, one of `harness`'s settings files, changed outside iskillo after
 * the change was planned, and planning it again wasn't obviously safe.
 */
export type TurnFailure = { kind: "changed-outside"; harness: HarnessId | null; file: string } | { kind: "other"; message: string } | { kind: "desktop-only" };

/**
 * Turns one skill on or off for one AI tool everywhere, through the core's
 * plan and safe-write pipeline. Resolves with the Activity entry (for Undo);
 * rejects with a {@link TurnFailure}, and nothing is changed.
 */
export async function setSkillState(itemId: string, harness: HarnessId, on: boolean): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("set_skill_state", { itemId, harness, on });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

// --- Outside edits (the app's file watcher) ---------------------------------

/** The event the app sends when an AI tool's settings or skills folders changed outside iskillo. */
export const SETUP_CHANGED = "setup-changed";

/**
 * Calls `handler` each time the app notices an AI tool's settings, a skills
 * folder or the skills library's lock changed outside iskillo (another
 * installer, or a hand edit). Resolves with a function that stops listening.
 * Outside the desktop app there's nothing to notice.
 */
export async function onSetupChanged(handler: () => void): Promise<() => void> {
  if (!inDesktopApp()) return () => undefined;
  return listen(SETUP_CHANGED, () => handler());
}

/** Every change iskillo made, newest first, or null outside the desktop app. */
export async function listActivity(): Promise<ActivityEntry[] | null> {
  if (!inDesktopApp()) return null;
  return invoke<ActivityEntry[]>("list_activity");
}

/**
 * Undoes one Activity entry and only that change. Resolves with the entry,
 * now marked undone; rejects with the core's reason (for example, the file
 * changed since), and nothing is changed.
 */
export async function undoActivity(id: number): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw new Error("desktop only");
  return invoke<ActivityEntry>("undo_activity", { id });
}

// --- Settings and the update check (get_settings, save_settings, update_status)

/** What the user chose on the Settings page. */
export interface Settings {
  /** The AI tool that runs Explain this; null picks the first found of Claude Code and Codex. */
  explainHarness: HarnessId | null;
  /** Whether iskillo asks GitHub Releases for a newer version when it opens. */
  checkForUpdates: boolean;
}

export interface LoadedSettings {
  settings: Settings;
  /** Why the saved settings file was set aside; the defaults apply instead. */
  problem: { file: string; reason: string } | null;
}

export type SettingsFailure = { kind: "not-offered"; harness: HarnessId } | { kind: "other"; message: string } | { kind: "desktop-only" };

/** iskillo's settings, or null outside the desktop app. Rejects with the core's message if it didn't open. */
export async function getSettings(): Promise<LoadedSettings | null> {
  if (!inDesktopApp()) return null;
  return invoke<LoadedSettings>("get_settings");
}

/** Saves iskillo's settings. Rejects with a {@link SettingsFailure}. */
export async function saveSettings(settings: Settings): Promise<void> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies SettingsFailure;
  try {
    await invoke("save_settings", { settings });
  } catch (error) {
    throw asFailure<SettingsFailure>(error);
  }
}

/** The AI tool chosen in Settings for Explain this; null for automatic, or when settings can't be read. */
export async function savedExplainHarness(): Promise<HarnessId | null> {
  try {
    return (await getSettings())?.settings.explainHarness ?? null;
  } catch {
    return null;
  }
}

/** What the launch-time update check found. Only "available" is worth showing. */
export type UpdateStatus =
  | { state: "checking" }
  | { state: "off" }
  | { state: "up-to-date" }
  | { state: "available"; version: string }
  | { state: "unknown" };

/** The launch-time update check's result, or null outside the desktop app. */
export async function updateStatus(): Promise<UpdateStatus | null> {
  if (!inDesktopApp()) return null;
  return invoke<UpdateStatus>("update_status");
}

/** Where new versions of iskillo are published. */
export const RELEASES_URL = "https://github.com/gabrielcpule/iskillo/releases/latest";

/** Commands reject with a tagged object; anything else (a dropped IPC call, say) becomes "other". */
function asFailure<T extends { kind: string }>(error: unknown): T {
  if (error && typeof error === "object" && "kind" in error) return error as T;
  return { kind: "other", message: String(error) } as unknown as T;
}
