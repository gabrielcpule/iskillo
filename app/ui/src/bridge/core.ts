// The UI's only way to reach iskillo-core: one typed function per Tauri
// command in app/src-tauri/src/commands.rs. Components call these, never
// `invoke` directly, so command names and argument shapes live in one place.
import { invoke, isTauri } from "@tauri-apps/api/core";

/** True inside the desktop app; false in a plain browser (the Vite dev server, UI tests). */
export function inDesktopApp(): boolean {
  return isTauri();
}

/** The version of iskillo's core, or null outside the desktop app. */
export async function coreVersion(): Promise<string | null> {
  if (!inDesktopApp()) return null;
  return invoke<string>("core_version");
}
