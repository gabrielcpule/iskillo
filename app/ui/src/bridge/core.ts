// The UI's only way to reach iskillo-core: one typed function per Tauri
// command in app/src-tauri/src/commands.rs. Components call these, never
// `invoke` directly, so command names and argument shapes live in one place.
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { HarnessId } from "../harness";
import type { CheckFailure, CheckResult, FileContents, ReadFailure, Severity } from "./safety";
import type { ExplainFailure, Explanation } from "./safety";
import type { FolderWrite, InstallChoices, InstallFailure, InstallPlan } from "./install";
import type { UninstallFailure, UninstallPlan } from "./uninstall";
import type { SearchResults } from "./search";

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

/** Where the inventory is taken: "global" (shown as "Everywhere") or one project, by its folder. */
export type Scope = "global" | { project: string };

/** Where a group of items came from. The UI words each kind (see copy.setup.source). */
export type Source =
  | { kind: "npxSkills"; repository: string; url: string | null }
  | { kind: "library" }
  | { kind: "orchestra" }
  | { kind: "folder" }
  | { kind: "plugin"; plugin: string; marketplace: string }
  | { kind: "project" };

export type ItemState = "on" | "off";

/** How an item reaches an AI tool. "managedElsewhere" items are shown but never switched here. */
/** "pinned": a frozen copy in the AI tool's own folder that library updates don't reach (Pin a copy). */
export type Placement = "native" | "linked" | "ownFolder" | "pinned" | "managedElsewhere";

/** Why an AI tool can't turn an item on or off for one project (worded by copy.setup.notPossible). */
export type NotPossible = "codexSwitchesAreEverywhere" | "codexProjectNotTrusted" | "codexRemotePlugin" | "openCodeIdUnknown" | "openCodeOffElsewhere" | "codexPluginsOff" | "organization" | "claudeCodeListing";

/**
 * How Claude Code lists a skill that's on but not in full (its skillOverrides
 * "name-only" and "user-invocable-only"). iskillo shows these and never
 * writes them. Worded by copy.setup.listing.
 */
export type Listing = "nameOnly" | "userInvocableOnly";

/** How a switch in a project saves for one AI tool, or why there's none. */
export type ProjectSwitch = { kind: "saves"; sharing: Sharing; choices: Sharing[] } | { kind: "notPossible"; reason: NotPossible };

/** In a project: whether an AI tool follows its Everywhere setting for an item, or the project has its own (an exception). */
export interface ProjectSetting {
  /** The state it would have here without the project's own setting. */
  everywhere: ItemState;
  /** Set when the project has its own setting, with who it reaches; null when it follows Everywhere. */
  setHere: Sharing | null;
  switch: ProjectSwitch;
}

