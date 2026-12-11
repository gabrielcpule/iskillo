// Projects and a project's inventory shaped like the core's (see
// projects_reach_the_ui_in_the_shape_bridge_core_ts_expects and
// a_project_inventory_and_its_switches_reach_the_ui_in_the_shape_bridge_core_ts_expects
// in app/src-tauri/src/commands.rs), for the faked list_projects and
// list_inventory commands. Mirrors FakeHome::machine().
import { home, shown } from "./inventory";

export const ACME = `${home}/code/acme-web`;
export const NOTES = `${home}/code/notes-cli`;

/** What list_projects answers: notes-cli used most recently, acme-web with its worktree, one missing folder. */
export const PROJECTS = {
  projects: [
    { name: "notes-cli", folder: shown("code/notes-cli"), foundIn: ["claude", "codex", "opencode"], lastUsed: 1790000000000, pinned: false, worktrees: [] },
    {
      name: "acme-web",
      folder: shown("code/acme-web"),
      foundIn: ["claude", "codex"],
      lastUsed: 1780000000000,
      pinned: false,
      worktrees: [{ name: "fix-login", folder: shown("code/acme-web/.claude/worktrees/fix-login") }],
    },
  ],
  missing: [shown("code/old-prototype")],
};

type State = "on" | "off";
type Sharing = "justMe" | "sharedViaGit";

const CLAUDE_SWITCH = { kind: "saves", sharing: "justMe", choices: ["justMe", "sharedViaGit"] };
const OPENCODE_SWITCH = { kind: "saves", sharing: "sharedViaGit", choices: ["sharedViaGit"] };
const CODEX_EVERYWHERE = { kind: "notPossible", reason: "codexSwitchesAreEverywhere" };
const CODEX_PROJECT_SWITCH = { kind: "saves", sharing: "justMe", choices: ["justMe"] };

function cell(harness: string, state: State, everywhere: State, setHere: Sharing | null, sw: unknown, seenAt: string, placement = "linked") {
  return { harness, state, placement, seenAt: [shown(seenAt)], project: { everywhere, setHere, switch: sw } };
}

function item(group: string, folder: string, at: string, harnesses: unknown[], unseen: unknown[] = [], description: string | null = null) {
  return { id: `${group}/${folder}`, kind: "skill", name: folder, description, category: null, folder: shown(at), harnesses, unseen };
}

const counts = (claude: [number, number], codex: [number, number], opencode: [number, number]) => [
  { harness: "claude", on: claude[0], of: claude[1], managedElsewhere: 0 },
  { harness: "codex", on: codex[0], of: codex[1], managedElsewhere: 0 },
  { harness: "opencode", on: opencode[0], of: opencode[1], managedElsewhere: 0 },
];

/**
 * acme-web's inventory: its own skills first; release-notes is off just for
 * me in Claude Code, sql-formatter is on and shared via git; everything else
 * follows Everywhere. Codex can't switch library skills for one project.
 */
