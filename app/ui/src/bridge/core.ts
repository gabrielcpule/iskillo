// The UI's only way to reach iskillo-core: one typed function per Tauri
// command in app/src-tauri/src/commands.rs. Components call these, never
// `invoke` directly, so command names and argument shapes live in one place.
import { invoke, isTauri } from "@tauri-apps/api/core";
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
