// Inventories and item facts for an item's page, shaped like the core's (see
// an_items_detail_reaches_the_ui_in_the_shape_bridge_core_ts_expects in
// app/src-tauri/src/commands.rs). The faked item_detail command builds each
// item's rows from these inventories (Everywhere, then each project with its
// worktrees), so a switch changed on the page shows when it's read again.
// Mirrors FakeHome::machine() with all three AI tools.
import { shown } from "./inventory";
import { ACME, ACME_INVENTORY, NOTES, PROJECTS } from "./projects";

type State = "on" | "off";

const entry = (harness: string, state: State, placement: string, seenAt: string) => ({ harness, state, placement, seenAt: [shown(seenAt)] });

function item(group: string, folder: string, at: string, harnesses: unknown[], unseen: unknown[] = [], description: string | null = null, category: string | null = null) {
  return { id: `${group}/${folder}`, kind: "skill", name: folder, description, category, folder: shown(at), harnesses, unseen };
}

const counts = (claude: [number, number], codex: [number, number], opencode: [number, number]) => [
  { harness: "claude", on: claude[0], of: claude[1], managedElsewhere: 0 },
  { harness: "codex", on: codex[0], of: codex[1], managedElsewhere: 0 },
  { harness: "opencode", on: opencode[0], of: opencode[1], managedElsewhere: 0 },
];

/** Everywhere, with Claude Code, Codex and OpenCode. */
export const GLOBAL_INVENTORY = {
  scope: "global",
  harnesses: ["claude", "codex", "opencode"],
  skills: [
    {
      id: "orchestra",
      source: { kind: "orchestra" },
      place: shown(".orchestra/skills"),
      items: [
        item(
          "orchestra",
          "chart-maker",
          ".orchestra/skills/01-data-tools/chart-maker",
          [entry("claude", "off", "linked", ".claude/skills/chart-maker"), entry("opencode", "on", "linked", ".config/opencode/skills/chart-maker")],
          [{ harness: "codex", reason: { kind: "orchestraFolder" } }],
          "Turn a table into a chart.",
          "01-data-tools",
        ),
        item(
          "orchestra",
          "csv-wrangler",
          ".orchestra/skills/01-data-tools/csv-wrangler",
          [entry("claude", "on", "linked", ".claude/skills/csv-wrangler"), entry("opencode", "on", "linked", ".config/opencode/skills/csv-wrangler")],
          [{ harness: "codex", reason: { kind: "orchestraFolder" } }],
          "Clean and reshape CSV files.",
          "01-data-tools",
        ),
      ],
      counts: counts([1, 2], [0, 0], [2, 2]),
    },
    {
      id: "npx-skills:acme-labs/agent-skills",
      source: { kind: "npxSkills", repository: "acme-labs/agent-skills", url: "https://github.com/acme-labs/agent-skills.git" },
      place: shown(".agents/skills"),
      items: [
        item(
          "npx-skills:acme-labs/agent-skills",
          "release-notes",
          ".agents/skills/release-notes",
          [entry("claude", "on", "linked", ".claude/skills/release-notes"), entry("codex", "on", "native", ".agents/skills/release-notes"), entry("opencode", "on", "native", ".agents/skills/release-notes")],
          [],
          "Draft release notes from merged changes.",
        ),
        item(
          "npx-skills:acme-labs/agent-skills",
          "sql-formatter",
          ".agents/skills/sql-formatter",
          [entry("claude", "on", "linked", ".claude/skills/sql-formatter"), entry("codex", "on", "native", ".agents/skills/sql-formatter"), entry("opencode", "on", "native", ".agents/skills/sql-formatter")],
        ),
      ],
      counts: counts([2, 2], [2, 2], [2, 2]),
    },
  ],
  problems: [],
  seenTwice: [
    { harness: "claude", skills: 0 },
    { harness: "codex", skills: 0 },
    { harness: "opencode", skills: 0 },
  ],
};

