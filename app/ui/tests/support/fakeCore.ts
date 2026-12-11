// A stateful stand-in for the core's inventory, Turn on/off, Projects and
// Activity commands, inside the page. It keeps the inventories and the
// Activity log in step the way the core does: set_skill_state flips a switch
// (in a project, marking it the project's own setting) and adds an entry;
// use_everywhere puts a project's switch back to its Everywhere state;
// set_mcp_state does the same for an MCP server (refusing one managed
// elsewhere or one its AI tool can't switch there, as the core does);
// undo_activity reverses either and marks the entry undone. Entries are
// shaped like the core's (see
// a_switch_change_and_its_undo_reach_the_ui_in_the_shape_bridge_core_ts_expects
// in app/src-tauri/src/commands.rs).
import type { Page } from "@playwright/test";
import { INVENTORY, shown } from "./inventory";

export type FakeCoreOptions = {
  inventory?: unknown;
  /** Activity entries already there, newest first. */
  activity?: unknown[];
  /** set_skill_state rejects with this reason (a string, or a TurnFailure such as { kind: "changed-outside", … }). */
  refuseTurn?: string | Record<string, unknown>;
  /** set_skill_state, set_mcp_state and set_plugin_state reject with this unless it's asked to save Shared via git (such as { kind: "shared-through-git", … }). */
  refuseJustMeTurn?: Record<string, unknown>;
  /** Just before set_skill_state answers, another tool sets this switch (an outside edit). */
  outsideEditOnTurn?: OutsideEdit;
  /** undo_activity rejects with this reason. */
  refuseUndo?: string;
  /** set_skill_state waits this long before answering. */
  delayMs?: number;
  /** The plan notes set_skill_state's entry carries (see PlanNote in bridge/core.ts). */
  turnNotes?: unknown[];
  /** What detect_tools answers, for Home. */
  detection?: unknown;
  /** What list_projects answers; none by default. */
  projects?: unknown;
  /** What list_inventory answers for each project folder. */
  projectInventories?: Record<string, unknown>;
  /** What list_plugins answers everywhere (see ./plugins.ts); set_plugin_state flips these. */
  plugins?: unknown;
  /** What list_bundles answers everywhere; a switch on a card (set_skill_state, set_mcp_state, set_plugin_state for one of its parts) flips its state there. */
  bundles?: unknown;
  /** What list_plugins answers for each project folder. */
  projectPlugins?: Record<string, unknown>;
  /** What item_detail answers about each item, by id, besides its rows (built from the inventories); an item without facts is not found. */
  itemFacts?: Record<string, unknown>;
  /** What check_setup answers; a string rejects with it. Without it, check_setup isn't known. */
  setupCheck?: unknown;
  /** check_setup waits for {@link releaseCheck}: once (true), or every call for a release of its own ("each"). */
  holdCheck?: boolean | "each";
  /** Whether it's the first launch, until close_walkthrough (remembered across reloads). */
  firstLaunch?: boolean;
  /** fix_setup_finding rejects with this TurnFailure. */
  refuseFix?: Record<string, unknown>;
  /** What plan_skills_state says a bulk change also switches (skills not asked for; see AlsoChanged in bridge/core.ts). */
  bulkAlso?: unknown[];
  /** What plan_uninstall answers, by item id (see fixtures/uninstall-plans.json); an item without one is refused as not found. uninstall takes the item out of the inventory, and undoing it puts it back. */
  uninstallPlans?: Record<string, unknown>;
  /** plan_uninstall rejects with this UninstallFailure. */
  refusePlanUninstall?: Record<string, unknown>;
  /** uninstall rejects with this UninstallFailure, once. */
  refuseUninstall?: Record<string, unknown>;
  /** pin_skill, unpin_skill, forget_pin and remove_pinned_copy reject with this PinFailure. Otherwise they flip the item's `pins` (from itemFacts) for that AI tool, and undoing puts them back. */
  refusePin?: Record<string, unknown>;
  /** What item_updates answers (the last Item Update check, see ItemUpdates in bridge/core.ts); null (never checked) by default. */
  itemUpdates?: unknown;
  /** What check_item_updates answers; item_updates answers it from then on. A string rejects with it. */
  checkedUpdates?: unknown;
  /** make_available rejects with this TurnFailure. */
  refuseMakeAvailable?: Record<string, unknown>;
  /** make_available leaves these skills alone (by id), with the core's reason for each. */
  skipMakeAvailable?: Record<string, Record<string, unknown>>;
};

