// PROTOTYPE: install targeting state and the plain-language plan derived from it.
// Ported from prototype/ui-install-detail (install/model.ts), mapped onto this app's fixtures.
import { useMemo, useState } from "react";
import { HARNESSES, HARNESS_META, PROJECTS, defaultStorage, harnessName, type HarnessId, type Item, type SafetyFixture, type Storage } from "../fixtures";
import type { Compat } from "./itemFacts";

export type Tone = "add" | "on" | "off" | "note" | "warn";
export type PlanStep = { harness?: HarnessId; tone: Tone; text: string; file?: string; storage?: Storage };

export type InstallEntry = { fx: SafetyFixture; compat: Record<HarnessId, Compat>; high: boolean };

export function entryFor(fx: SafetyFixture): InstallEntry {
  const compat: Record<HarnessId, Compat> =
    fx.kind === "plugin"
      ? {
          claude: { level: "works" },
          codex: { level: "unsupported", why: "This is a Claude Code plugin. Codex can't load it. Its skill would work in Codex, but installing parts separately isn't available yet." },
          opencode: { level: "unsupported", why: "This is a Claude Code plugin. OpenCode can't load it." },
        }
      : {
          claude: { level: "works" },
          codex: { level: "works" },
          opencode: { level: "partial", why: "It asks for limited tools (allowed-tools). OpenCode ignores that, so the skill can use any tool." },
        };
  return { fx, compat, high: fx.findings.some((f) => f.severity === "high") };
}

export type Choices = { targets: Record<HarnessId, boolean>; scope: string; storage: Record<HarnessId, Storage>; turnOnNow: boolean; riskAck: boolean };

export function defaultChoices(e: InstallEntry, wantOn: boolean): Choices {
  const targets = {} as Record<HarnessId, boolean>;
  for (const h of HARNESSES) targets[h.id] = e.compat[h.id].level !== "unsupported";
  return {
    targets,
    scope: "global",
    storage: { claude: "just-me", codex: "just-me", opencode: "just-me" },
    turnOnNow: e.high ? false : wantOn, // Q13: high risk starts off; the one risk gate is in the dialog
    riskAck: false,
  };
}

const projectOf = (id: string) => PROJECTS.find((p) => p.id === id)!;

