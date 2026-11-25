// A stateful stand-in for the core's inventory, Turn on/off and Activity
// commands, inside the page. It keeps the inventory and the Activity log in
// step the way the core does: set_skill_state flips a switch and adds an
// entry; undo_activity flips it back and marks the entry undone. Entries are
// shaped like the core's (see
// a_switch_change_and_its_undo_reach_the_ui_in_the_shape_bridge_core_ts_expects
// in app/src-tauri/src/commands.rs).
import type { Page } from "@playwright/test";
import { INVENTORY, shown } from "./inventory";

export type FakeCoreOptions = {
  inventory?: unknown;
  /** Activity entries already there, newest first. */
  activity?: unknown[];
  /** set_skill_state rejects with this reason. */
  refuseTurn?: string;
  /** undo_activity rejects with this reason. */
  refuseUndo?: string;
  /** set_skill_state waits this long before answering. */
  delayMs?: number;
  /** What detect_tools answers, for Home. */
  detection?: unknown;
};

export const SETTINGS = shown(".claude/settings.json");
export const CODEX_CONFIG = shown(".codex/config.toml");
export const OPENCODE_SETTINGS = shown(".config/opencode/opencode.jsonc");

/** An Activity entry as the core returns it. */
export function entry(id: number, on: boolean, item: string, at: string, undoneAt: string | null = null) {
  return {
    id,
    at,
    summary: `Turn ${on ? "on" : "off"} ${item} in Claude Code everywhere.`,
    steps: [{ harness: "claude", change: { kind: on ? "turnOn" : "turnOff", item }, file: SETTINGS, sharing: null }],
    files: [{ file: SETTINGS, format: "json", backup: `backups/${id}/0-settings.json.before`, written: `backups/${id}/0-settings.json.after` }],
    undoneAt,
  };
}

export async function fakeCore(page: Page, options: FakeCoreOptions = {}) {
  await page.addInitScript(
    ({ options, inventory, settings, codexConfig, opencodeSettings }) => {
      type Item = { id: string; name: string; harnesses: { harness: string; state: string; placement: string }[] };
      type Group = { items: Item[]; counts: { harness: string; on: number; of: number }[] };
      type Entry = { id: number; steps: { harness: string; change: { kind: string; item: string } }[]; undoneAt: string | null; [k: string]: unknown };
      const w = window as unknown as Record<string, unknown>;
      const state = {
        inventory: structuredClone(inventory) as { skills: Group[] },
        entries: structuredClone(options.activity ?? []) as Entry[],
      };
      const calls: { cmd: string; args: Record<string, unknown> }[] = [];
      w.__calls = calls;
      const findItem = (match: (item: Item) => boolean) => {
        for (const group of state.inventory.skills) for (const item of group.items) if (match(item)) return { group, item };
        return null;
      };
      const setState = (group: Group, item: Item, harness: string, on: boolean) => {
        const h = item.harnesses.find((e) => e.harness === harness)!;
        h.state = on ? "on" : "off";
        const c = group.counts.find((x) => x.harness === harness)!;
        c.on = group.items.filter((i) => i.harnesses.some((e) => e.harness === harness && e.placement !== "managedElsewhere" && e.state === "on")).length;
      };
      const later = <T,>(value: () => T, ms = 0) => new Promise<T>((resolve, reject) => setTimeout(() => {
        try {
          resolve(value());
        } catch (error) {
          reject(error);
        }
      }, ms));
      w.isTauri = true;
      w.__TAURI_INTERNALS__ = {
        transformCallback: () => 0,
        invoke: (cmd: string, args: Record<string, unknown> = {}) => {
          calls.push({ cmd, args });
          if (cmd === "list_inventory") return Promise.resolve(structuredClone(state.inventory));
          if (cmd === "detect_tools" && options.detection) return Promise.resolve(structuredClone(options.detection));
          if (cmd === "list_activity") return Promise.resolve(structuredClone(state.entries));
          if (cmd === "set_skill_state") {
            if (options.refuseTurn) return Promise.reject(options.refuseTurn);
            return later(() => {
              const found = findItem((i) => i.id === args.itemId);
              if (!found) throw `there's no skill ${String(args.itemId)}`;
              const on = Boolean(args.on);
              setState(found.group, found.item, String(args.harness), on);
              const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
              const name = found.item.name;
              // Each AI tool's own switch file, as the core writes it.
              const harness = String(args.harness);
              const tool = ({ claude: { name: "Claude Code", file: settings, base: "settings.json", format: "json" }, codex: { name: "Codex", file: codexConfig, base: "config.toml", format: "toml" }, opencode: { name: "OpenCode", file: opencodeSettings, base: "opencode.jsonc", format: "jsonc" } } as const)[harness as "claude"];
              const made: Entry = {
                id,
                at: new Date().toISOString(),
                summary: `Turn ${on ? "on" : "off"} ${name} in ${tool.name} everywhere.`,
                steps: [{ harness, change: { kind: on ? "turnOn" : "turnOff", item: name }, file: tool.file, sharing: null } as never],
                files: [{ file: tool.file, format: tool.format, backup: `backups/${id}/0-${tool.base}.before`, written: `backups/${id}/0-${tool.base}.after` }],
                undoneAt: null,
              };
              state.entries.unshift(made);
              return structuredClone(made);
            }, options.delayMs ?? 0);
          }
          if (cmd === "undo_activity") {
            if (options.refuseUndo) return Promise.reject(options.refuseUndo);
            const made = state.entries.find((e) => e.id === args.id);
            if (!made) return Promise.reject(`there's no Activity entry ${String(args.id)}`);
            if (made.undoneAt) return Promise.reject(`Activity entry ${made.id} was already undone`);
            for (const step of made.steps) {
              const found = findItem((i) => i.name === step.change.item);
              if (found) setState(found.group, found.item, step.harness, step.change.kind !== "turnOn");
            }
            made.undoneAt = new Date().toISOString();
            return Promise.resolve(structuredClone(made));
          }
          return Promise.reject(new Error(`unknown command ${cmd}`));
        },
      };
    },
    { options, inventory: options.inventory ?? INVENTORY, settings: SETTINGS, codexConfig: CODEX_CONFIG, opencodeSettings: OPENCODE_SETTINGS },
  );
}

export async function callsTo(page: Page, cmd: string) {
  const calls = (await page.evaluate(() => (window as unknown as { __calls: { cmd: string; args: Record<string, unknown> }[] }).__calls)) ?? [];
  return calls.filter((c) => c.cmd === cmd);
}