/** A switch another tool or a person sets outside iskillo. */
export type OutsideEdit = { itemId: string; harness: string; on: boolean };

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
      type Setting = { everywhere: string; setHere: string | null; switch: { kind: string; sharing?: string } };
      type HEntry = { harness: string; state: string; placement?: string; managedBy?: unknown; notPossible?: string | null; project?: Setting };
      type Item = { id: string; name: string; harnesses: HEntry[] };
      type Group = { items: Item[]; counts: { harness: string; on: number; of: number }[] };
      type Inv = { skills: Group[]; mcpServers?: Group[] };
      type Project = { name: string; folder: { path: string; shown: string }; foundIn: string[]; lastUsed: number | null; pinned: boolean; worktrees: unknown[] };
      type Projects = { projects: Project[]; missing: unknown[] };
      type Step = { harness: string; change: { kind: string; item: string }; project?: { path: string } };
      type Entry = { id: number; steps: Step[]; undoneAt: string | null; [k: string]: unknown };
      type PluginItem = { id: string; name: string; harness: string; state: string; noSwitch: string | null; project?: Setting };
      type PluginGroup = { plugins: PluginItem[]; counts: { harness: string; on: number; of: number }[] };
      type PluginList = { groups: PluginGroup[] };
      type BundlePart = { kind: string; item?: Item; server?: Item; plugin?: PluginItem };
      /** What undoing an entry puts back. */
      type Restore = { where: string | null; itemId: string; harness: string; state: string; setHere: string | null };
      const w = window as unknown as Record<string, unknown>;
      const state = {
        inventory: structuredClone(inventory) as Inv,
        projectInventories: structuredClone(options.projectInventories ?? {}) as Record<string, Inv>,
        projects: structuredClone(options.projects ?? { projects: [], missing: [] }) as Projects,
        entries: structuredClone(options.activity ?? []) as Entry[],
        restore: new Map<number, Restore>(),
        plugins: structuredClone(options.plugins ?? null) as PluginList | null,
        projectPlugins: structuredClone(options.projectPlugins ?? {}) as Record<string, PluginList>,
        pluginRestore: new Map<number, { where: string | null; id: string; state: string; setHere: string | null }>(),
        bundles: structuredClone(options.bundles ?? null) as { bundles: { parts: BundlePart[] }[] } | null,
        bulkRestore: new Map<number, Restore[]>(),
        uninstallRestore: new Map<number, { group: Group; item: Item; at: number }>(),
        madeAvailable: new Map<number, { group: Group; item: Item; unseen: unknown[] }[]>(),
        refuseUninstall: options.refuseUninstall ?? null,
        itemUpdates: structuredClone(options.itemUpdates ?? null) as unknown,
        pins: {} as Record<string, unknown[]>,
        pinRestore: new Map<number, { itemId: string; pins: unknown[] }>(),
      };
      // Shown plans stay here, as in the app; the UI sends back only their numbers.
      const bulkShown: string[] = [];
      const uninstallShown = new Map<number, unknown>();
      const pluginsAt = (where: string | null) => (where ? state.projectPlugins[where] : state.plugins);
      const findPlugin = (list: PluginList | null | undefined, id: unknown) => {
        for (const group of list?.groups ?? []) for (const plugin of group.plugins) if (plugin.id === id) return { group, plugin };
        return null;
      };
      const setPlugin = (group: PluginGroup, plugin: PluginItem, on: boolean) => {
        plugin.state = on ? "on" : "off";
        const c = group.counts.find((x) => x.harness === plugin.harness)!;
        c.on = group.plugins.filter((p) => p.noSwitch === null && p.state === "on").length;
      };
      // Check my setup: a fix takes its Finding out, and undoing it puts it back.
      type Fixable = { id: string; kind: { kind: string; skills?: string[]; extraLinks?: string[]; linkedIn?: string[] }; fix: { turnOff: { harness: string; file: unknown }[] } | null };
      const setup = structuredClone(options.setupCheck) as { findings: Fixable[] } | string | undefined;
      const fixed = new Map<number, { finding: Fixable; at: number }>();
      let letCheckGo: () => void = () => undefined;
      const checkMayGo = options.holdCheck ? new Promise<void>((resolve) => (letCheckGo = resolve)) : Promise.resolve();
      // With "each", every check_setup waits for a release of its own, oldest first.
      const heldChecks: (() => void)[] = [];
      const checkWaits = () => (options.holdCheck === "each" ? new Promise<void>((resolve) => heldChecks.push(resolve)) : checkMayGo);
      w.__releaseCheck = () => (options.holdCheck === "each" ? heldChecks.shift()?.() : letCheckGo());
      // check_setup's progress channel (the latest call's), and how many messages it has had.
      let progressChannel: { id: number; sent: number } | null = null;
      w.__sendProgress = (progress: unknown) => {
        if (!progressChannel) return;
        callbacks.get(progressChannel.id)?.({ index: progressChannel.sent++, message: progress });
      };
      const calls: { cmd: string; args: Record<string, unknown> }[] = [];
      w.__calls = calls;
      const inventoryAt = (where: string | null) => (where ? state.projectInventories[where] : state.inventory);
      const findItem = (inv: Inv | undefined, match: (item: Item) => boolean) => {
        for (const group of [...(inv?.skills ?? []), ...(inv?.mcpServers ?? [])]) for (const item of group.items) if (match(item)) return { group, item };
        return null;
      };
      const setState = (group: Group, item: Item, harness: string, on: boolean) => {
        const h = item.harnesses.find((e) => e.harness === harness)!;
        h.state = on ? "on" : "off";
        const c = group.counts.find((x) => x.harness === harness)!;
        c.on = group.items.filter((i) => i.harnesses.some((e) => e.harness === harness && e.placement !== "managedElsewhere" && !e.managedBy && e.state === "on")).length;
      };
      const later = <T,>(value: () => T, ms = 0) => new Promise<T>((resolve, reject) => setTimeout(() => {
        try {
          resolve(value());
        } catch (error) {
          reject(error);
        }
      }, ms));
      const tools = { claude: { name: "Claude Code", file: settings, base: "settings.json", format: "json" }, codex: { name: "Codex", file: codexConfig, base: "config.toml", format: "toml" }, opencode: { name: "OpenCode", file: opencodeSettings, base: "opencode.jsonc", format: "jsonc" } } as const;
      const record = (harness: string, kind: string, name: string, where: string | null, sharing: string | null, restore: Restore) => {
        const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
        const tool = tools[harness as "claude"];
        const project = where ? { path: where, shown: where } : undefined;
        const file = where ? { path: `${where}/.claude/settings.local.json`, shown: `${where}/.claude/settings.local.json` } : tool.file;
        const made: Entry = {
          id,
          at: new Date().toISOString(),
          summary: `${kind} ${name} in ${tool.name}.`,
          steps: [{ harness, change: { kind, item: name }, file, sharing, ...(project ? { project } : {}) } as never],
          files: [{ file, format: tool.format, backup: `backups/${id}/0-${tool.base}.before`, written: `backups/${id}/0-${tool.base}.after` }],
          undoneAt: null,
        };
        state.entries.unshift(made);
        state.restore.set(id, restore);
        return structuredClone(made);
      };
      // In a project, a change an AI tool can save only in the project's shared
      // file waits for the user to choose Shared via git, as the core's does.
      const sharedFiles = { claude: ".claude/settings.json", codex: ".codex/config.toml", opencode: "opencode.json" } as const;
      const waitsForShared = (where: string | null, harness: string, setting: Setting | undefined, args: Record<string, unknown>) =>
        where && setting?.switch.kind === "saves" && setting.switch.sharing === "sharedViaGit" && typeof args.sharing !== "string"
          ? { kind: "choose-shared", harness, file: `${where}/${sharedFiles[harness as "claude"]}` }
          : null;
      // Tauri events: the page listens through plugin:event|listen with a
      // callback id; the test sends an event with __emit (see emitSetupChanged).
      const callbacks = new Map<number, (message: unknown) => void>();
      const listeners = new Map<string, Set<number>>();
      let nextCallback = 1;
      w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (event: string, id: number) => listeners.get(event)?.delete(id) };
      w.__emit = (event: string) => {
        for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload: null });
      };
      // Another tool (or a person) changes a switch's file behind iskillo's back.
      const editOutside = (edit: { itemId: string; harness: string; on: boolean }) => {
        const found = findItem(state.inventory, (i) => i.id === edit.itemId);
        if (found) setState(found.group, found.item, edit.harness, edit.on);
      };
      w.__editOutside = editOutside;
      w.isTauri = true;
      w.__TAURI_INTERNALS__ = {
        transformCallback: (callback: (message: unknown) => void) => {
          const id = nextCallback++;
          callbacks.set(id, callback);
          return id;
        },
        invoke: (cmd: string, args: Record<string, unknown> = {}) => {
          calls.push({ cmd, args });
          if (cmd === "plugin:event|listen") {
            const event = String(args.event);
            if (!listeners.has(event)) listeners.set(event, new Set());
            listeners.get(event)!.add(Number(args.handler));
            return Promise.resolve(Number(args.handler));
          }
          if (cmd === "plugin:event|unlisten") return Promise.resolve(null);
          const where = typeof args.project === "string" ? args.project : null;
          if (cmd === "list_bundles") return state.bundles ? Promise.resolve(structuredClone(state.bundles)) : Promise.reject("no fake bundles");
          if (state.bundles && (cmd === "set_skill_state" || cmd === "set_mcp_state" || cmd === "set_plugin_state")) {
            // A switch on a bundle's card: the part's state flips everywhere it's listed.
            const id = String(cmd === "set_plugin_state" ? args.pluginId : args.itemId);
            const harness = String(args.harness);
            const on = Boolean(args.on);
            let name: string | null = null;
            for (const bundle of state.bundles.bundles)
              for (const part of bundle.parts) {
                const thing = part.item ?? part.server;
                if (thing?.id === id) {
                  const h = thing.harnesses.find((e) => e.harness === harness);
                  if (h) h.state = on ? "on" : "off";
                  name = thing.name;
                }
                if (part.plugin?.id === id) {
                  part.plugin.state = on ? "on" : "off";
                  name = part.plugin.name;
                }
              }
            if (name !== null) {
              const made = record(harness, on ? "turnOn" : "turnOff", name, where, null, { where, itemId: "", harness, state: "", setHere: null });
              state.restore.delete(made.id);
              return later(() => made, options.delayMs ?? 0);
            }
          }
          if (cmd === "list_inventory") {
            const found = inventoryAt(where);
            return found ? Promise.resolve(structuredClone(found)) : Promise.reject(`no fake inventory for ${where}`);
          }
          if (cmd === "item_detail") {
            // Built like the core's: Everywhere (unless it's a project's own
            // item), then each project with its worktrees following it.
            const id = String(args.itemId);
            const facts = (options.itemFacts ?? {})[id] as { source: { kind: string } } | undefined;
            const opened = findItem(inventoryAt(where), (i) => i.id === id);
            if (!facts || !opened) return Promise.reject({ kind: "not-found" });
            const harnesses = (inventoryAt(where) as unknown as { harnesses: string[] }).harnesses;
            const cells = (inv: Inv | undefined) => {
              const found = findItem(inv, (i) => i.id === id)?.item as (Item & { unseen?: { harness: string; reason: unknown }[] }) | undefined;
              return harnesses.map((harness) => ({
                harness,
                entry: found?.harnesses.find((e) => e.harness === harness) ?? null,
                unseen: found?.unseen?.find((u) => u.harness === harness)?.reason ?? null,
              }));
            };
            const own = facts.source.kind === "project";
            const rows: unknown[] = own ? [] : [{ place: { kind: "everywhere" }, cells: cells(state.inventory) }];
            for (const p of state.projects.projects) {
              if (own && p.folder.path !== where) continue;
              const inv = state.projectInventories[p.folder.path];
              if (!inv) continue;
              const projectCells = cells(inv);
              rows.push({ place: { kind: "project", name: p.name, folder: p.folder }, cells: projectCells });
              for (const w of p.worktrees as { name: string; folder: unknown }[]) rows.push({ place: { kind: "worktree", name: w.name, folder: w.folder, follows: p.name }, cells: projectCells });
            }
            const pins = state.pins[id] ?? (facts as { pins?: unknown[] }).pins;
            return Promise.resolve(structuredClone({ ...facts, ...(pins ? { pins } : {}), item: opened.item, harnesses, rows }));
          }
          if (cmd === "detect_tools" && options.detection) return Promise.resolve(structuredClone(options.detection));
          if (cmd === "list_activity") return Promise.resolve(structuredClone(state.entries));
          if (cmd === "list_projects") return Promise.resolve(structuredClone(state.projects));
          if (cmd === "add_project") {
            const folder = String(args.folder);
            if (!folder.startsWith("/")) return Promise.reject(`${folder} isn't a folder`);
            if (!state.projects.projects.some((p) => p.folder.path === folder)) {
              state.projects.projects.push({ name: folder.split("/").filter(Boolean).pop()!, folder: { path: folder, shown: folder }, foundIn: ["added"], lastUsed: null, pinned: false, worktrees: [] });
            }
            return Promise.resolve(structuredClone(state.projects));
          }
          if (cmd === "pin_project") {
            const found = state.projects.projects.find((p) => p.folder.path === args.folder);
            if (found) found.pinned = Boolean(args.pinned);
            state.projects.projects.sort((a, b) => Number(b.pinned) - Number(a.pinned) || (b.lastUsed ?? 0) - (a.lastUsed ?? 0));
            return Promise.resolve(structuredClone(state.projects));
          }
          if (cmd === "set_skill_state") {
            if (options.outsideEditOnTurn) editOutside(options.outsideEditOnTurn);
            if (options.refuseTurn) return Promise.reject(options.refuseTurn);
            if (options.refuseJustMeTurn && args.sharing !== "sharedViaGit") return Promise.reject(options.refuseJustMeTurn);
            const asked = findItem(inventoryAt(where), (i) => i.id === args.itemId);
            const waits = waitsForShared(where, String(args.harness), asked?.item.harnesses.find((e) => e.harness === args.harness)?.project, args);
            if (waits) return Promise.reject(waits);
            return later(() => {
              const found = findItem(inventoryAt(where), (i) => i.id === args.itemId);
              if (!found) throw `there's no skill ${String(args.itemId)}`;
              const on = Boolean(args.on);
              const harness = String(args.harness);
              const h = found.item.harnesses.find((e) => e.harness === harness)!;
              const restore: Restore = { where, itemId: found.item.id, harness, state: h.state, setHere: h.project?.setHere ?? null };
              let sharing: string | null = null;
              if (where && h.project) {
                if (h.project.switch.kind !== "saves") throw `${tools[harness as "claude"].name} can't turn ${found.item.name} on or off for one project`;
                sharing = typeof args.sharing === "string" ? args.sharing : (h.project.switch.sharing ?? null);
                h.project.setHere = (on ? "on" : "off") === h.project.everywhere ? null : sharing;
              }
              setState(found.group, found.item, harness, on);
              const made = record(harness, on ? "turnOn" : "turnOff", found.item.name, where, sharing, restore);
              return options.turnNotes ? { ...made, notes: structuredClone(options.turnNotes) } : made;
            }, options.delayMs ?? 0);
          }
          if (cmd === "plan_skills_state" || cmd === "set_skills_state") {
            // A bulk change, worked out as the core does: each skill as its
            // own switch would be, skipped (with why) or already that way.
            const on = Boolean(args.on);
            const turns = (args.turns ?? []) as { itemId: string; harness: string; sharing?: string }[];
            const inv = inventoryAt(where);
            const preview = { shown: 0, plan: { fake: { turns, on, where } }, changes: [] as unknown[], unchanged: [] as unknown[], skipped: [] as unknown[], shared: [] as unknown[], also: structuredClone(options.bulkAlso ?? []) };
            const todo: { group: Group; item: Item; h: HEntry; harness: string; sharing: string | null }[] = [];
            for (const turn of turns) {
              const found = findItem(inv, (i) => i.id === turn.itemId);
              const tool = tools[turn.harness as "claude"];
              const base = { itemId: turn.itemId, name: found?.item.name ?? turn.itemId, harness: turn.harness };
              const skip = (message: string) => preview.skipped.push({ ...base, reason: { kind: "other", message } });
              if (!found) skip(`there's no skill ${turn.itemId}`);
              else {
                const h = found.item.harnesses.find((e) => e.harness === turn.harness);
                if (!h) skip(`${tool.name} doesn't load ${found.item.name}`);
                else if (h.placement === "managedElsewhere") skip(`${found.item.name} is managed elsewhere (it comes with a plugin, which turns it on and off)`);
                else if (where && h.project && h.project.switch.kind !== "saves") skip(`${tool.name} can't turn ${found.item.name} on or off for one project: its skill switches apply everywhere`);
                else if ((h.state === "on") === on) preview.unchanged.push(base);
                else if (where && options.refuseJustMeTurn && turn.harness === "claude" && turn.sharing !== "sharedViaGit") preview.skipped.push({ ...base, reason: options.refuseJustMeTurn });
                else {
                  const sharing = where && h.project ? (turn.sharing ?? h.project.switch.sharing ?? null) : null;
                  const name = turn.harness === "opencode" ? "opencode.jsonc" : ".claude/settings.json";
                  const file = { path: `${where}/${name}`, shown: `${where}/${name}` };
                  // As the core (#57): a team file is written only when Shared via git was chosen.
                  if (sharing === "sharedViaGit" && turn.sharing !== "sharedViaGit") preview.skipped.push({ ...base, reason: { kind: "choose-shared", harness: turn.harness, file: file.shown } });
                  else {
                    preview.changes.push(base);
                    if (sharing === "sharedViaGit" && !preview.shared.some((f) => (f as { path: string }).path === file.path)) preview.shared.push(file);
                    todo.push({ group: found.group, item: found.item, h, harness: turn.harness, sharing });
                  }
                }
              }
            }
            if (cmd === "plan_skills_state") {
              // As the app: the plan stays here, and the preview carries only its number.
              bulkShown.push(JSON.stringify(preview.plan));
              preview.shown = bulkShown.length;
              return later(() => structuredClone(preview), options.delayMs ?? 0);
            }
            if (options.refuseTurn) return Promise.reject(options.refuseTurn);
            if (bulkShown[Number(args.shown) - 1] !== JSON.stringify(preview.plan)) return Promise.reject({ kind: "changed-since-shown" });
            if (todo.length === 0) return Promise.reject({ kind: "nothing-to-change" });
            return later(() => {
              const restores: Restore[] = [];
              const steps: Step[] = [];
              for (const t of todo) {
                restores.push({ where, itemId: t.item.id, harness: t.harness, state: t.h.state, setHere: t.h.project?.setHere ?? null });
                if (where && t.h.project) t.h.project.setHere = (on ? "on" : "off") === t.h.project.everywhere ? null : t.sharing;
                setState(t.group, t.item, t.harness, on);
                const tool = tools[t.harness as "claude"];
                const file = where ? { path: `${where}/.claude/settings.local.json`, shown: `${where}/.claude/settings.local.json` } : tool.file;
                steps.push({ harness: t.harness, change: { kind: on ? "turnOn" : "turnOff", item: t.item.name }, file, sharing: t.sharing, ...(where ? { project: { path: where, shown: where } } : {}) } as never);
              }
              const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
              const made: Entry = { id, at: new Date().toISOString(), summary: `Turn ${on ? "on" : "off"} ${todo.length} skills.`, steps, files: [], undoneAt: null };
              state.entries.unshift(made);
              state.bulkRestore.set(id, restores);
              return structuredClone(made);
            }, options.delayMs ?? 0);
          }
          if (cmd === "set_mcp_state") {
            if (options.refuseTurn) return Promise.reject(options.refuseTurn);
            if (options.refuseJustMeTurn && args.sharing !== "sharedViaGit") return Promise.reject(options.refuseJustMeTurn);
            const asked = findItem(inventoryAt(where), (i) => i.id === args.itemId)?.item.harnesses.find((e) => e.harness === args.harness);
            const waits = asked && !asked.managedBy && !asked.notPossible ? waitsForShared(where, String(args.harness), asked.project, args) : null;
            if (waits) return Promise.reject(waits);
            return later(() => {
              const found = findItem(inventoryAt(where), (i) => i.id === args.itemId);
              if (!found) throw { kind: "other", message: `there's no MCP server ${String(args.itemId)}` };
              const on = Boolean(args.on);
              const harness = String(args.harness);
              const h = found.item.harnesses.find((e) => e.harness === harness)!;
              if (h.managedBy) throw { kind: "other", message: `${found.item.name} is managed elsewhere` };
              if (h.notPossible) throw { kind: "other", message: `${tools[harness as "claude"].name} can't turn ${found.item.name} on or off here` };
              const restore: Restore = { where, itemId: found.item.id, harness, state: h.state, setHere: h.project?.setHere ?? null };
              let sharing: string | null = null;
              if (where && h.project) {
                sharing = typeof args.sharing === "string" ? args.sharing : (h.project.switch.sharing ?? null);
                h.project.setHere = (on ? "on" : "off") === h.project.everywhere ? null : sharing;
              }
              setState(found.group, found.item, harness, on);
              return record(harness, on ? "turnOn" : "turnOff", found.item.name, where, sharing, restore);
            }, options.delayMs ?? 0);
          }
          if (cmd === "use_everywhere") {
            const found = findItem(inventoryAt(where), (i) => i.id === args.itemId);
            if (!found) return Promise.reject(`there's no skill ${String(args.itemId)}`);
            const harness = String(args.harness);
            const h = found.item.harnesses.find((e) => e.harness === harness)!;
            if (!h.project?.setHere) return Promise.reject(`${found.item.name} already follows the Everywhere setting`);
            // Taking it out of the team's file waits for the choice, as the core's does.
            if (where && h.project.setHere === "sharedViaGit" && typeof args.sharing !== "string") {
              return Promise.reject({ kind: "choose-shared", harness, file: `${where}/${sharedFiles[harness as "claude"]}` });
            }
            const restore: Restore = { where, itemId: found.item.id, harness, state: h.state, setHere: h.project.setHere };
            const sharing = h.project.setHere;
            h.project.setHere = null;
            setState(found.group, found.item, harness, h.project.everywhere === "on");
            return Promise.resolve(record(harness, "useEverywhere", found.item.name, where, sharing, restore));
          }
          if (cmd === "list_plugins") {
            const found = pluginsAt(where);
            return found ? Promise.resolve(structuredClone(found)) : Promise.reject(`no fake plugins for ${where}`);
          }
          if (cmd === "set_plugin_state") {
            if (options.refuseJustMeTurn && args.sharing !== "sharedViaGit") return Promise.reject(options.refuseJustMeTurn);
            if (options.refuseTurn) return Promise.reject(options.refuseTurn);
            const asked = findPlugin(pluginsAt(where), args.pluginId)?.plugin;
            const waits = asked && !asked.noSwitch ? waitsForShared(where, asked.harness, asked.project, args) : null;
            if (waits) return Promise.reject(waits);
            return later(() => {
              const found = findPlugin(pluginsAt(where), args.pluginId);
              if (!found) throw `there's no plugin ${String(args.pluginId)}`;
              const { group, plugin } = found;
              if (plugin.noSwitch) throw `${plugin.name} has no switch here`;
              const on = Boolean(args.on);
              const restored = { where, id: plugin.id, state: plugin.state, setHere: plugin.project?.setHere ?? null };
              let sharing: string | null = null;
              if (where && plugin.project) {
                if (plugin.project.switch.kind !== "saves") throw `can't turn ${plugin.name} on or off for one project`;
                sharing = typeof args.sharing === "string" ? args.sharing : (plugin.project.switch.sharing ?? null);
                plugin.project.setHere = (on ? "on" : "off") === plugin.project.everywhere ? null : sharing;
              }
              setPlugin(group, plugin, on);
              const made = record(plugin.harness, on ? "turnOn" : "turnOff", plugin.name, where, sharing, { where, itemId: "", harness: plugin.harness, state: "", setHere: null });
              state.restore.delete(made.id);
              state.pluginRestore.set(made.id, restored);
              const stored = state.entries.find((e) => e.id === made.id)!;
              for (const step of stored.steps) (step as Step & { kind?: string }).kind = "plugin";
              return structuredClone(stored);
            }, options.delayMs ?? 0);
          }
          if (cmd === "item_updates") return Promise.resolve(structuredClone(state.itemUpdates));
          if (cmd === "check_item_updates") {
            if (typeof options.checkedUpdates === "string") return Promise.reject(options.checkedUpdates);
            state.itemUpdates = structuredClone(options.checkedUpdates ?? null);
            return later(() => structuredClone(state.itemUpdates), options.delayMs ?? 0);
          }
          if (cmd === "first_launch") return Promise.resolve(Boolean(options.firstLaunch) && !localStorage.getItem("fake-walkthrough-closed"));
          if (cmd === "close_walkthrough") {
            localStorage.setItem("fake-walkthrough-closed", "yes");
            return Promise.resolve(null);
          }
          if (cmd === "check_setup" && setup) {
            const channel = args.onProgress as { id: number } | undefined;
            progressChannel = channel ? { id: channel.id, sent: 0 } : null;
            return checkWaits().then(() => (typeof setup === "string" ? Promise.reject(setup) : structuredClone(setup)));
          }
          if (cmd === "fix_setup_finding") {
            if (options.refuseFix) return Promise.reject(options.refuseFix);
            const findings = typeof setup === "object" ? setup.findings : [];
            const at = findings.findIndex((f) => f.id === args.findingId);
            const finding = findings[at];
            if (!finding?.fix) return Promise.reject({ kind: "other", message: "your setup changed since this was found, so nothing was written; check again" });
            findings.splice(at, 1);
            const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
            // Fix duplicates removes and makes links in OpenCode's own skills folder; the others turn skills off.
            const links = (kind: string, items: string[] | undefined) => (items ?? []).map((item) => ({ harness: "opencode", change: { kind, item }, file: { path: `/home/u/.config/opencode/skills/${item}`, shown: `~/.config/opencode/skills/${item}` }, sharing: null }));
            const steps =
              finding.kind.kind === "seenTwice"
                ? [...links("unlink", finding.kind.extraLinks), ...links("link", finding.kind.linkedIn)]
                : finding.fix.turnOff.flatMap((t) => (finding.kind.skills ?? []).map((item) => ({ harness: t.harness, change: { kind: "turnOff", item }, file: t.file, sharing: null })));
            const made: Entry = { id, at: new Date().toISOString(), summary: "Fix.", steps, files: finding.fix.turnOff.map((t) => ({ file: t.file, format: "json", backup: null, written: null })), undoneAt: null };
            state.entries.unshift(made);
            fixed.set(id, { finding, at });
            return Promise.resolve(structuredClone(made));
          }
          if (cmd === "plan_uninstall") {
            if (options.refusePlanUninstall) return Promise.reject(options.refusePlanUninstall);
            const plan = (options.uninstallPlans ?? {})[String(args.itemId)];
            const there = findItem(state.inventory, (i) => i.id === args.itemId);
            if (plan && there) uninstallShown.set((plan as { shown: number }).shown, plan);
            return plan && there ? later(() => structuredClone(plan), options.delayMs ?? 0) : Promise.reject({ kind: "not-found" });
          }
          if (cmd === "uninstall") {
            if (state.refuseUninstall) {
              const refusal = state.refuseUninstall;
              state.refuseUninstall = null;
              return Promise.reject(refusal);
            }
            type Shown = { itemId: string; plan: { summary: string; steps: Step[]; files: { file: unknown; format: string }[] } };
            const shown = uninstallShown.get(Number(args.shown)) as Shown | undefined;
            if (!shown) return Promise.reject({ kind: "changed-since-shown" });
            const found = findItem(state.inventory, (i) => i.id === shown.itemId);
            if (!found) return Promise.reject({ kind: "not-found" });
            const at = found.group.items.indexOf(found.item);
            found.group.items.splice(at, 1);
            const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
            const made: Entry = {
              id,
              at: new Date().toISOString(),
              summary: shown.plan.summary,
              steps: structuredClone(shown.plan.steps),
              files: shown.plan.files.map((f, n) => ({ file: f.file, format: f.format, backup: `backups/${id}/${n}.before`, written: `backups/${id}/${n}.after` })),
              undoneAt: null,
            };
            state.entries.unshift(made);
            state.uninstallRestore.set(id, { group: found.group, item: found.item, at });
            return Promise.resolve(structuredClone(made));
          }
          if (cmd === "make_available") {
            // Like the core: each Orchestra skill Codex can't see gets a link in Codex's folder, off there; one entry.
            if (options.refuseMakeAvailable) return Promise.reject(options.refuseMakeAvailable);
            type Unseen = Item & { unseen?: { harness: string; reason: { kind: string } }[] };
            const made: { group: Group; item: Item; unseen: unknown[] }[] = [];
            const steps: Step[] = [];
            const skipped: { itemId: string; reason: Record<string, unknown> }[] = [];
            for (const asked of args.itemIds as string[]) {
              const skip = options.skipMakeAvailable?.[asked];
              if (skip) {
                skipped.push({ itemId: asked, reason: skip });
                continue;
              }
              const found = findItem(state.inventory, (i) => i.id === asked);
              const item = found?.item as Unseen | undefined;
              if (!found || !item || !item.unseen?.some((u) => u.harness === "codex" && u.reason.kind === "orchestraFolder")) continue;
              made.push({ group: found.group, item, unseen: structuredClone(item.unseen) });
              item.unseen = item.unseen.filter((u) => u.harness !== "codex");
              item.harnesses.push({ harness: "codex", state: "off", placement: "linked", seenAt: [{ path: `/home/sam/.codex/skills/${item.name}`, shown: `~/.codex/skills/${item.name}` }] } as HEntry);
              const c = found.group.counts.find((x) => x.harness === "codex");
              if (c) c.of += 1;
              steps.push({ harness: "codex", change: { kind: "link", item: item.name } } as Step, { harness: "codex", change: { kind: "turnOff", item: item.name } } as Step);
            }
            if (made.length === 0) return Promise.reject({ kind: "other", message: "Codex already sees it. Nothing was changed." });
            const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
            const entry: Entry = { id, at: new Date().toISOString(), summary: "Make available in Codex.", steps, files: [{ file: codexConfig, format: "toml", backup: null, written: null }], undoneAt: null };
            state.entries.unshift(entry);
            state.madeAvailable.set(id, made);
            return Promise.resolve(structuredClone({ entry, skipped }));
          }
          if (cmd === "pin_skill" || cmd === "unpin_skill" || cmd === "forget_pin" || cmd === "remove_pinned_copy") {
            if (options.refusePin) return Promise.reject(options.refusePin);
            const pinning = cmd === "pin_skill";
            const forgetting = cmd === "forget_pin";
            const removing = cmd === "remove_pinned_copy";
            const itemId = String(args.itemId);
            const harness = String(args.harness);
            const facts = (options.itemFacts ?? {})[itemId] as { pins?: { harness: string; pin: unknown }[] } | undefined;
            const found = findItem(state.inventory, (i) => i.id === itemId) as { item: Item & { folder: unknown } } | null;
            if (!facts || !found) return Promise.reject({ kind: "refused", reason: { kind: "notFound", item: itemId } });
            const before = structuredClone((state.pins[itemId] ?? facts.pins ?? []) as { harness: string; pin: unknown }[]);
            const name = found.item.name;
            const folder = harness === "codex" ? ".codex/skills" : ".claude/skills";
            const copy = { path: `${(found.item.folder as { path: string }).path.split("/.agents/")[0]}/${folder}/${name}`, shown: `~/${folder}/${name}` };
            const after = removing ? { state: "unavailable", reason: { kind: "notPinned", item: name, harness } } : pinning ? { state: "pinned", since: "2026-12-01T10:00:00Z", copy, library: found.item.folder, unpin: null } : { state: "available" };
            state.pins[itemId] = before.map((p) => (p.harness !== harness ? p : { harness, pin: after }));
            const pinsFile = { path: "/data/pins.json", shown: "iskillo's data folder/pins.json" };
            const id = Math.max(0, ...state.entries.map((e) => e.id)) + 1;
            const made: Entry = {
              id,
              at: new Date().toISOString(),
              summary: removing ? `Remove the copy of ${name} pinned for ${harness}.` : pinning ? `Pin a copy of ${name} for ${harness}.` : `Unpin ${name} for ${harness}.`,
              steps: [{ harness, change: { kind: removing ? "removePinnedCopy" : forgetting ? "forgetPin" : pinning ? "pin" : "unpin", item: name } } as Step],
              ...(pinning && harness === "claude" ? { notes: [{ kind: "npxSkillsReplacesPin", harness, skill: name }] } : {}),
              files: [{ file: pinsFile, format: "json", backup: null, written: `backups/${id}/0.after` }],
              undoneAt: null,
            };
            state.entries.unshift(made);
            state.pinRestore.set(id, { itemId, pins: before });
            return Promise.resolve(structuredClone(made));
          }
          if (cmd === "undo_activity") {
            if (options.refuseUndo) return Promise.reject(options.refuseUndo);
            const refound = fixed.get(Number(args.id));
            if (refound && typeof setup === "object") setup.findings.splice(refound.at, 0, refound.finding);
            const made = state.entries.find((e) => e.id === args.id);
            if (!made) return Promise.reject(`there's no Activity entry ${String(args.id)}`);
            if (made.undoneAt) return Promise.reject(`Activity entry ${made.id} was already undone`);
            const restore = state.restore.get(made.id);
            const pluginRestore = state.pluginRestore.get(made.id);
            const bulkRestore = state.bulkRestore.get(made.id);
            const uninstalled = state.uninstallRestore.get(made.id);
            const unpinned = state.pinRestore.get(made.id);
            const linkedIn = state.madeAvailable.get(made.id);
            if (linkedIn) {
              for (const m of linkedIn) {
                m.item.harnesses = m.item.harnesses.filter((e) => e.harness !== "codex");
                (m.item as Item & { unseen: unknown[] }).unseen = m.unseen;
                const c = m.group.counts.find((x) => x.harness === "codex");
                if (c) c.of -= 1;
              }
            } else if (unpinned) {
              state.pins[unpinned.itemId] = unpinned.pins;
              // Like the core's (Iskillo::undo), the entry comes back with its
              // own forward steps, marked undone below.
            } else if (uninstalled) {
              uninstalled.group.items.splice(uninstalled.at, 0, uninstalled.item);
            } else if (bulkRestore) {
              for (const r of bulkRestore) {
                const found = findItem(inventoryAt(r.where), (i) => i.id === r.itemId);
                if (!found) continue;
                const h = found.item.harnesses.find((e) => e.harness === r.harness)!;
                if (h.project) h.project.setHere = r.setHere;
                setState(found.group, found.item, r.harness, r.state === "on");
              }
            } else if (pluginRestore) {
              const found = findPlugin(pluginsAt(pluginRestore.where), pluginRestore.id);
              if (found) {
                if (found.plugin.project) found.plugin.project.setHere = pluginRestore.setHere;
                setPlugin(found.group, found.plugin, pluginRestore.state === "on");
              }
            } else if (restore) {
              const found = findItem(inventoryAt(restore.where), (i) => i.id === restore.itemId);
              if (found) {
                const h = found.item.harnesses.find((e) => e.harness === restore.harness)!;
                if (h.project) h.project.setHere = restore.setHere;
                setState(found.group, found.item, restore.harness, restore.state === "on");
              }
            } else {
              for (const step of made.steps) {
                // Links made or removed (Fix duplicates) switch nothing.
                if (step.change.kind !== "turnOn" && step.change.kind !== "turnOff") continue;
                const found = findItem(state.inventory, (i) => i.name === step.change.item);
                if (found) setState(found.group, found.item, step.harness, step.change.kind !== "turnOn");
              }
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

/** Another tool sets a switch outside iskillo; nothing tells the page until {@link emitSetupChanged}. */
export async function editOutside(page: Page, edit: OutsideEdit) {
  await page.evaluate((edit) => (window as unknown as { __editOutside: (e: OutsideEdit) => void }).__editOutside(edit), edit);
}

/** The app's file watcher says the setup changed outside iskillo. */
export async function emitSetupChanged(page: Page) {
  await page.evaluate(() => (window as unknown as { __emit: (event: string) => void }).__emit("setup-changed"));
}

/** The core says how far the check_setup under way has got (see SetupProgress in bridge/core.ts). */
export async function sendProgress(page: Page, progress: { checked: number; total: number; reading: string | null }) {
  await page.evaluate((progress) => (window as unknown as { __sendProgress: (p: unknown) => void }).__sendProgress(progress), progress);
}

/** Lets a check_setup held with `holdCheck` answer (with "each", the oldest one waiting). */
export async function releaseCheck(page: Page) {
  await page.evaluate(() => (window as unknown as { __releaseCheck: () => void }).__releaseCheck());
}

export async function callsTo(page: Page, cmd: string) {
  const calls = (await page.evaluate(() => (window as unknown as { __calls: { cmd: string; args: Record<string, unknown> }[] }).__calls)) ?? [];
  return calls.filter((c) => c.cmd === cmd);
}