export function buildPlan(e: InstallEntry, c: Choices): { steps: PlanStep[]; blockers: string[] } {
  const steps: PlanStep[] = [];
  const blockers: string[] = [];
  const isProject = c.scope !== "global";
  const p = isProject ? projectOf(c.scope) : null;
  const on = c.turnOnNow;
  const name = e.fx.name;
  const pf = (h: HarnessId) => {
    if (!p) return null;
    const m = HARNESS_META[h];
    if (c.storage[h] === "shared") return m.sharedFile(p.path);
    return m.justMe ? m.justMe(p.path) : null;
  };

  if (e.fx.kind === "skill") steps.push({ tone: "add", text: `Add ${name} to your library`, file: `~/.agents/skills/${name}/` });

  for (const h of HARNESSES) {
    const compat = e.compat[h.id];
    const ticked = c.targets[h.id];
    const m = HARNESS_META[h.id];
    if (compat.level === "unsupported") {
      steps.push({ harness: h.id, tone: "note", text: `Not installed. ${compat.why}` });
      continue;
    }
    if (isProject && ticked && c.storage[h.id] === "just-me" && !m.justMe) {
      blockers.push(`${h.name} can't keep this to just you. Choose Shared via git for ${h.name}, or untick it.`);
    }
    const file = pf(h.id);
    const storage = c.storage[h.id];

    if (e.fx.kind === "skill") {
      if (m.reads === "linked") {
        if (!ticked) {
          steps.push({ harness: h.id, tone: "note", text: "Won't see it. Nothing is linked." });
          continue;
        }
        steps.push({ harness: h.id, tone: "add", text: "Link it in from your library", file: `~/.claude/skills/${name}` });
        if (!isProject) {
          if (!on) steps.push({ harness: h.id, tone: "off", text: "Turn it off for now", file: m.globalSkillFile });
        } else {
          steps.push({ harness: h.id, tone: "off", text: `Turn it off everywhere except ${p!.name}`, file: m.globalSkillFile });
          if (on && file) steps.push({ harness: h.id, tone: "on", text: `Turn it on for ${p!.name}`, file, storage });
        }
      } else {
        if (!ticked) {
          steps.push({ harness: h.id, tone: "off", text: "Turn it off. It reads your library, so it would see the skill otherwise.", file: m.globalSkillFile });
          continue;
        }
        if (!isProject) {
          if (on) steps.push({ harness: h.id, tone: "on", text: "Picks it up from your library. No settings change." });
          else steps.push({ harness: h.id, tone: "off", text: "Turn it off for now", file: m.globalSkillFile });
        } else {
          steps.push({ harness: h.id, tone: "off", text: `Turn it off everywhere except ${p!.name}`, file: m.globalSkillFile });
          if (on && file) steps.push({ harness: h.id, tone: "on", text: `Turn it on for ${p!.name}`, file, storage });
        }
      }
    } else {
      if (!ticked) continue;
      steps.push({ harness: h.id, tone: "add", text: "Copy the plugin in with Claude Code's own installer, then check it matches what was reviewed", file: "~/.claude/plugins/" });
      const target = isProject ? file : "~/.claude/settings.json";
      if (target)
        steps.push({ harness: h.id, tone: on ? "on" : "off", text: on ? `Turn it on${isProject ? ` for ${p!.name}` : ""}` : `Leave it turned off${isProject ? ` for ${p!.name}` : ""}`, file: target, storage: isProject ? storage : undefined });
      steps.push({ harness: h.id, tone: "warn", text: "Its hook runs a shell command before every command your AI tool runs, but only while the plugin is on." });
    }
  }
  if (!HARNESSES.some((h) => c.targets[h.id] && e.compat[h.id].level !== "unsupported")) blockers.push("Pick at least one AI tool.");
  return { steps, blockers };
}

export function useInstall(e: InstallEntry, wantOn: boolean) {
  const [c, setC] = useState<Choices>(() => defaultChoices(e, wantOn));
  const plan = useMemo(() => buildPlan(e, c), [e, c]);
  return {
    c,
    plan,
    // At Project scope an AI tool with no Just me can only share, so ticking it means Shared via git.
    setTarget: (h: HarnessId, v: boolean) =>
      setC((x) => ({ ...x, targets: { ...x.targets, [h]: v }, storage: v && x.scope !== "global" && !HARNESS_META[h].justMe ? { ...x.storage, [h]: "shared" } : x.storage })),
    setStorage: (h: HarnessId, v: Storage) => setC((x) => ({ ...x, storage: { ...x.storage, [h]: v } })),
    // Moving to a Project unticks AI tools that can't keep a setting to just you (OpenCode); they explain why inline.
    setScope: (scope: string) =>
      setC((x) => {
        const targets = { ...x.targets };
        for (const h of HARNESSES) {
          if (e.compat[h.id].level === "unsupported") continue;
          if (!HARNESS_META[h.id].justMe) targets[h.id] = scope === "global";
        }
        return { ...x, scope, targets };
      }),
    setTurnOnNow: (v: boolean) => setC((x) => ({ ...x, turnOnNow: v })),
    setRiskAck: (v: boolean) => setC((x) => ({ ...x, riskAck: v, turnOnNow: v ? x.turnOnNow : false })),
  };
}

export const tickedHarnesses = (e: InstallEntry, c: Choices) => HARNESSES.filter((h) => c.targets[h.id] && e.compat[h.id].level !== "unsupported").map((h) => h.id);