/** How one AI tool sees an item. */
export interface HarnessEntry {
  harness: HarnessId;
  state: ItemState;
  placement: Placement;
  /** Every path the AI tool reaches it through, its own folder first. */
  seenAt: ShownPath[];
  /** Only in a project's inventory, and not for items managed elsewhere. */
  project?: ProjectSetting;
  /** Claude Code only: how it's listed when that's not in full. */
  listing?: Listing;
  /** Why it can't be switched here (the organization's setting, or a Claude Code value iskillo never overwrites). */
  noSwitch?: NotPossible;
  /** A pinned copy whose library skill is gone (uninstalled): it can only be removed, not unpinned. */
  libraryGone?: boolean;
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
  | { kind: "onlyIn"; folder: ShownPath }
  /** The AI tool uses a pinned copy at `copy` instead (Pin a copy): that copy is an item of its own. */
  | { kind: "pinned"; copy: ShownPath };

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
  | { kind: "unreadableFile"; file: ShownPath; reason: string }
  /** A pin whose copy is gone: a link is there now (npx skills put it back), or nothing. */
  | { kind: "pinnedCopyReplaced"; harness: HarnessId; skill: string; copy: ShownPath; replacedByLink: boolean };

export interface Inventory {
  scope: Scope;
  /** The AI tools whose columns are filled. */
  harnesses: HarnessId[];
  /** Skills, one group per Source, in the order they're shown. */
  skills: SourceGroup[];
  problems: InventoryProblem[];
  /** How many skills each AI tool reaches through more than one path, one per AI tool in `harnesses`. */
  seenTwice: SeenTwice[];
  /** MCP servers, one group per place they're defined (absent from older cores). */
  mcpServers?: McpGroup[];
}

// --- MCP servers (in list_inventory; set_mcp_state) --------------------------

/** Where a group of MCP servers is defined (worded by copy.mcp.source). */
export type McpSource =
  | { kind: "settings" }
  | { kind: "project"; sharing: Sharing }
  | { kind: "plugin"; plugin: string; marketplace: string }
  | { kind: "claudeAi" }
  | { kind: "organization" };

/** How an MCP server runs. Secret values never reach the UI: variables and headers come by name only. */
export type McpTransport =
  | { kind: "command"; command: string; args: string[]; env: string[] }
  | { kind: "url"; url: string; protocol: "http" | "sse" | "ws"; headers: string[]; tokenFrom: string | null }
  | { kind: "unknown" };

/** Who turns a server on and off when iskillo doesn't. */
export type ManagedBy = { kind: "plugin"; plugin: string } | { kind: "claudeAiAccount" } | { kind: "organization" };

/** Why an AI tool can't turn an MCP server on or off in a place (worded by copy.mcp.notPossible). */
export type McpNotPossible = "claudeCodeTurnsOffPerProject" | "claudeCodeOffInYourSettings" | "openCodeWouldCopyTheServer" | "codexProjectNotTrusted";

/** How one AI tool has an MCP server. */
export interface McpEntry {
  harness: HarnessId;
  state: ItemState;
  transport: McpTransport;
  /** The file its definition is in; null for a claude.ai connector. */
  definedIn: ShownPath | null;
  /** Set when something else turns it on and off: shown, never switched here. */
  managedBy: ManagedBy | null;
  /** Set when this AI tool can't switch it here, with why. */
  notPossible: McpNotPossible | null;
  /** The environment variables its definition reads values from, by name; absent when none. */
  needsSetup?: string[];
  /** Only in a project's inventory. */
  project?: { everywhere: ItemState; setHere: Sharing | null; switch: { kind: "saves"; sharing: Sharing; choices: Sharing[] } | { kind: "notPossible"; reason: McpNotPossible } };
}

export interface McpServer {
  id: string;
  kind: "mcpServer";
  name: string;
  harnesses: McpEntry[];
}

export interface McpGroup {
  id: string;
  source: McpSource;
  place: ShownPath | null;
  items: McpServer[];
  counts: GroupCount[];
}

/** How many skills one AI tool sees twice (OpenCode reads the library and Claude Code's folder, which links back into it). */
export interface SeenTwice {
  harness: HarnessId;
  skills: number;
}

/**
 * The skills each AI tool loads everywhere, or in the project in `project`,
 * grouped by Source, or null outside the desktop app. Rejects with the
 * core's message if it fails.
 */
export async function listInventory(project: string | null = null): Promise<Inventory | null> {
  if (!inDesktopApp()) return null;
  return invoke<Inventory>("list_inventory", project ? { project } : {});
}

// --- Item detail (item_detail) ------------------------------------------------

/** What an item's Source records about the version installed. */
export interface ItemVersion {
  /** Like "1.2.0", for a plugin. */
  version: string | null;
  commit: string | null;
  /** When it was installed or last updated (RFC 3339). */
  updatedAt: string | null;
}

/** Something other than iskillo that manages an item (worded by copy.detail.managed). */
export type ManagedElsewhere = { kind: "installer"; installer: "orchestra" } | { kind: "plugin"; plugin: string; marketplace: string };

/** Why an item only partly works in an AI tool (worded by copy.detail.partial). */
export type PartialReason = "allowedToolsIgnored";

/** Whether an item works in one AI tool, from the basic v0.1 check. */
export type Compatibility = { level: "works" } | { level: "partial"; reasons: PartialReason[] } | { level: "unsupported"; reason: UnseenReason };

/** How an item gets to one AI tool (worded by copy.detail.reach). */
export type Reach =
  | { kind: "native"; through: ShownPath[] }
  | { kind: "linked"; through: ShownPath[]; folder: ShownPath }
  | { kind: "ownFolder"; through: ShownPath[] }
  | { kind: "pinned"; through: ShownPath[] }
  | { kind: "plugin"; plugin: string }
  | { kind: "unseen"; reason: UnseenReason };

/** Which Scope a row of the switch grid is for. A worktree row is read-only and follows its project. */
export type RowPlace = { kind: "everywhere" } | { kind: "project"; name: string; folder: ShownPath } | { kind: "worktree"; name: string; folder: ShownPath; follows: string };

/** One AI tool in one Scope: its entry when it sees the item there, or why it doesn't. */
export interface DetailCell {
  harness: HarnessId;
  entry: HarnessEntry | null;
  unseen: UnseenReason | null;
}

export interface ScopeRow {
  place: RowPlace;
  /** One per AI tool in `ItemDetail.harnesses`. */
  cells: DetailCell[];
}

/** Everything an item's page shows. */
export interface ItemDetail {
  item: InventoryItem;
  source: Source;
  groupId: string;
  version: ItemVersion | null;
  /** What the last Item Update check found: a newer version (the page then offers "Review update"), or that Claude Code updates it by itself. Null when nothing is known. */
  update: DetailUpdate | null;
  managedElsewhere: ManagedElsewhere | null;
  harnesses: HarnessId[];
  compatibility: { harness: HarnessId; compatibility: Compatibility }[];
  reach: { harness: HarnessId; reach: Reach }[];
  /** Everywhere first (unless it's a project's own item), then each project followed by its worktrees. */
  rows: ScopeRow[];
  /** Pin a copy, per AI tool (everywhere): whether it can be pinned, is, or why not. Empty for a project's own item. */
  pins?: HarnessPin[];
}

/** Why Pin or Unpin isn't possible (worded by pinWords in src/pins.ts). */
export type PinError =
  | { kind: "notFound"; item: string }
  | { kind: "notSeen"; item: string; harness: HarnessId }
  | { kind: "installedBy"; item: string; installer: "orchestra" }
  | { kind: "comesWithPlugin"; item: string; plugin: string }
  | { kind: "notInLibrary"; item: string; folder: ShownPath }
  | { kind: "alreadyPinned"; item: string; harness: HarnessId; copy: ShownPath }
  | { kind: "notPinned"; item: string; harness: HarnessId }
  | { kind: "notLinked"; item: string; harness: HarnessId }
  | { kind: "notNative"; item: string; harness: HarnessId }
  | { kind: "reachedTwice"; item: string; harness: HarnessId; through: ShownPath[] }
  | { kind: "openCodeKeysByName"; item: string }
  | { kind: "openCodeReadsClaudeFolder"; item: string }
  | { kind: "sharedFolder"; harness: HarnessId; folder: ShownPath }
  | { kind: "inTheWay"; place: ShownPath }
  | { kind: "nestedSkills"; item: string; nested: string[] }
  | { kind: "libraryGone"; item: string; folder: ShownPath }
  | { kind: "unreadable"; file: string; reason: string }
  | { kind: "notReplaced"; item: string; harness: HarnessId }
  | { kind: "libraryThere"; item: string; harness: HarnessId }
  | { kind: "dataFolderOnAnotherDrive"; dataFolder: ShownPath };

/**
 * Pin a copy in one AI tool: possible (with what its plan says, such as what
 * the copy leaves out), done (since when, where the copy is, and why Unpin
 * isn't possible if it isn't), or not possible and why.
 */
export type PinState =
  | { state: "available"; notes?: PlanNote[] }
  | { state: "pinned"; since: string; copy: ShownPath; library: ShownPath; unpin: PinError | null }
  | { state: "unavailable"; reason: PinError }
  /** Its copy is gone (npx skills replaced it with the link, or it was removed): pin again (unless `pinAgain` says why not) or forget the pin. */
  | { state: "replaced"; since: string; copy: ShownPath; replacedByLink: boolean; pinAgain: PinError | null; notes?: PlanNote[] }
  /** Pinned, but the library's copy is gone (it was uninstalled): the copy can be removed (unless `remove` says why not). */
  | { state: "libraryGone"; since: string; copy: ShownPath; library: ShownPath; remove: PinError | null };

export interface HarnessPin {
  harness: HarnessId;
  pin: PinState;
}

/** Why an item's page has nothing to show. "not-found": it's gone (uninstalled, or its folder went). */
export type DetailFailure = { kind: "not-found" } | { kind: "other"; message: string } | { kind: "desktop-only" };

/**
 * One item's page: its switches per AI tool and place, compatibility, how
 * it gets to each AI tool and who manages it. `project` is the project it
 * was opened from (a project's own skills need it). Rejects with a
 * {@link DetailFailure}.
 */
export async function itemDetail(itemId: string, project: string | null = null): Promise<ItemDetail> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies DetailFailure;
  try {
    return await invoke<ItemDetail>("item_detail", { itemId, ...(project ? { project } : {}) });
  } catch (error) {
    throw asFailure<DetailFailure>(error);
  }
}