/** notes-cli has no settings of its own: every switch follows Everywhere. */
export const NOTES_INVENTORY = (() => {
  const inventory = structuredClone(ACME_INVENTORY) as unknown as { scope: unknown; skills: { id: string; items: { harnesses: { harness: string; state: State; project: { everywhere: State; setHere: string | null } }[] }[] }[] };
  inventory.scope = { project: NOTES };
  inventory.skills = inventory.skills.filter((group) => !group.id.startsWith("project:"));
  for (const group of inventory.skills)
    for (const it of group.items)
      for (const h of it.harnesses) {
        h.project.setHere = null;
        h.state = h.project.everywhere;
      }
  return inventory;
})();

const works = { level: "works" };
const linked = (tool: string, at: string, folder: string) => ({ harness: tool, reach: { kind: "linked", through: [shown(at)], folder: shown(folder) } });
const native = (tool: string, at: string) => ({ harness: tool, reach: { kind: "native", through: [shown(at)] } });

/** What item_detail answers about each item besides its rows. */
export const ITEM_FACTS: Record<string, unknown> = {
  "npx-skills:acme-labs/agent-skills/release-notes": {
    source: { kind: "npxSkills", repository: "acme-labs/agent-skills", url: "https://github.com/acme-labs/agent-skills.git" },
    groupId: "npx-skills:acme-labs/agent-skills",
    version: { version: null, commit: null, updatedAt: "2026-10-28T16:40:11.004Z" },
    update: null,
    managedElsewhere: null,
    compatibility: [
      { harness: "claude", compatibility: works },
      { harness: "codex", compatibility: works },
      { harness: "opencode", compatibility: { level: "partial", reasons: ["allowedToolsIgnored"] } },
    ],
    reach: [linked("claude", ".claude/skills/release-notes", ".agents/skills/release-notes"), native("codex", ".agents/skills/release-notes"), native("opencode", ".agents/skills/release-notes")],
    pins: [
      { harness: "claude", pin: { state: "available" } },
      { harness: "codex", pin: { state: "available" } },
      { harness: "opencode", pin: { state: "unavailable", reason: { kind: "openCodeKeysByName", item: "release-notes" } } },
    ],
  },
  "npx-skills:acme-labs/agent-skills/sql-formatter": {
    source: { kind: "npxSkills", repository: "acme-labs/agent-skills", url: "https://github.com/acme-labs/agent-skills.git" },
    groupId: "npx-skills:acme-labs/agent-skills",
    version: null,
    update: { kind: "available", version: "2.0.0", link: "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/sql-formatter" },
    managedElsewhere: null,
    compatibility: [
      { harness: "claude", compatibility: works },
      { harness: "codex", compatibility: works },
      { harness: "opencode", compatibility: works },
    ],
    reach: [linked("claude", ".claude/skills/sql-formatter", ".agents/skills/sql-formatter"), native("codex", ".agents/skills/sql-formatter"), native("opencode", ".agents/skills/sql-formatter")],
  },
  "orchestra/chart-maker": {
    source: { kind: "orchestra" },
    groupId: "orchestra",
    version: null,
    update: null,
    managedElsewhere: { kind: "installer", installer: "orchestra" },
    compatibility: [
      { harness: "claude", compatibility: works },
      { harness: "codex", compatibility: { level: "unsupported", reason: { kind: "orchestraFolder" } } },
      { harness: "opencode", compatibility: works },
    ],
    reach: [
      linked("claude", ".claude/skills/chart-maker", ".orchestra/skills/01-data-tools/chart-maker"),
      { harness: "codex", reach: { kind: "unseen", reason: { kind: "orchestraFolder" } } },
      linked("opencode", ".config/opencode/skills/chart-maker", ".orchestra/skills/01-data-tools/chart-maker"),
    ],
  },
};

/** The fake core's options for an item's page: the projects, their inventories and the item facts. */
export const DETAIL_CORE = {
  inventory: GLOBAL_INVENTORY,
  projects: PROJECTS,
  projectInventories: { [ACME]: ACME_INVENTORY, [NOTES]: NOTES_INVENTORY },
  itemFacts: ITEM_FACTS,
};
