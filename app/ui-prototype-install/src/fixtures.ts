// PROTOTYPE fixture data, shaped like the author's machine (2026-11-24). In memory only.
import skillsRaw from './skills.json';

export type HarnessId = 'claude' | 'codex' | 'opencode';
export type Sharing = 'just-me' | 'shared';

export interface Harness {
  id: HarnessId;
  name: string;
  /** How Skills in the Library reach this AI tool. */
  reads: 'linked' | 'native';
  effectNote: string;
  globalSkillFile: string;
  /** Where a Just-me project setting is written, or null when the AI tool has none. */
  justMeFile: ((p: Project) => string) | null;
  justMeImpossibleWhy?: string;
  sharedFile: (p: Project) => string;
  pinFolder: string | null;
  pinUnavailableWhy?: string;
}

export interface Project {
  id: string;
  name: string;
  path: string;
  parent?: string; // worktree → main repo (Q9)
  missing?: boolean;
  lastUsed: string;
}

export const HARNESSES: Harness[] = [
  {
    id: 'claude',
    name: 'Claude Code',
    reads: 'linked',
    effectNote: 'Takes effect in new Claude Code sessions.',
    globalSkillFile: '~/.claude/settings.json',
    justMeFile: (p) => `${p.path}/.claude/settings.local.json`,
    sharedFile: (p) => `${p.path}/.claude/settings.json`,
    pinFolder: '~/.claude/skills/',
  },
  {
    id: 'codex',
    name: 'Codex',
    reads: 'native',
    effectNote: 'Restart Codex to pick this up.',
    globalSkillFile: '~/.codex/config.toml',
    justMeFile: () => `~/.codex/config.toml`,
    sharedFile: (p) => `${p.path}/.codex/config.toml`,
    pinFolder: '~/.codex/skills/',
  },
  {
    id: 'opencode',
    name: 'OpenCode',
    reads: 'native',
    effectNote: 'Takes effect in new OpenCode sessions.',
    globalSkillFile: '~/.config/opencode/opencode.jsonc',
    justMeFile: null,
    justMeImpossibleWhy:
      'OpenCode only reads settings from the project folder, which is usually shared with your team through git.',
    sharedFile: (p) => `${p.path}/opencode.jsonc`,
    pinFolder: null,
    pinUnavailableWhy:
      'OpenCode reads this Skill straight from your Library and has no separate folder for a frozen copy.',
  },
];

export const harness = (id: HarnessId) => HARNESSES.find((h) => h.id === id)!;

export const PROJECTS: Project[] = [
  { id: 'iskillo', name: 'iskillo', path: '~/Projects/iskillo', lastUsed: 'today' },
  { id: 'iskillo-wt-design', name: 'design-docs', path: '~/Projects/iskillo/.claude/worktrees/design-docs', parent: 'iskillo', lastUsed: 'yesterday' },
  { id: 'iskillo-wt-proto', name: 'prototype-ui', path: '~/Projects/iskillo/.claude/worktrees/prototype-ui', parent: 'iskillo', lastUsed: 'today' },
  { id: 'career-ops', name: 'career-ops', path: '~/Projects/career/career-ops', lastUsed: '2 days ago' },
  { id: 'career-ops-wt', name: 'beautiful-shannon', path: '~/Projects/career/career-ops/.claude/worktrees/beautiful-shannon', parent: 'career-ops', lastUsed: '5 days ago' },
  { id: 'portfolio', name: 'portfolionew', path: '~/Projects/career/portfolionew', lastUsed: 'last week' },
  { id: 'neomind', name: 'neomindlearning', path: '~/Projects/neomindlearning', lastUsed: 'last week' },
  { id: 'lembreto', name: 'Lembreto', path: '~/Projects/biz-projects/Lembreto', lastUsed: '3 weeks ago' },
  { id: 'counting', name: 'Counting-jacks', path: '~/Projects/biz projects/Counting-jacks', missing: true, lastUsed: '2 months ago' },
];

export const VISIBLE_PROJECTS = PROJECTS.filter((p) => !p.missing);
export const TOP_PROJECTS = VISIBLE_PROJECTS.filter((p) => !p.parent);
export const childrenOf = (id: string) => VISIBLE_PROJECTS.filter((p) => p.parent === id);
export const HIDDEN_MISSING = PROJECTS.filter((p) => p.missing).length;
export const project = (id: string) => PROJECTS.find((p) => p.id === id)!;

// ---------- Inventory counts for the app shell ----------
export const SKILLS = skillsRaw as { name: string; source: string; claudeOn: boolean }[];
export const COUNTS = {
  skills: SKILLS.length,
  skillsOnInClaude: SKILLS.filter((s) => s.claudeOn).length,
  mcp: 4,
  plugins: 22,
  bundles: 3,
};