// --- Projects (list_projects, add_project, pin_project) ---------------------

/** Who listed a project: an AI tool's own records, or the user in iskillo. */
export type FoundIn = HarnessId | "added";

/** A git worktree of a project's repo. Shown read-only: it follows the project. */
export interface Worktree {
  name: string;
  folder: ShownPath;
}

export interface Project {
  /** The folder's name, like "acme-web". */
  name: string;
  folder: ShownPath;
  foundIn: FoundIn[];
  /** When an AI tool was last used there (ms since 1970), when one records it. */
  lastUsed: number | null;
  pinned: boolean;
  worktrees: Worktree[];
}

export interface Projects {
  /** Pinned first, then the most recently used. */
  projects: Project[];
  /** Folders that are gone: hidden, but counted. */
  missing: ShownPath[];
}

/** The user's projects, or null outside the desktop app. */
export async function listProjects(): Promise<Projects | null> {
  if (!inDesktopApp()) return null;
  return invoke<Projects>("list_projects");
}

/** Adds a project folder (kept in iskillo's data folder). Resolves with the projects as they are now; rejects with the reason. */
export async function addProject(folder: string): Promise<Projects> {
  if (!inDesktopApp()) throw new Error("desktop only");
  return invoke<Projects>("add_project", { folder });
}