export const ACME_INVENTORY = {
  scope: { project: ACME },
  harnesses: ["claude", "codex", "opencode"],
  skills: [
    {
      id: "project:.claude/skills",
      source: { kind: "project" },
      place: shown("code/acme-web/.claude/skills"),
      items: [
        item(
          "project:.claude/skills",
          "acme-release",
          "code/acme-web/.claude/skills/acme-release",
          [
            cell("claude", "on", "on", null, CLAUDE_SWITCH, "code/acme-web/.claude/skills/acme-release", "ownFolder"),
            cell("opencode", "on", "on", null, OPENCODE_SWITCH, "code/acme-web/.claude/skills/acme-release", "ownFolder"),
          ],
          [{ harness: "codex", reason: { kind: "onlyIn", folder: shown("code/acme-web/.claude/skills") } }],
          "Cut a release of acme-web.",
        ),
      ],
      counts: counts([1, 1], [0, 0], [1, 1]),
    },
    {
      id: "project:.agents/skills",
      source: { kind: "project" },
      place: shown("code/acme-web/.agents/skills"),
      items: [
        item(
          "project:.agents/skills",
          "acme-lint",
          "code/acme-web/.agents/skills/acme-lint",
          [
            cell("codex", "on", "on", null, CODEX_PROJECT_SWITCH, "code/acme-web/.agents/skills/acme-lint", "ownFolder"),
            cell("opencode", "on", "on", null, OPENCODE_SWITCH, "code/acme-web/.agents/skills/acme-lint", "ownFolder"),
          ],
          [{ harness: "claude", reason: { kind: "onlyIn", folder: shown("code/acme-web/.agents/skills") } }],
        ),
      ],
      counts: counts([0, 0], [1, 1], [1, 1]),
    },
    {
      id: "orchestra",
      source: { kind: "orchestra" },
      place: shown(".orchestra/skills"),
      items: [
        item("orchestra", "chart-maker", ".orchestra/skills/01-data-tools/chart-maker", [
          cell("claude", "off", "off", null, CLAUDE_SWITCH, ".claude/skills/chart-maker"),
          cell("opencode", "on", "on", null, OPENCODE_SWITCH, ".config/opencode/skills/chart-maker"),
        ], [{ harness: "codex", reason: { kind: "orchestraFolder" } }]),
        item("orchestra", "csv-wrangler", ".orchestra/skills/01-data-tools/csv-wrangler", [
          cell("claude", "on", "on", null, CLAUDE_SWITCH, ".claude/skills/csv-wrangler"),
          cell("opencode", "on", "on", null, OPENCODE_SWITCH, ".config/opencode/skills/csv-wrangler"),
        ], [{ harness: "codex", reason: { kind: "orchestraFolder" } }]),
      ],
      counts: counts([1, 2], [0, 0], [2, 2]),
    },
    {
      id: "npx-skills:acme-labs/agent-skills",
      source: { kind: "npxSkills", repository: "acme-labs/agent-skills", url: "https://github.com/acme-labs/agent-skills.git" },
      place: shown(".agents/skills"),
      items: [
        item("npx-skills:acme-labs/agent-skills", "release-notes", ".agents/skills/release-notes", [
          cell("claude", "off", "on", "justMe", CLAUDE_SWITCH, ".claude/skills/release-notes"),
          cell("codex", "on", "on", null, CODEX_EVERYWHERE, ".agents/skills/release-notes", "native"),
          cell("opencode", "on", "on", null, OPENCODE_SWITCH, ".agents/skills/release-notes", "native"),
        ]),
        item("npx-skills:acme-labs/agent-skills", "sql-formatter", ".agents/skills/sql-formatter", [
          cell("claude", "on", "on", "sharedViaGit", CLAUDE_SWITCH, ".claude/skills/sql-formatter"),
          cell("codex", "on", "on", null, CODEX_EVERYWHERE, ".agents/skills/sql-formatter", "native"),
          cell("opencode", "on", "on", null, OPENCODE_SWITCH, ".agents/skills/sql-formatter", "native"),
        ]),
      ],
      counts: counts([1, 2], [2, 2], [2, 2]),
    },
  ],
  problems: [],
  seenTwice: [
    { harness: "claude", skills: 0 },
    { harness: "codex", skills: 0 },
    { harness: "opencode", skills: 0 },
  ],
};

/**
 * acme-web after release-notes was pinned Everywhere for Claude Code and
 * Codex (#82; see a_skill_pinned_everywhere_reaches_a_projects_ui_in_the_shape_bridge_core_ts_expects
 * in app/src-tauri/src/commands.rs), with OpenCode set not to read
 * .claude/skills (a Claude Code pin is refused while it does), so OpenCode
 * no longer sees acme-release. The library's release-notes says each AI tool
 * uses a pinned copy instead, and each copy is listed with its own switch
 * here. acme-web's own "off, just me" for release-notes in Claude Code is
 * keyed by name, so it reaches the copy too.
 */
