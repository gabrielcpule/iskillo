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

/** Commands reject with a tagged object; anything else (a dropped IPC call, say) becomes "other". */
function asFailure<T extends { kind: string }>(error: unknown): T {
  if (error && typeof error === "object" && "kind" in error) return error as T;
  return { kind: "other", message: String(error) } as unknown as T;
}