/** Pins a project to the top, or unpins it. Resolves with the projects as they are now. */
export async function pinProject(folder: string, pinned: boolean): Promise<Projects> {
  if (!inDesktopApp()) throw new Error("desktop only");
  return invoke<Projects>("pin_project", { folder, pinned });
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

/**
 * Searches every catalog at once (skills.sh, the MCP Registry, the plugin
 * marketplaces), or null outside the desktop app. Never rejects for one
 * catalog: each catalog's outcome comes back with the results. Rejects with
 * the core's message only if the core couldn't open.
 */
export async function search(query: string): Promise<SearchResults | null> {
  if (!inDesktopApp()) return null;
  return invoke<SearchResults>("search", { query });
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

/**
 * What one step of a change does to an item. "useEverywhere" drops a
 * project's own setting; "setForProject" puts it back. Install adds the
 * skill to the library ("addToLibrary": its folder, or its lock record) and
 * links it into an AI tool ("link"); its undo reverses them. Uninstall
 * removes a library skill ("uninstall": its folder, or its lock record),
 * its links ("unlink") and its settings ("clearSetting"); its undo puts them
 * back ("reinstall", "link", "restoreSetting"). Installing a plugin or an
 * MCP server adds its folder or definition ("addItem"); its undo removes it
 * ("removeItem").
 */
export type Change =
  | { kind: "turnOn"; item: string }
  | { kind: "turnOff"; item: string }
  | { kind: "useEverywhere"; item: string }
  | { kind: "setForProject"; item: string }
  | { kind: "addToLibrary"; item: string }
  | { kind: "removeFromLibrary"; item: string }
  | { kind: "link"; item: string }
  | { kind: "unlink"; item: string }
  | { kind: "uninstall"; item: string }
  | { kind: "reinstall"; item: string }
  | { kind: "clearSetting"; item: string }
  | { kind: "restoreSetting"; item: string }
  | { kind: "addItem"; item: string }
  | { kind: "removeItem"; item: string }
  | { kind: "pin"; item: string }
  | { kind: "unpin"; item: string }
  | { kind: "forgetPin"; item: string }
  | { kind: "rememberPin"; item: string }
  | { kind: "removePinnedCopy"; item: string }
  | { kind: "restorePinnedCopy"; item: string };

/** Who a project setting reaches; null for the user's own settings (Everywhere). */
export type Sharing = "justMe" | "sharedViaGit";

/** One step of a change: an item in one AI tool, written to one file. */
export interface Step {
  /** The AI tool it's for; null for the library itself (its folder and lock file). */
  harness: HarnessId | null;
  change: Change;
  file: ShownPath;
  sharing: Sharing | null;
  /** The project the change is for; absent for a change everywhere. */
  project?: ShownPath | null;
  /** What kind of item it changes; absent for a skill. */
  kind?: "skill" | "plugin" | "mcpServer";
}

/** A file an Activity entry wrote. */
export interface ActivityFile {
  file: ShownPath;
  /** "lines": a plain list such as git's info/exclude, which keeps a Just-me file out of git. */
  format: "json" | "jsonc" | "toml" | "lines";
  /** Backup of the file from before the change, relative to iskillo's data folder; null if the change created it. */
  backup: string | null;
  /** The file as the change left it, relative to iskillo's data folder. */
  written: string | null;
}

/** One change iskillo made. */
/** Something a change could also reach that iskillo can't check (worded by copy.change.planNote). */
export type PlanNote =
  | { kind: "mayReachUnseen"; harness: HarnessId; key: string }
  /** It wrote the AI tool's one Just-me file for the whole git repository `repository` (its folder's name), not one only this project reads. */
  | { kind: "appliesToRepository"; harness: HarnessId; repository: string; file: ShownPath }
  /** A Claude Code pin: npx skills update and remove replace the pinned copy with its link again. */
  | { kind: "npxSkillsReplacesPin"; harness: HarnessId; skill: string }
  /** A Codex pin made by an earlier iskillo, which didn't note whether the library's copy was on there: Pin again or Forget goes by Codex's settings for every skill of that name (`on`). */
  | { kind: "earlierStateGuessed"; harness: HarnessId; skill: string; on: boolean }
  /** A pin's copy has only the plain files: it leaves out the links and empty folders in the library's copy (paths inside the skill's folder). */
  | { kind: "copyLeavesOut"; harness: HarnessId; skill: string; links: string[]; emptyFolders: string[] };

export interface ActivityEntry {
  /** What the change could also reach that iskillo can't check; absent when nothing. */
  notes?: PlanNote[];
  /** Counts up from 1. */
  id: number;
  /** When it was made (RFC 3339, UTC). */
  at: string;
  /** The core's one-line summary, in English. The UI words entries from `steps`. */
  summary: string;
  steps: Step[];
  /** Every file it wrote ("Show files (N)"). */
  files: ActivityFile[];
  /** The folders and links it added, removed or moved (Install, Uninstall); absent when none. */
  folders?: FolderWrite[];
  /** Set when iskillo stopped before finishing the change; absent otherwise. */
  unfinished?: boolean;
  /** Set when iskillo stopped before finishing undoing it; undoing again finishes it. Absent otherwise. */
  undoing?: boolean;
  /** When it was undone, if it was (RFC 3339, UTC). */
  undoneAt: string | null;
  /** When Clear history removed its backups (RFC 3339, UTC): it can't be undone any more. Absent otherwise. */
  historyClearedAt?: string | null;
}

/**
 * Why a switch change wasn't made; nothing was written. "changed-outside":
 * `file`, one of `harness`'s settings files, changed outside iskillo after
 * the change was planned, and planning it again wasn't obviously safe.
 * "shared-through-git": a Just-me change, but the project's Just-me file
 * (`file`) is tracked by git, so it would reach the team; it can be saved
 * Shared via git instead.
 */
export type TurnFailure =
  | { kind: "changed-outside"; harness: HarnessId | null; file: string }
  | { kind: "shared-through-git"; file: string }
  /** In a project, the AI tool can save this only in `file`, which the team shares through git; nothing is written until the user chooses Shared via git. */
  | { kind: "choose-shared"; harness: HarnessId; file: string }
  | { kind: "same-name"; harness: HarnessId; skill: string; others: string[]; on: boolean }
  | { kind: "set-in-claude-code"; skill: string; listing: Listing; file: string }
  | { kind: "set-by-organization"; harness: HarnessId; skill: string }
  | { kind: "changed-since-shown" }
  | { kind: "nothing-to-change" }
  | { kind: "other"; message: string }
  | { kind: "desktop-only" };

/**
 * Turns one skill on or off for one AI tool everywhere, through the core's
 * plan and safe-write pipeline. Resolves with the Activity entry (for Undo);
 * rejects with a {@link TurnFailure}, and nothing is changed.
 */
export async function setSkillState(itemId: string, harness: HarnessId, on: boolean, project: string | null = null, sharing: Sharing | null = null): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("set_skill_state", { itemId, harness, on, ...(project ? { project } : {}), ...(sharing ? { sharing } : {}) });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

// --- Make available in Codex (app/src-tauri/src/make_available.rs) ----------

/** Why one skill can't be made available in Codex (the core's CantMakeAvailable). */
export type CantMakeAvailable =
  | { kind: "notFound"; item: string }
  | { kind: "alreadyInCodex"; item: string }
  | { kind: "notAnotherInstallers"; item: string }
  | { kind: "inTheWay"; item: string; at: ShownPath }
  | { kind: "sameFolderName"; item: string; other: string };

/** A skill asked for that Make available left alone, with the core's reason. */
export interface MakeAvailableSkip {
  itemId: string;
  reason: CantMakeAvailable;
}

/** Make available's change: its Activity entry (for Undo) and the skills it left alone. */
export interface MadeAvailable {
  entry: ActivityEntry;
  skipped: MakeAvailableSkip[];
}

/**
 * Makes skills another installer (Orchestra) keeps where Codex doesn't look
 * available in Codex: each linked from its owner's folder into Codex's own
 * skills folder, kept off there, as one change with one Undo. Rejects with a
 * {@link TurnFailure} when none can be, and nothing is changed.
 */
export async function makeAvailableInCodex(itemIds: string[]): Promise<MadeAvailable> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<MadeAvailable>("make_available", { itemIds });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

// --- Bulk Turn on / Turn off (app/src-tauri/src/bulk.rs) ----------------------

/** One skill in one AI tool, for a bulk change. */
export interface SkillTurn {
  itemId: string;
  harness: HarnessId;
  /** In a project, how to save it; absent for its AI tool's default there. */
  sharing?: Sharing;
}

/** Skills not asked for that a bulk change switches too, in one AI tool and place. */
export interface AlsoChanged {
  harness: HarnessId;
  skills: string[];
  /** Whether it turns them on, rather than off. */
  on: boolean;
  /** The project's name, when only there; null everywhere. */
  project: string | null;
}

/** A skill in an AI tool, in a bulk change. */
export interface BulkEntry {
  itemId: string;
  name: string;
  harness: HarnessId;
}

/** What a bulk change will do, shown before it's made. */
export interface BulkPreview {
  /** Which preview this is, for {@link setSkillsState}: the app keeps the plan itself (with the files' texts), so only this goes back. */
  shown: number;
  /** The skills it changes. */
  changes: BulkEntry[];
  /** The skills already that way; not counted. */
  unchanged: BulkEntry[];
  /** The skills it can't change, each with why (worded like a single switch's refusal). */
  skipped: (BulkEntry & { reason: TurnFailure })[];
  /** The files it writes that teammates get through git. */
  shared: ShownPath[];
  /** Skills not asked for that it switches too; the UI names them and always asks. */
  also: AlsoChanged[];
}

/**
 * Works out turning each of `turns` on or off everywhere, or in the project
 * in `project` (each saved the way its AI tool does there by default).
 * Reads only. Rejects with a {@link TurnFailure}.
 */
export async function planSkillsState(turns: SkillTurn[], on: boolean, project: string | null = null): Promise<BulkPreview> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<BulkPreview>("plan_skills_state", { turns, on, ...(project ? { project } : {}) });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

/**
 * Makes the change {@link planSkillsState} showed (`shown` is its preview's
 * {@link BulkPreview.shown}): one Activity entry with one Undo. The core plans
 * it again and writes only if that's the same change as the plan the app
 * kept for that preview. Rejects with a {@link TurnFailure}, and nothing is
 * changed.
 */
export async function setSkillsState(turns: SkillTurn[], on: boolean, project: string | null, shown: number): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("set_skills_state", { turns, on, ...(project ? { project } : {}), shown });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

/**
 * Turns one MCP server on or off for one AI tool, everywhere or in the
 * project in `project`, with that AI tool's own off switch (set_mcp_state in
 * app/src-tauri/src/mcp.rs). Resolves with the Activity entry (for Undo);
 * rejects with a {@link TurnFailure}, and nothing is changed.
 */
export async function setMcpState(itemId: string, harness: HarnessId, on: boolean, project: string | null = null, sharing: Sharing | null = null): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("set_mcp_state", { itemId, harness, on, ...(project ? { project } : {}), ...(sharing ? { sharing } : {}) });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

/**
 * "Use Everywhere setting": drops the project's own setting for one skill
 * in one AI tool. Resolves with the Activity entry (for Undo); rejects with
 * a {@link TurnFailure}, and nothing is changed.
 */
export async function followEverywhere(itemId: string, harness: HarnessId, project: string, sharing: Sharing | null = null): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("use_everywhere", { itemId, harness, project, ...(sharing ? { sharing } : {}) });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

// --- Install from a Safety Check (plan_install, install) --------------------

/**
 * Plans installing a skill from check `checkId`'s copy: what the Install
 * dialog shows. Reads only. Rejects with an {@link InstallFailure}
 * ("unknown-check" when the check is no longer kept).
 */
export async function planInstall(checkId: string, choices: InstallChoices): Promise<InstallPlan> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies InstallFailure;
  try {
    return await invoke<InstallPlan>("plan_install", { checkId, choices });
  } catch (error) {
    throw asFailure<InstallFailure>(error);
  }
}

/**
 * Installs exactly `plan`, as the dialog showed it, from the same check's
 * copy. Only the plan's `shown` number goes back: the app kept the plan
 * itself, plans again and installs only if that's the same change.
 * Resolves with the Activity entry (for Undo); rejects with an
 * {@link InstallFailure}, and nothing is changed.
 */
export async function install(checkId: string, plan: InstallPlan): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies InstallFailure;
  try {
    return await invoke<ActivityEntry>("install", { checkId, shown: plan.shown });
  } catch (error) {
    throw asFailure<InstallFailure>(error);
  }
}

