// The UI's only way to reach iskillo-core: one typed function per Tauri
// command in app/src-tauri/src/commands.rs. Components call these, never
// `invoke` directly, so command names and argument shapes live in one place.
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { HarnessId } from "../harness";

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
