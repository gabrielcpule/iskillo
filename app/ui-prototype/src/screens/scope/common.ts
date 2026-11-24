// PROTOTYPE helpers shared by the Scope view variants (data only, no layout).
import { HARNESSES, ITEMS, SOURCES, type HarnessId, type Item, type ItemKind, type SourceId } from "../../fixtures";
import type { ScopeKey, Effective } from "../../store";

export type Status = "all" | "on" | "off";
export type Filters = { q: string; status: Status; source: SourceId | "all"; harness: HarnessId | "all"; needsLook: boolean };
export const DEFAULT_FILTERS: Filters = { q: "", status: "all", source: "all", harness: "all", needsLook: false };

export function filterItems(
  kind: ItemKind,
  f: Filters,
  get: (id: string, h: HarnessId, s: ScopeKey) => Effective,
  scope: ScopeKey,
): Item[] {
  const hs = f.harness === "all" ? HARNESSES.map((h) => h.id) : [f.harness];
  return ITEMS.filter((i) => {
    if (i.kind !== kind) return false;
    if (f.q && !`${i.name} ${i.group ?? ""} ${i.description}`.toLowerCase().includes(f.q.toLowerCase())) return false;
    if (f.source !== "all" && i.source !== f.source) return false;
    if (f.needsLook && !i.needsLook) return false;
    const avail = hs.filter((h) => i.global[h] !== null);
    if (f.harness !== "all" && !avail.length) return false;
    if (f.status !== "all") {
      const anyOn = avail.some((h) => get(i.id, h, scope).on);
      if (f.status === "on" && !anyOn) return false;
      if (f.status === "off" && anyOn) return false;
    }
    return true;
  });
}

export function groupBySource(items: Item[]) {
  const map = new Map<SourceId, Item[]>();
  for (const i of items) {
    if (!map.has(i.source)) map.set(i.source, []);
    map.get(i.source)!.push(i);
  }
  return [...map.entries()].map(([source, list]) => ({ source, label: SOURCES[source].label, detail: SOURCES[source].detail, items: list }));
}

export const KIND_TABS: { kind: ItemKind | "bundle"; label: string }[] = [
  { kind: "skill", label: "Skills" },
  { kind: "mcp", label: "MCP servers" },
  { kind: "plugin", label: "Plugins" },
  { kind: "bundle", label: "Bundles" },
];

export function unavailableReason(i: Item, h: HarnessId) {
  if (i.kind === "plugin") return `${h === "codex" ? "Codex" : "OpenCode"} can't use Claude Code plugins`;
  if (i.source === "orchestra" && h === "codex") return "Codex can't see Orchestra's folder yet. Use Make available in Codex on the group row.";
  if (i.source === "manual" && h === "codex") return "This folder is only in ~/.claude/skills";
  if (i.kind === "mcp") return "Not set up in this AI tool";
  return "Not available";
}

export function placementText(i: Item, h: HarnessId) {
  const p = i.placement[h];
  return {
    native: "Reads it directly",
    linked: "Linked from the Library",
    "linked-elsewhere": "Linked by Orchestra",
    copy: "Its own copy",
    managed: `Managed by ${i.managedBy}`,
    none: "Not available",
  }[p];
}