// --- Uninstall (plan_uninstall, uninstall; app/src-tauri/src/uninstall.rs) ---

/**
 * The impact preview of uninstalling the library skill `itemId`: every AI
 * tool and file it changes, and what stays. Reads only. Rejects with an
 * {@link UninstallFailure} ("installed-by" for another installer's skill).
 */
export async function planUninstall(itemId: string): Promise<UninstallPlan> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies UninstallFailure;
  try {
    return await invoke<UninstallPlan>("plan_uninstall", { itemId });
  } catch (error) {
    throw asFailure<UninstallFailure>(error);
  }
}

/**
 * Uninstalls exactly what the preview `plan` showed. Only the preview's
 * `shown` number goes back: the app kept the plan itself. Resolves with the
 * one Activity entry (for Undo); rejects with an {@link UninstallFailure}
 * ("changed-outside" when anything changed since the preview), and nothing
 * is changed.
 */
export async function uninstall(plan: UninstallPlan): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies UninstallFailure;
  try {
    return await invoke<ActivityEntry>("uninstall", { shown: plan.shown });
  } catch (error) {
    throw asFailure<UninstallFailure>(error);
  }
}

// --- Pin a copy (pin_skill, unpin_skill; app/src-tauri/src/pin.rs) ----------

/** Why a Pin or Unpin wasn't made; nothing was changed. `library-changed`: the library's copy changed after the pin was planned. */
export type PinFailure = { kind: "refused"; reason: PinError } | { kind: "changed-outside"; file: string } | { kind: "library-changed"; folder: string } | { kind: "other"; message: string } | { kind: "desktop-only" };

/** What a pin change does: pin (true), unpin (false), forget a pin whose copy is gone, or remove a copy whose library skill was uninstalled. */
export type PinAction = boolean | "forget" | "remove";