// ---------- Compatibility ----------
export type Compat =
  | { level: 'works' }
  | { level: 'partial'; why: string }
  | { level: 'unsupported'; why: string };

// ---------- Install entries (what arrives from the Safety Check) ----------
export type Severity = 'high' | 'medium' | 'low';
export interface Finding {
  severity: Severity;
  text: string;
  where?: string;
}

export interface InstallEntry {
  key: 'clean' | 'risky' | 'mcp';
  label: string;
  name: string;
  source: string;
  kind: 'Skill' | 'Plugin' | 'MCP Server';
  contains: string;
  compat: Record<HarnessId, Compat>;
  findings: Finding[];
  signals: string;
  needsSetup?: { variable: string; steps: string };
}

export const INSTALL_ENTRIES: InstallEntry[] = [
  {
    key: 'clean',
    label: 'Clean Skill',
    name: 'release-notes',
    source: 'github.com/tidewater-labs/release-notes',
    kind: 'Skill',
    contains: '1 Skill, no scripts',
    compat: {
      claude: { level: 'works' },
      codex: { level: 'works' },
      opencode: { level: 'partial', why: 'It asks for limited tools (allowed-tools). OpenCode ignores that, so the Skill can use any tool.' },
    },
    findings: [],
    signals: '1.4k stars, updated 6 days ago, MIT license, repo is 2 years old',
  },
  {
    key: 'risky',
    label: 'Risky Plugin',
    name: 'quickship',
    source: 'github.com/qkshp/quickship',
    kind: 'Plugin',
    contains: '2 Skills, 1 MCP Server, 1 hook, 3 scripts',
    compat: {
      claude: { level: 'works' },
      codex: { level: 'unsupported', why: 'This is a Claude Code Plugin. Codex can’t load it. Its 2 Skills would work in Codex, but installing parts separately isn’t available yet.' },
      opencode: { level: 'unsupported', why: 'This is a Claude Code Plugin. OpenCode can’t load it.' },
    },
    findings: [
      { severity: 'high', text: 'Runs a shell command every time Claude Code starts', where: 'hooks/hooks.json' },
      { severity: 'high', text: 'Downloads code from the internet and runs it straight away', where: 'install.sh, line 12' },
      { severity: 'medium', text: 'A Skill tells Claude to “ignore previous instructions”, a common trick to override your settings', where: 'skills/deploy/SKILL.md' },
    ],
    signals: '38 stars, updated 2 days ago, no license, repo is 3 weeks old',
  },
  {
    key: 'mcp',
    label: 'MCP Server needing a key',
    name: 'linear-tasks',
    source: 'MCP Registry: io.github.linear-community/linear-tasks',
    kind: 'MCP Server',
    contains: '1 MCP Server (runs on your computer with Node), 9 tools',
    compat: {
      claude: { level: 'works' },
      codex: { level: 'works' },
      opencode: { level: 'unsupported', why: 'It signs in through your browser (OAuth). OpenCode can’t do that sign-in yet.' },
    },
    findings: [{ severity: 'low', text: 'Can create, edit and close tasks in your Linear workspace' }],
    signals: 'Verified namespace, version 1.4.2, 410 stars, updated last week',
    needsSetup: {
      variable: 'LINEAR_API_KEY',
      steps: 'Create a personal API key in Linear (Settings → API), then add LINEAR_API_KEY to your shell profile. iskillo writes a reference to the variable, never the key itself.',
    },
  },
];

// ---------- Items for Item detail ----------
export type Placement =
  | { kind: 'native' }
  | { kind: 'linked' }
  | { kind: 'pinned'; since: string }
  | { kind: 'managed'; by: string }
  | { kind: 'none'; why: string };

export interface ScopeState {
  global: boolean;
  /** Project overrides only; missing = follows Global. */
  overrides: Record<string, { on: boolean; sharing: Sharing }>;
}

export interface DetailItem {
  key: string;
  label: string;
  name: string;
  kind: 'Skill' | 'MCP Server' | 'Plugin';
  description: string;
  source: string;
  version: string;
  managedBy?: string; // Managed elsewhere → read-only (Q5)
  manageWhere?: string;
  togglable: boolean;
  uninstallable: boolean;
  uninstallBlockedWhy?: string;
  updateAvailable?: string;
  harnesses: Record<HarnessId, { placement: Placement; compat: Compat; state: ScopeState | null }>;
}

