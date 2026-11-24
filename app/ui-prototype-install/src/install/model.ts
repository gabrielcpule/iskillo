// PROTOTYPE: install targeting state + the plain-language plan derived from it.
import { useMemo, useState } from 'react';
import { HARNESSES, type HarnessId, type InstallEntry, type Sharing, harness, project } from '../fixtures';

export type Tone = 'add' | 'on' | 'off' | 'note' | 'warn';
export interface PlanStep {
  harness?: HarnessId;
  tone: Tone;
  text: string;
  file?: string;
  sharing?: Sharing;
}

export interface InstallChoices {
  targets: Record<HarnessId, boolean>;
  scope: string; // 'global' | project id
  sharing: Record<HarnessId, Sharing>;
  turnOnNow: boolean;
  riskAck: boolean;
}

export const hasHighRisk = (e: InstallEntry) => e.findings.some((f) => f.severity === 'high');

export function defaultChoices(e: InstallEntry): InstallChoices {
  const targets = {} as Record<HarnessId, boolean>;
  for (const h of HARNESSES) targets[h.id] = e.compat[h.id].level !== 'unsupported';
  return {
    targets,
    scope: 'global',
    sharing: { claude: 'just-me', codex: 'just-me', opencode: 'just-me' },
    turnOnNow: !hasHighRisk(e), // Q13: flagged → Install, turned off
    riskAck: false,
  };
}

export function buildPlan(e: InstallEntry, c: InstallChoices): { steps: PlanStep[]; blockers: string[] } {
  const steps: PlanStep[] = [];
  const blockers: string[] = [];
  const isProject = c.scope !== 'global';
  const p = isProject ? project(c.scope) : null;
  const on = c.turnOnNow;

  const projectFile = (id: HarnessId): string | null => {
    const h = harness(id);
    if (!p) return null;
    if (c.sharing[id] === 'shared') return h.sharedFile(p);
    return h.justMeFile ? h.justMeFile(p) : null;
  };

  if (e.kind === 'Skill') {
    steps.push({ tone: 'add', text: `Add ${e.name} to your Library`, file: `~/.agents/skills/${e.name}/` });
  }

  for (const h of HARNESSES) {
    const compat = e.compat[h.id];
    const ticked = c.targets[h.id];
    if (compat.level === 'unsupported') {
      steps.push({ harness: h.id, tone: 'note', text: `Not installed. ${compat.why}` });
      continue;
    }
    if (isProject && ticked && c.sharing[h.id] === 'just-me' && !h.justMeFile) {
      blockers.push(`${h.name} can’t keep this to just you. Choose Shared via git for ${h.name}, or untick it.`);
    }
    const pf = projectFile(h.id);
    const sharing = c.sharing[h.id];

    if (e.kind === 'Skill') {
      if (h.reads === 'linked') {
        if (!ticked) {
          steps.push({ harness: h.id, tone: 'note', text: `Won’t see it. Nothing is linked.` });
          continue;
        }
        steps.push({ harness: h.id, tone: 'add', text: `Link it in from your Library`, file: `~/.claude/skills/${e.name}` });
        if (!isProject) {
          if (!on) steps.push({ harness: h.id, tone: 'off', text: `Turn it off for now`, file: h.globalSkillFile });
        } else {
          steps.push({ harness: h.id, tone: 'off', text: `Turn it off everywhere except ${p!.name}`, file: h.globalSkillFile });
          if (on && pf) steps.push({ harness: h.id, tone: 'on', text: `Turn it on for ${p!.name}`, file: pf, sharing });
        }
      } else {
        if (!ticked) {
          steps.push({
            harness: h.id,
            tone: 'off',
            text: `Turn it off. It reads your Library, so it would see the Skill otherwise.`,
            file: h.globalSkillFile,
          });
          continue;
        }
        if (!isProject) {
          if (on) steps.push({ harness: h.id, tone: 'on', text: `Picks it up from your Library. No settings change.` });
          else steps.push({ harness: h.id, tone: 'off', text: `Turn it off for now`, file: h.globalSkillFile });
        } else {
          steps.push({ harness: h.id, tone: 'off', text: `Turn it off everywhere except ${p!.name}`, file: h.globalSkillFile });
          if (on && pf) steps.push({ harness: h.id, tone: 'on', text: `Turn it on for ${p!.name}`, file: pf, sharing });
        }
      }
    } else if (e.kind === 'Plugin') {
      if (!ticked) continue;
      steps.push({ harness: h.id, tone: 'add', text: `Install the Plugin with Claude Code’s own installer, then check it matches what was reviewed`, file: '~/.claude/plugins/' });
      const target = isProject ? pf : '~/.claude/settings.json';
      if (target)
        steps.push({
          harness: h.id,
          tone: on ? 'on' : 'off',
          text: on ? `Turn it on${isProject ? ` for ${p!.name}` : ''}` : `Leave it turned off${isProject ? ` for ${p!.name}` : ''}`,
          file: target,
          sharing: isProject ? sharing : undefined,
        });
      steps.push({ harness: h.id, tone: 'warn', text: 'Its hook runs a shell command each time Claude Code starts, but only while the Plugin is on.' });
    } else {
      if (!ticked) continue;
      const globalFile = { claude: '~/.claude.json', codex: '~/.codex/config.toml', opencode: '~/.config/opencode/opencode.jsonc' }[h.id];
      const file = isProject ? (h.id === 'claude' && sharing === 'shared' && p ? `${p.path}/.mcp.json` : pf ?? globalFile) : globalFile;
      steps.push({
        harness: h.id,
        tone: on ? 'add' : 'off',
        text: `Add ${e.name}@1.4.2${isProject ? ` for ${p!.name}` : ''}${on ? '' : ', turned off'}`,
        file,
        sharing: isProject ? sharing : undefined,
      });
    }
  }

  if (e.needsSetup) {
    steps.push({ tone: 'warn', text: `Needs setup before it works: set ${e.needsSetup.variable}. ${e.needsSetup.steps}` });
  }
  if (!HARNESSES.some((h) => c.targets[h.id] && e.compat[h.id].level !== 'unsupported')) {
    blockers.push('Pick at least one AI tool.');
  }
  return { steps, blockers };
}

export function useInstall(entry: InstallEntry) {
  const [choices, setChoices] = useState<InstallChoices>(() => defaultChoices(entry));
  const [done, setDone] = useState(false);
  const plan = useMemo(() => buildPlan(entry, choices), [entry, choices]);
  const high = hasHighRisk(entry);
  const set = (patch: Partial<InstallChoices>) => setChoices((c) => ({ ...c, ...patch }));
  return {
    entry,
    choices,
    plan,
    high,
    done,
    setTarget: (id: HarnessId, v: boolean) => setChoices((c) => ({ ...c, targets: { ...c.targets, [id]: v } })),
    setSharing: (id: HarnessId, v: Sharing) => setChoices((c) => ({ ...c, sharing: { ...c.sharing, [id]: v } })),
    setScope: (scope: string) => set({ scope }),
    setTurnOnNow: (v: boolean) => set({ turnOnNow: v }),
    setRiskAck: (v: boolean) => setChoices((c) => ({ ...c, riskAck: v, turnOnNow: v ? c.turnOnNow : false })),
    install: () => setDone(true),
    undo: () => setDone(false),
    reset: () => {
      setChoices(defaultChoices(entry));
      setDone(false);
    },
  };
}
export type InstallApi = ReturnType<typeof useInstall>;

export const tickedHarnesses = (api: InstallApi) =>
  HARNESSES.filter((h) => api.choices.targets[h.id] && api.entry.compat[h.id].level !== 'unsupported');