const PIN_COMMANDS = { forget: "forget_pin", remove: "remove_pinned_copy", pin: "pin_skill", unpin: "unpin_skill" } as const;

/**
 * Pins a copy of the library skill `itemId` in `harness` (or, with `pin`
 * false, unpins it there: `itemId` may be the library skill or its copy;
 * with "forget", forgets a pin whose copy is gone: only its record goes;
 * with "remove", removes a pinned copy whose library skill was uninstalled).
 * Resolves with the one Activity entry (for Undo); rejects with a
 * {@link PinFailure}.
 */
export async function pinSkill(itemId: string, harness: HarnessId, pin: PinAction): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies PinFailure;
  const command = pin === "forget" || pin === "remove" ? PIN_COMMANDS[pin] : pin ? PIN_COMMANDS.pin : PIN_COMMANDS.unpin;
  try {
    return await invoke<ActivityEntry>(command, { itemId, harness });
  } catch (error) {
    throw asFailure<PinFailure>(error);
  }
}

// --- Plugins (list_plugins, set_plugin_state; app/src-tauri/src/plugins.rs) ---

/** How many of each part a plugin brings. */
export interface PluginContents {
  skills: number;
  mcpServers: number;
  commands: number;
  agents: number;
  /** Hook commands the AI tool runs on some event. */
  hooks: number;
}

/** Who a plugin was installed for. */
export type PluginInstalled = { kind: "user" } | { kind: "project"; project: ShownPath } | { kind: "local"; project: ShownPath };

/** Why a plugin can't be turned on or off here (worded by copy.plugins.noSwitch). */
export type PluginNoSwitch = "codexRemotePlugin" | "openCodeIdUnknown" | "openCodeOffElsewhere" | "codexPluginsOff" | "organization";

/** One installed plugin of one AI tool. */
export interface Plugin {
  /** `<tool>:<key>`, like "claude:commit-helper@acme-tools". */
  id: string;
  /** The AI tool's own name for it (`name@marketplace`, or an OpenCode package or file). */
  key: string;
  name: string;
  marketplace: string;
  harness: HarnessId;
  description: string | null;
  version: string | null;
  folder: ShownPath | null;
  contents: PluginContents;
  /** The events its hooks run commands on. */
  hookEvents: string[];
  /** Whether it runs commands or code of its own when it's on. */
  runsCode: boolean;
  state: ItemState;
  /** Whether `state` can't be told: an OpenCode setting may or may not be about it. */
  stateUnknown: boolean;
  installed: PluginInstalled;
  /** Why it has no switch here; null when it has one. */
  noSwitch: PluginNoSwitch | null;
  /** Only in a project's list. */
  project?: ProjectSetting;
}

/** One AI tool's plugins from one marketplace. */
export interface PluginGroup {
  id: string;
  harness: HarnessId;
  marketplace: string;
  /** Where the marketplace comes from (owner/repo, a URL or a folder), when known. */
  repository: string | null;
  plugins: Plugin[];
  counts: GroupCount[];
}

export interface Plugins {
  scope: Scope;
  harnesses: HarnessId[];
  groups: PluginGroup[];
  problems: InventoryProblem[];
}

/** How iskillo knows a bundle's parts belong together. */
export type BundleRecognised = { kind: "known"; repository: string } | { kind: "guessed"; clue: "pluginWithProgramAndHooks" | "includeAndProgram" };

/** Where a hook a bundle brings is defined. */
export type HookFrom = { kind: "plugin"; plugin: string } | { kind: "settings"; file: ShownPath };

/** A line in an instruction file (CLAUDE.md, AGENTS.md): the file it includes, or a section's heading. */
export type InstructionLine = { kind: "include"; file: string } | { kind: "section"; heading: string };

/**
 * One part of a bundle. Skills, MCP servers and plugins are the same entries
 * the other tabs show, and switch with the same commands; programs, hooks and
 * instruction lines are only shown, managed outside iskillo.
 */
export type BundlePart =
  | { kind: "program"; name: string; at: ShownPath }
  | { kind: "plugin"; plugin: Plugin }
  | { kind: "skill"; item: InventoryItem }
  | { kind: "mcpServer"; server: McpServer }
  /** `event` is null when the file names an event no AI tool documents (it isn't shown). */
  | { kind: "hook"; harness: HarnessId; event: string | null; from: HookFrom }
  | { kind: "instructions"; harness: HarnessId; line: InstructionLine; file: ShownPath };

/** One tool the user installed, such as headroom or RTK, with its parts. */
export interface Bundle {
  /** A known tool's id, like "rtk", or "guess:<name>". */
  id: string;
  name: string;
  description: string | null;
  recognised: BundleRecognised;
  parts: BundlePart[];
}

export interface Bundles {
  scope: Scope;
  harnesses: HarnessId[];
  bundles: Bundle[];
  problems: InventoryProblem[];
}

/** The bundles everywhere, or in the project in `project`, or null outside the desktop app. */
export async function listBundles(project: string | null = null): Promise<Bundles | null> {
  if (!inDesktopApp()) return null;
  return invoke<Bundles>("list_bundles", project ? { project } : {});
}

/** Each AI tool's plugins everywhere, or in the project in `project`, or null outside the desktop app. */
export async function listPlugins(project: string | null = null): Promise<Plugins | null> {
  if (!inDesktopApp()) return null;
  return invoke<Plugins>("list_plugins", project ? { project } : {});
}

/**
 * Turns one plugin (by id) on or off for one AI tool with that tool's own
 * switch, everywhere or in the project in `project`. Resolves with the
 * Activity entry (for Undo); rejects with a {@link TurnFailure}.
 */
export async function setPluginState(pluginId: string, harness: HarnessId, on: boolean, project: string | null = null, sharing: Sharing | null = null): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("set_plugin_state", { pluginId, harness, on, ...(project ? { project } : {}), ...(sharing ? { sharing } : {}) });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

