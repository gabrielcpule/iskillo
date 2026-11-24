// PROTOTYPE: derived facts about an Item for Item detail (compatibility, placement, Pin, Uninstall).
// Behaviour ported from prototype/ui-install-detail (detail/model.ts), mapped onto this app's fixtures.
import { HARNESS_META, PROJECTS, harnessName, type HarnessId, type Item } from "../fixtures";
import { fileFor, type Effective, type ScopeKey } from "../store";

export type Compat = { level: "works" } | { level: "partial"; why: string } | { level: "unsupported"; why: string };

export function compatFor(i: Item, h: HarnessId): Compat {
  if (i.global[h] === null) {
    if (i.kind === "plugin") return { level: "unsupported", why: `This is a Claude Code plugin. ${harnessName(h)} can't load it.` };
    if (i.source === "account") return { level: "unsupported", why: "Account connectors only exist in Claude." };
    if (i.source === "orchestra") return { level: "unsupported", why: "Codex doesn't read Orchestra's folder. Make it available to link it in; Orchestra keeps owning it." };
    if (i.source === "manual") return { level: "unsupported", why: "This folder is only in Claude Code's skills folder, which Codex doesn't read." };
    return { level: "unsupported", why: `Not set up in ${harnessName(h)}.` };
  }
  const p = i.compat?.[h];
  return p ?? { level: "works" };
}

export type PlacementKind = "native" | "linked" | "pinned" | "managed" | "copy" | "none";
export function placementOf(i: Item, h: HarnessId, pinnedSince?: string): { kind: PlacementKind; label: string; text: string } {
  const name = harnessName(h);
  if (pinnedSince) return { kind: "pinned", label: "Pinned", text: `Frozen copy since ${pinnedSince}. Library updates don't reach ${name}.` };
  switch (i.placement[h]) {
    case "native":
      if (i.source === "orchestra") return { kind: "native", label: "Via Claude's folder", text: `${name} sees it through ~/.claude/skills, where Orchestra linked it.` };
      if (i.source === "manual") return { kind: "native", label: "Via Claude's folder", text: `${name} sees it through ~/.claude/skills.` };
      return i.kind === "skill"
        ? { kind: "native", label: "Reads library", text: `${name} reads it straight from your library.` }
        : { kind: "native", label: "In its settings", text: `Set up in ${name}'s own settings.` };
    case "linked":
      return { kind: "linked", label: "Linked", text: `Linked into ${name}'s skills folder from your library.` };
    case "linked-elsewhere":
      return h === "codex"
        ? { kind: "managed", label: "Managed elsewhere", text: "Linked into Codex from Orchestra's folder. Orchestra still owns and updates it." }
        : { kind: "managed", label: "Managed elsewhere", text: `Linked into ${name} by Orchestra.` };
    case "copy":
      return { kind: "copy", label: "Own copy", text: `A plain folder in ${name}'s skills folder, not in your library.` };
    case "managed":
      return { kind: "managed", label: "Managed elsewhere", text: `Put there by ${i.managedBy}.` };
    default:
      return { kind: "none", label: "Not available", text: compatFor(i, h).level === "unsupported" ? (compatFor(i, h) as { why: string }).why : "Not available." };
  }
}

/** Turn on/off is allowed unless something else owns the switch (account connectors, Plugin-provided MCP Servers). */
export const canToggle = (i: Item, h: HarnessId) => i.global[h] !== null && i.placement[h] !== "managed";

export function managedNote(i: Item): string | null {
  if (i.source === "account") return "This connector comes from your claude.ai account. Turn it on, off or disconnect it in claude.ai, Settings, Connectors.";
  if (i.source === "orchestra") return "Orchestra installed this skill. Update or uninstall it with Orchestra. You can still turn it on or off here.";
  if (i.managedBy?.startsWith("Plugin")) return `This MCP server comes with the ${i.managedBy.replace("Plugin ", "")} plugin. Turn the plugin on or off instead.`;
  return null;
}

export function uninstallBlock(i: Item): string | null {
  if (i.source === "account") return "This connector belongs to your claude.ai account. Disconnect it there.";
  if (i.source === "orchestra") return "Orchestra installed this skill, so uninstall it with Orchestra.";
  if (i.managedBy?.startsWith("Plugin")) return `It comes with the ${i.managedBy.replace("Plugin ", "")} plugin. Uninstall the plugin instead.`;
  return null;
}

export function pinAvailability(i: Item, h: HarnessId, pinnedSince?: string): { can: boolean; why?: string } {
  if (pinnedSince) return { can: false };
  if (i.kind !== "skill") return { can: false, why: "Only skills can be pinned." };
  const p = placementOf(i, h);
  if (p.kind === "managed") return { can: false, why: "Orchestra manages this copy." };
  if (p.kind === "none") return { can: false, why: p.text };
  if (p.kind === "copy") return { can: false, why: "It's already a plain folder that library updates don't touch." };
  const m = HARNESS_META[h];
  if (!m.pinFolder) return { can: false, why: m.pinWhy };
  return { can: true };
}

export type ImpactRow = { harness?: HarnessId; text: string; file: string };
export function uninstallImpact(i: Item, get: (id: string, h: HarnessId, s: ScopeKey) => Effective, pinned: (h: HarnessId) => string | undefined): ImpactRow[] {
  const rows: ImpactRow[] = [];
  if (i.kind === "skill") rows.push({ text: `Remove ${i.name} from your library`, file: `~/.agents/skills/${i.name}/` });
  if (i.kind === "plugin") rows.push({ harness: "claude", text: "Uninstall it with Claude Code's own installer", file: "~/.claude/plugins/" });
  for (const h of ["claude", "codex", "opencode"] as HarnessId[]) {
    if (i.global[h] === null) continue;
    const name = harnessName(h);
    const since = pinned(h);
    if (since) rows.push({ harness: h, text: `Delete the pinned copy in ${name} (frozen since ${since})`, file: `${HARNESS_META[h].pinFolder}${i.name}/` });
    else if (i.placement[h] === "linked") rows.push({ harness: h, text: `Remove the link in ${name}`, file: `~/.claude/skills/${i.name}` });
    else if (i.placement[h] === "native" && i.kind === "skill") rows.push({ harness: h, text: `${name} stops seeing it, because it's gone from the library`, file: HARNESS_META[h].globalSkillFile });
    else if (i.kind === "mcp") rows.push({ harness: h, text: `Remove it from ${name}'s settings`, file: HARNESS_META[h].mcpFile });
    for (const p of PROJECTS) {
      const e = get(i.id, h, p.id);
      if (e.storage)
        rows.push({ harness: h, text: `Clear the ${e.on ? "on" : "off"} setting for ${p.name}${e.storage === "shared" ? ". Teammates will see this change in git" : ""}`, file: fileFor(i, h, p.id, e.storage) });
    }
  }
  return rows;
}