export const ACME_PINNED_INVENTORY = (() => {
  const inventory = structuredClone(ACME_INVENTORY) as unknown as {
    skills: { id: string; items: { id: string; harnesses: { harness: string }[]; unseen: unknown[] }[]; counts: unknown }[];
  };
  const library = inventory.skills.find((g) => g.id === "npx-skills:acme-labs/agent-skills");
  const notes = library?.items.find((i) => i.id === "npx-skills:acme-labs/agent-skills/release-notes");
  if (!library || !notes) throw new Error("ACME_INVENTORY lost release-notes");
  notes.harnesses = notes.harnesses.filter((e) => e.harness === "opencode");
  notes.unseen = [
    { harness: "claude", reason: { kind: "pinned", copy: shown(".claude/skills/release-notes") } },
    { harness: "codex", reason: { kind: "pinned", copy: shown(".codex/skills/release-notes") } },
  ];
  library.counts = counts([1, 1], [1, 1], [2, 2]);
  const own = inventory.skills.find((g) => g.id === "project:.claude/skills");
  const release = own?.items.find((i) => i.id === "project:.claude/skills/acme-release");
  if (!own || !release) throw new Error("ACME_INVENTORY lost acme-release");
  release.harnesses = release.harnesses.filter((e) => e.harness !== "opencode");
  release.unseen = [...release.unseen, { harness: "opencode", reason: { kind: "onlyIn", folder: shown("code/acme-web/.claude/skills") } }];
  own.counts = counts([1, 1], [0, 0], [0, 0]);
  (inventory.skills as unknown[]).push(
    {
      id: "folder",
      source: { kind: "folder" },
      place: shown(".claude/skills"),
      items: [
        item("folder", "release-notes", ".claude/skills/release-notes", [cell("claude", "off", "on", "justMe", CLAUDE_SWITCH, ".claude/skills/release-notes", "pinned")], [
          { harness: "codex", reason: { kind: "onlyIn", folder: shown(".claude/skills") } },
          { harness: "opencode", reason: { kind: "onlyIn", folder: shown(".claude/skills") } },
        ]),
      ],
      counts: counts([0, 1], [0, 0], [0, 0]),
    },
    {
      id: "folder:codex",
      source: { kind: "folder" },
      place: shown(".codex/skills"),
      items: [
        item("folder:codex", "release-notes", ".codex/skills/release-notes", [cell("codex", "on", "on", null, CODEX_EVERYWHERE, ".codex/skills/release-notes", "pinned")], [
          { harness: "claude", reason: { kind: "onlyIn", folder: shown(".codex/skills") } },
          { harness: "opencode", reason: { kind: "onlyIn", folder: shown(".codex/skills") } },
        ]),
      ],
      counts: counts([0, 0], [1, 1], [0, 0]),
    },
  );
  return inventory;
})();

/**
 * acme-web after release-notes was also uninstalled: the pinned copies stay,
 * each with libraryGone (Unpin has nothing to go back to; Remove the copy is
 * on its page), and the library's release-notes is gone.
 */
export const ACME_LIBRARY_GONE_INVENTORY = (() => {
  const inventory = structuredClone(ACME_PINNED_INVENTORY);
  const library = inventory.skills.find((g) => g.id === "npx-skills:acme-labs/agent-skills");
  if (!library) throw new Error("ACME_PINNED_INVENTORY lost the library");
  library.items = library.items.filter((i) => i.id !== "npx-skills:acme-labs/agent-skills/release-notes");
  library.counts = counts([1, 1], [1, 1], [1, 1]);
  for (const group of inventory.skills)
    for (const it of group.items) for (const e of it.harnesses as { placement?: string; libraryGone?: boolean }[]) if (e.placement === "pinned") e.libraryGone = true;
  return inventory;
})();