// --- Check my setup and first launch (app/src-tauri/src/setup.rs) ------------

/** Whose skills folder something is in: the shared library, or an AI tool's own. */
export type SkillsPlace = "library" | { harness: HarnessId };

/** What a finding is about, with what the UI needs to word it (see findingWords.ts). */
export type SetupFindingKind =
  | { kind: "mismatch"; offIn: HarnessId[]; onIn: HarnessId[]; skills: string[] }
  /**
   * For OpenCode: `extraLinks` are the skills whose extra link in its own folder the fix removes,
   * `linkedIn` those it links into its own folder (found only in Claude Code's), `keptLinks` those whose
   * extra link stays because another skills folder links through it, `otherNames` those
   * listed under more than one folder name (left alone), and `readsClaudeFolder` whether the user
   * still has to stop OpenCode reading Claude Code's folder themselves. `ownFolder` is OpenCode's own
   * skills folder (`~/.config/opencode/skills`, or where `$XDG_CONFIG_HOME` moves it); null for the others.
   */
  | { kind: "seenTwice"; harness: HarnessId; skills: string[]; extraLinks: string[]; linkedIn: string[]; keptLinks: string[]; otherNames: string[]; readsClaudeFolder: boolean; ownFolder: ShownPath | null }
  | { kind: "leftoverFolder"; folder: ShownPath; place: SkillsPlace }
  | { kind: "danglingLink"; link: ShownPath; target: string; place: SkillsPlace; madeAvailable?: string }
  | { kind: "unreadableFile"; file: ShownPath }
  | { kind: "notChecked"; items: NotCheckedItem[] }
  | { kind: "rule"; behaviour: string };

/** Why something wasn't read (worded by copy.check.notChecked.skipped). A file read but not checkable (a program, a packed file, one too large) is a rule finding instead. */
export type SkipReason = "unreadable" | "linkLeavesItem" | "notUnderstood" | "special" | "gitFolder" | "brokenLink" | "package" | "connector";

/** Something installed that wasn't checked whole. */
export interface NotCheckedItem {
  name: string;
  folder: ShownPath;
  /** The first files that weren't (fully) read. */
  skipped: { file: ShownPath; reason: SkipReason }[];
  /** How many more there are. */
  more: number;
}

/** Why iskillo won't make a fix (worded by copy.check.blocked). */
export type FixBlocked =
  | { kind: "wouldAlsoTurnOff"; harness: HarnessId; skills: string[] }
  | { kind: "nameIsAPattern"; harness: HarnessId; skill: string }
  | { kind: "settingsUnusable"; file: string }
  | { kind: "nothingToChange"; harness: HarnessId };

/** A file on this computer and, for text, a line in it. Never the line itself: it can hold a secret. */
export interface SetupLocation {
  file: ShownPath;
  line: number | null;
}

/** One thing Check my setup found. */
export interface SetupFinding {
  /** Names the finding for {@link fixSetupFinding}; changes when the skills it's about do. */
  id: string;
  severity: Severity;
  /** The core's English; the UI words most kinds from `kind`. */
  title: string;
  explanation: string;
  harnesses: HarnessId[];
  /** The item it's about: its id in its own list (`kind`), and the project whose own item it is. Only skills have a page. */
  item: { id: string; name: string; kind: "skill" | "plugin" | "mcpServer"; project: ShownPath | null } | null;
  location: SetupLocation | null;
  alsoIn: SetupLocation[];
  kind: SetupFindingKind;
  /** A fix iskillo can make, offered and never automatic. */
  fix: { label: string; outcome: string; turnOff: { harness: HarnessId; file: ShownPath; skills: number }[] } | null;
  /** Why the fix this kind of finding usually has isn't offered. */
  fixBlocked: FixBlocked | null;
}

/** Something Check my setup covers (worded by copy.check.covered). */
export type Covered = "skillsEverywhere" | "plugins" | "mcpServers" | "projects" | "settingsHooks" | "commandsAndAgents" | "setup";
/** Something installed that it doesn't look into (worded by copy.check.notCovered). */
export type NotCovered = "mcpValues" | "openCodePackages" | "accountConnectors" | "instructionFiles" | "commandsInSettings" | "worktrees";

export interface SetupCheck {
  /** Most severe first. */
  findings: SetupFinding[];
  /** How many skills, plugins, MCP servers, settings files and folders were scanned whole. */
  itemsChecked: number;
  /** How many were scanned except for files a finding names. */
  itemsPartlyChecked: number;
  checked: Covered[];
  notChecked: NotCovered[];
}

/**
 * How far a Check my setup has got (the core's SetupProgress): `checked` of
 * `total` things read, and the one being read now by the name the lists show
 * it under (null once all are done). Never a path or anything from its files.
 */
export interface SetupProgress {
  checked: number;
  total: number;
  reading: string | null;
}

/**
 * Check my setup: reads only. Null outside the desktop app; rejects with the
 * core's message. `onProgress` hears how far it has got as it runs.
 */
export async function checkSetup(onProgress?: (progress: SetupProgress) => void): Promise<SetupCheck | null> {
  if (!inDesktopApp()) return null;
  const channel = new Channel<SetupProgress>();
  if (onProgress) channel.onmessage = onProgress;
  return invoke<SetupCheck>("check_setup", { onProgress: channel });
}

/**
 * Makes the fix a finding offers, through the core's plan and safe-write
 * pipeline. Resolves with the Activity entry (for Undo); rejects with a
 * {@link TurnFailure}, and nothing is changed.
 */
export async function fixSetupFinding(findingId: string): Promise<ActivityEntry> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies TurnFailure;
  try {
    return await invoke<ActivityEntry>("fix_setup_finding", { findingId });
  } catch (error) {
    throw asFailure<TurnFailure>(error);
  }
}

