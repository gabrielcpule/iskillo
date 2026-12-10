// Uninstall with impact preview, as the core serialises it
// (crates/iskillo-core/src/uninstall.rs, app/src-tauri/src/uninstall.rs). The
// commands themselves are in ./core.ts with the others.
import type { HarnessId } from "../harness";
import type { ShownPath } from "./core";
import type { Plan } from "./install";

/** One AI tool that loses the skill. */
export interface UninstallHarness {
  harness: HarnessId;
  /** It reads the library itself, so it stops seeing the skill once its folder is gone. */
  readsLibrary: boolean;
  /** The links it reaches the skill through, which go. */
  links: ShownPath[];
}

/** A link in a project's own files that iskillo leaves, so it will lead nowhere. */
export interface BrokenLink {
  link: ShownPath;
  project: string | null;
}

/** Why a setting about the skill stays. */
export type KeptReason = { kind: "sharedViaGit" } | { kind: "otherSkillsUseIt"; skills: string[] } | { kind: "outsideProject" } | { kind: "pinnedThere" };

/** A setting about the skill that the uninstall leaves as it is. */
export interface KeptSetting {
  harness: HarnessId;
  file: ShownPath;
  project: string | null;
  reason: KeptReason;
}

/** An uninstall worked out but not yet made: what the preview shows. */
export interface UninstallPlan {
  /** Which preview this is, for `uninstall` (./core.ts): the app keeps the plan itself (with the files' texts), so only this goes back. */
  shown: number;
  itemId: string;
  skill: string;
  /** The skill's folder in the library. */
  folder: ShownPath;
  harnesses: UninstallHarness[];
  brokenLinks: BrokenLink[];
  kept: KeptSetting[];
  /** Frozen copies pinned from it, which stay where they are (absent when there are none). */
  pinned?: { harness: HarnessId; copy: ShownPath }[];
  /** The steps and the files it writes (by name only); the first step is the library folder. */
  plan: Plan;
}

/**
 * Why an uninstall wasn't planned or made; nothing was changed.
 * "installed-by": another installer put it there (uninstall it with that
 * installer). "changed-outside": a file or the folder changed after the
 * preview, so look again. "changed-since-shown": the app no longer has the
 * preview that was shown, so look again.
 */
export type UninstallFailure =
  | { kind: "not-found" }
  | { kind: "installed-by"; item: string; installer: "orchestra" }
  | { kind: "comes-with-plugin"; item: string; plugin: string }
  | { kind: "not-in-library"; item: string; folder: ShownPath }
  | { kind: "not-a-folder"; item: string }
  | { kind: "nested-skills"; item: string; nested: string[] }
  | { kind: "changed-outside"; file: string }
  | { kind: "changed-since-shown" }
  | { kind: "other"; message: string }
  | { kind: "desktop-only" };
