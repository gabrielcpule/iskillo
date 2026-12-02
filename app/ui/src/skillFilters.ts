// Search and filters for the skills table in My setup, and which switches a
// bulk change can reach. Pure functions over the core's inventory.
import type { GroupCount, HarnessEntry, Inventory, InventoryItem, SetupCheck, SourceGroup } from "./bridge/core";
import type { HarnessId } from "./harness";

export type Status = "all" | "on" | "off";

export type Filters = {
  /** Words to find in a skill's name, description or category. */
  query: string;
  /** "on": on in at least one AI tool shown; "off": off in every one. */
  status: Status;
  /** A Source group's id, or "all". */
  source: string;
  /** One AI tool's column only, or "all". */
  tool: HarnessId | "all";
  /** In a project: only skills with a setting of the project's own. */
  changedHere: boolean;
  /** Only skills Check my setup has a finding about. */
  hasFindings: boolean;
};

export const NO_FILTERS: Filters = { query: "", status: "all", source: "all", tool: "all", changedHere: false, hasFindings: false };

/** Whether any filter narrows the table. */
export function filtering(filters: Filters): boolean {
  return filters.query.trim() !== "" || filters.status !== "all" || filters.source !== "all" || filters.tool !== "all" || filters.changedHere || filters.hasFindings;
}

/**
 * Whether a bulk change can switch this entry: one iskillo switches (not
 * managed elsewhere, not left to the organization or to Claude Code's own
 * listing value) and, in a project, one its AI tool can set there. The same
 * as a switch that isn't read only in the table.
 */
export function switchable(entry: HarnessEntry | undefined): entry is HarnessEntry {
  if (!entry || entry.placement === "managedElsewhere" || entry.noSwitch) return false;
  return entry.project?.switch.kind !== "notPossible";
}

/** The skills Check my setup has findings about: by id, or by name for findings about many skills. */
export type FindingsOf = { ids: ReadonlySet<string>; names: ReadonlySet<string> };

export function findingsOf(check: SetupCheck | null): FindingsOf {
  const ids = new Set<string>();
  const names = new Set<string>();
  for (const finding of check?.findings ?? []) {
    if (finding.item) ids.add(finding.item.id);
    if (finding.kind.kind === "mismatch" || finding.kind.kind === "seenTwice") for (const name of finding.kind.skills) names.add(name);
  }
  return { ids, names };
}

export function hasFindings(item: InventoryItem, findings: FindingsOf): boolean {
  return findings.ids.has(item.id) || findings.names.has(item.name);
}

/** Whether the project has a setting of its own for the skill in any AI tool. */
export function changedHere(item: InventoryItem): boolean {
  return item.harnesses.some((e) => e.project?.setHere != null);
}

/** The AI tools whose columns show. */
export function toolsShown(inventory: Inventory, filters: Filters): HarnessId[] {
  return filters.tool === "all" ? inventory.harnesses : inventory.harnesses.filter((h) => h === filters.tool);
}

/** The groups and skills that match, in the core's order; groups left empty are dropped. */
export function filterGroups(inventory: Inventory, filters: Filters, findings: FindingsOf): SourceGroup[] {
  const tools = toolsShown(inventory, filters);
  const words = filters.query.trim().toLowerCase();
  const matches = (item: InventoryItem) => {
    if (words && ![item.name, item.description ?? "", item.category ?? ""].join(" ").toLowerCase().includes(words)) return false;
    if (filters.changedHere && !changedHere(item)) return false;
    if (filters.hasFindings && !hasFindings(item, findings)) return false;
    const seen = item.harnesses.filter((e) => tools.includes(e.harness));
    if (filters.tool !== "all" && seen.length === 0) return false;
    const anyOn = seen.some((e) => e.state === "on");
    if (filters.status === "on" && !anyOn) return false;
    if (filters.status === "off" && (anyOn || seen.length === 0)) return false;
    return true;
  };
  return inventory.skills
    .filter((group) => filters.source === "all" || group.id === filters.source)
    .map((group) => {
      const items = group.items.filter(matches);
      return items.length === group.items.length ? group : { ...group, items, counts: countsOf(items, inventory.harnesses) };
    })
    .filter((group) => group.items.length > 0);
}

/** "x of y on" per AI tool for the skills shown, counted as the core counts a group. */
function countsOf(items: InventoryItem[], harnesses: HarnessId[]): GroupCount[] {
  return harnesses.map((harness) => {
    const entries = items.flatMap((item) => item.harnesses.filter((e) => e.harness === harness));
    const own = entries.filter((e) => e.placement !== "managedElsewhere");
    return { harness, on: own.filter((e) => e.state === "on").length, of: own.length, managedElsewhere: entries.length - own.length };
  });
}