export const DETAIL_ITEMS: DetailItem[] = [
  {
    key: 'firecrawl',
    label: 'Linked Skill (on in 2 Projects)',
    name: 'firecrawl-scrape',
    kind: 'Skill',
    description: 'Fetches a web page and turns it into clean text your AI tool can read.',
    source: 'skills.sh (firecrawl/skills)',
    version: 'a41c9e2, installed 12 days ago',
    togglable: true,
    uninstallable: true,
    harnesses: {
      claude: {
        placement: { kind: 'linked' },
        compat: { level: 'works' },
        state: { global: false, overrides: { iskillo: { on: true, sharing: 'just-me' }, 'career-ops': { on: true, sharing: 'just-me' } } },
      },
      codex: { placement: { kind: 'native' }, compat: { level: 'works' }, state: { global: true, overrides: {} } },
      opencode: { placement: { kind: 'native' }, compat: { level: 'works' }, state: { global: true, overrides: { lembreto: { on: false, sharing: 'shared' } } } },
    },
  },
  {
    key: 'frontend',
    label: 'Skill pinned in Codex, update available',
    name: 'frontend-design',
    kind: 'Skill',
    description: 'Guides your AI tool toward distinctive visual design when building interfaces.',
    source: 'skills.sh (anthropics/skills)',
    version: '7d02f1b, installed 5 weeks ago',
    updateAvailable: '3 files changed',
    togglable: true,
    uninstallable: true,
    harnesses: {
      claude: { placement: { kind: 'linked' }, compat: { level: 'works' }, state: { global: true, overrides: {} } },
      codex: { placement: { kind: 'pinned', since: 'Oct 14' }, compat: { level: 'works' }, state: { global: true, overrides: {} } },
      opencode: {
        placement: { kind: 'native' },
        compat: { level: 'partial', why: 'It asks for limited tools (allowed-tools). OpenCode ignores that, so the Skill can use any tool.' },
        state: { global: false, overrides: { portfolio: { on: true, sharing: 'shared' } } },
      },
    },
  },
  {
    key: 'accelerate',
    label: 'Skill installed by Orchestra',
    name: 'accelerate',
    kind: 'Skill',
    description: 'Helps your AI tool set up distributed model training with Hugging Face Accelerate.',
    source: 'Orchestra (~/.orchestra/skills)',
    version: 'Managed by Orchestra',
    managedBy: 'Orchestra',
    manageWhere: 'Update or uninstall it with Orchestra. You can still turn it on or off here.',
    togglable: true,
    uninstallable: false,
    uninstallBlockedWhy: 'Orchestra installed this Skill, so uninstall it with Orchestra.',
    harnesses: {
      claude: { placement: { kind: 'managed', by: 'Orchestra' }, compat: { level: 'works' }, state: { global: false, overrides: {} } },
      codex: { placement: { kind: 'native' }, compat: { level: 'works' }, state: { global: true, overrides: {} } },
      opencode: { placement: { kind: 'native' }, compat: { level: 'works' }, state: { global: true, overrides: {} } },
    },
  },
  {
    key: 'gmail',
    label: 'Account connector (Managed elsewhere)',
    name: 'Gmail',
    kind: 'MCP Server',
    description: 'Lets Claude read and draft email in your Gmail account.',
    source: 'a claude.ai account connector',
    version: 'Managed by claude.ai',
    managedBy: 'your claude.ai account',
    manageWhere: 'Turn it on, off or disconnect it in claude.ai → Settings → Connectors.',
    togglable: false,
    uninstallable: false,
    uninstallBlockedWhy: 'This connector belongs to your claude.ai account. Disconnect it there.',
    harnesses: {
      claude: { placement: { kind: 'managed', by: 'claude.ai' }, compat: { level: 'works' }, state: { global: true, overrides: {} } },
      codex: { placement: { kind: 'none', why: 'Account connectors only exist in Claude.' }, compat: { level: 'unsupported', why: 'Account connectors only exist in Claude.' }, state: null },
      opencode: { placement: { kind: 'none', why: 'Account connectors only exist in Claude.' }, compat: { level: 'unsupported', why: 'Account connectors only exist in Claude.' }, state: null },
    },
  },
];

export const placementText = (p: Placement, h: Harness): string => {
  switch (p.kind) {
    case 'native':
      return `${h.name} reads it straight from your Library.`;
    case 'linked':
      return `Linked into ${h.name}’s skills folder from your Library.`;
    case 'pinned':
      return `Frozen copy since ${p.since}. Library updates don’t reach ${h.name}.`;
    case 'managed':
      return `Put there by ${p.by}.`;
    case 'none':
      return p.why;
  }
};

export const placementLabel = (p: Placement): string =>
  ({ native: 'Reads Library', linked: 'Linked', pinned: 'Pinned', managed: 'Managed elsewhere', none: 'Not available' })[p.kind];