/** Whether iskillo was never opened before, so the walkthrough opens. False when that can't be told. */
export async function firstLaunch(): Promise<boolean> {
  if (!inDesktopApp()) return false;
  try {
    return await invoke<boolean>("first_launch");
  } catch {
    return false;
  }
}

/** Remembers that the walkthrough was closed. */
export async function closeWalkthrough(): Promise<void> {
  if (!inDesktopApp()) return;
  await invoke("close_walkthrough");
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

// --- Clear history (plan_clear_history, clear_history; app/src-tauri/src/history.rs)

/** Why an Activity entry keeps its backups: iskillo didn't finish the change, or didn't finish undoing it. */
export type LeftReason = "unfinished" | "undoing";

/** What Clear history would remove. Sent back as it is to clear exactly that. */
export interface ClearHistory {
  /** The Activity entries whose backups go, oldest first; none can be undone afterwards. */
  entries: number[];
  /** Roughly how many bytes it frees. */
  bytes: number;
  /** Entries that keep their backups, and why. */
  left: { id: number; reason: LeftReason }[];
}

/** What Clear history did. */
export interface ClearedHistory extends ClearHistory {
  /** What couldn't be deleted (another program had it open), relative to iskillo's data folder; the next Clear history tries again. */
  notRemoved: string[];
}

/** Why Clear history wasn't worked out or done; nothing was removed. "changed-since-shown": Activity changed since the preview. */
export type HistoryFailure =
  | { kind: "changed-since-shown" }
  /** Refused partway, and `notPutBack` (in iskillo's data folder) couldn't be moved back: the changes whose backups they hold can no longer be undone; the next Clear history removes them. */
  | { kind: "stopped"; notPutBack: string[]; message: string }
  | { kind: "other"; message: string }
  | { kind: "desktop-only" };

/** The preview of Clear history: how many changes, about how much, and which stay. Reads only. */
export async function planClearHistory(): Promise<ClearHistory> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies HistoryFailure;
  try {
    return await invoke<ClearHistory>("plan_clear_history");
  } catch (error) {
    throw asFailure<HistoryFailure>(error);
  }
}

/**
 * Clears exactly the history the preview `shown` showed. Rejects with a
 * {@link HistoryFailure} ("changed-since-shown" if Activity changed since),
 * and nothing is removed. It can't be undone.
 */
export async function clearHistory(shown: ClearHistory): Promise<ClearedHistory> {
  if (!inDesktopApp()) throw { kind: "desktop-only" } satisfies HistoryFailure;
  try {
    return await invoke<ClearedHistory>("clear_history", { shown });
  } catch (error) {
    throw asFailure<HistoryFailure>(error);
  }
}

// --- Settings and the update check (get_settings, save_settings, update_status)

/** What the user chose on the Settings page. */
export interface Settings {
  /** The AI tool that runs Explain this; null picks the first found of Claude Code and Codex. */
  explainHarness: HarnessId | null;
  /** Whether iskillo asks GitHub, when it opens, for a newer iskillo and for updates to the skills and plugins added from GitHub. */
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

// --- Item Updates (item_updates, check_item_updates, item-updates-changed) --

/** What Item detail knows about an item's Updates. */
export type DetailUpdate = { kind: "available"; version: string | null; link: string | null } | { kind: "autoUpdates" };

/** Which item a check result is about. */
export type Updatable = { kind: "skill"; name: string; repository: string } | { kind: "plugin"; key: string };

/** Whether an item has a newer version. "unknown" is shown as nothing, never as up to date. */
export type UpdateState = { state: "available"; latest: string } | { state: "auto-updates" } | { state: "up-to-date" } | { state: "unknown"; reason: "unreachable" | "notComparable" };

export interface ItemUpdate {
  item: Updatable;
  /** What is installed, as checked (a skill's folder hash, a plugin's version). */
  installed: string;
  state: UpdateState;
  /** Where to see the source on GitHub. */
  link: string | null;
  /** When this state was found (RFC 3339): this check, or an earlier one whose result this offline check kept. */
  foundAt?: string | null;
  /** The My setup rows this result is about: a skill's row; a plugin's row and its skills' rows. */
  itemIds?: string[];
  /** The AI tools with a pinned copy of this skill: an update of the library doesn't reach them. */
  pinned?: HarnessId[];
}

export interface ItemUpdates {
  /** When the check ran (RFC 3339). */
  checkedAt: string;
  items: ItemUpdate[];
}

/** The event the app sends when a background Item Update check kept new results. */
export const ITEM_UPDATES_CHANGED = "item-updates-changed";

/** The last Item Update check's results, without asking GitHub; null when there has been no check, or outside the desktop app. */
export async function itemUpdates(): Promise<ItemUpdates | null> {
  if (!inDesktopApp()) return null;
  return invoke<ItemUpdates | null>("item_updates");
}

/** Asks GitHub for Item Updates now and resolves with the new results. Rejects with the core's message. Never applies an update. */
export async function checkItemUpdates(): Promise<ItemUpdates | null> {
  if (!inDesktopApp()) throw new Error("desktop only");
  return invoke<ItemUpdates | null>("check_item_updates");
}

/** Calls `handler` each time a background check kept new results. Resolves with a function that stops listening. */
export async function onItemUpdatesChanged(handler: () => void): Promise<() => void> {
  if (!inDesktopApp()) return () => undefined;
  return listen(ITEM_UPDATES_CHANGED, () => handler());
}

/** Where new versions of iskillo are published. */
export const RELEASES_URL = "https://github.com/gabrielcpule/iskillo/releases/latest";

/** Commands reject with a tagged object; anything else (a dropped IPC call, say) becomes "other". */
function asFailure<T extends { kind: string }>(error: unknown): T {
  if (error && typeof error === "object" && "kind" in error) return error as T;
  return { kind: "other", message: String(error) } as unknown as T;
}