/** The Item that appears in My setup after installing, plus any Project-level "on" exceptions. */
export function itemFromInstall(e: InstallEntry, c: Choices): { item: Item; projectOn: { scope: string; h: HarnessId; storage: Storage }[] } {
  const isProject = c.scope !== "global";
  const on = c.turnOnNow;
  const ticked = new Set(tickedHarnesses(e, c));
  const projectOn = isProject && on ? [...ticked].map((h) => ({ scope: c.scope, h, storage: c.storage[h] ?? defaultStorage(h) })) : [];
  if (e.fx.kind === "skill") {
    const g = (h: HarnessId) => (h === "claude" && !ticked.has("claude") ? null : ticked.has(h) ? (isProject ? false : on) : false);
    return {
      item: {
        id: `skill:${e.fx.name}`,
        name: e.fx.name,
        kind: "skill",
        source: "vercel-labs",
        group: "vercel-labs/agent-skills",
        description: "Reviews UI code against web interface guidelines.",
        placement: { claude: ticked.has("claude") ? "linked" : "none", codex: "native", opencode: "native" },
        global: { claude: g("claude"), codex: g("codex"), opencode: g("opencode") },
        compat: { opencode: e.compat.opencode.level === "partial" ? { level: "partial", why: (e.compat.opencode as { why: string }).why } : undefined } as Item["compat"],
        version: `${e.fx.version.replace("commit ", "")}, installed just now`,
        isNew: true,
      },
      projectOn,
    };
  }
  return {
    item: {
      id: `plugin:${e.fx.name}@quickship--invalid`,
      name: e.fx.name,
      kind: "plugin",
      source: "plugin-marketplace",
      group: "quickship--invalid",
      description: "Claude Code plugin for deploying to quickship.invalid. Adds 1 skill, 1 MCP server and 1 hook.",
      placement: { claude: "native", codex: "none", opencode: "none" },
      global: { claude: isProject ? false : on, codex: null, opencode: null },
      needsLook: { severity: "high", text: "Its safety check found 3 high-risk findings." },
      version: `${e.fx.version.replace("commit ", "")}, installed just now`,
      isNew: true,
    },
    projectOn,
  };
}

export const harnessList = (ids: HarnessId[]) => ids.map(harnessName).join(", ");

/** Plain-language outcome, leading the "What will happen" section. */
export function outcome(e: InstallEntry, c: Choices, steps: PlanStep[]): string[] {
  const out: string[] = [];
  const ticked = tickedHarnesses(e, c);
  const names = ticked.map(harnessName);
  const list = (n: string[]) => (n.length <= 1 ? n.join("") : `${n.slice(0, -1).join(", ")} and ${n[n.length - 1]}`);
  const p = c.scope !== "global" ? PROJECTS.find((x) => x.id === c.scope)! : null;
  if (!ticked.length) return ["Pick at least one AI tool."];
  out.push(p ? `Only ${p.name} gets it, in ${ticked.length === 3 ? "all 3 AI tools" : list(names)}.` : `Every project gets it, in ${ticked.length === 3 ? "all 3 AI tools" : list(names)}.`);
  out.push(c.turnOnNow ? "It starts turned on." : "It stays off until you turn it on.");
  if (e.fx.kind === "skill") {
    const off = HARNESSES.filter((h) => HARNESS_META[h.id].reads === "native" && e.compat[h.id].level !== "unsupported" && !c.targets[h.id]).map((h) => h.name);
    if (off.length) out.push(`${list(off)} won't use it. iskillo turns it off there, because ${off.length > 1 ? "they read" : "it reads"} your library.`);
  }
  const shared = new Set(steps.filter((s) => s.storage === "shared" && s.file).map((s) => s.file)).size;
  if (shared) out.push(`${shared} setting${shared > 1 ? "s are" : " is"} shared with your team via git.`);
  else if (p) out.push("Nothing is shared with your team.");
  if (steps.some((s) => s.tone === "warn")) out.push("While it's on, its hook runs before every command your AI tool runs.");
  return out;
}
