// Check my setup's answer, shaped like the core's (see
// the_check_and_its_fix_reach_the_ui_in_the_shape_bridge_core_ts_expects in
// app/src-tauri/src/setup.rs), and the AI tools and inventory around it, for
// the faked commands in fakeCore.ts.
import { INVENTORY, shown } from "./inventory";
import { OPENCODE_SETTINGS } from "./fakeCore";

const names = Array.from({ length: 43 }, (_, i) => `skill-${String(i + 1).padStart(2, "0")}`);
const none = { item: null, location: null, alsoIn: [], fix: null, fixBlocked: null };

export const RISKY = {
  ...none,
  id: "rule:folder/quick-setup:download-and-run:SKILL.md:10",
  severity: "high-risk",
  title: "Downloads and runs a program from get.quickship.invalid",
  explanation: "SKILL.md fetches a program from get.quickship.invalid and runs it straight away. Nobody can check what that program does, and it can change at any time.",
  harnesses: ["claude", "opencode"],
  item: { id: "folder/meeting-notes", name: "quick-setup", kind: "skill", project: null },
  location: { file: shown(".claude/skills/quick-setup/SKILL.md"), line: 10 },
  kind: { kind: "rule", behaviour: "download-and-run" },
};

export const TWICE = {
  ...none,
  id: "seen-twice:opencode",
  severity: "check-this",
  title: "6 skills show up more than once in OpenCode",
  explanation: "",
  harnesses: ["opencode"],
  kind: {
    kind: "seenTwice",
    harness: "opencode",
    skills: ["chart-maker", "csv-wrangler", "flaky-test-hunter", "legacy-deploy", "release-notes", "sql-formatter"],
    extraLinks: [],
    linkedIn: [],
    keptLinks: [],
    otherNames: [],
    readsClaudeFolder: true,
    ownFolder: shown(".config/opencode/skills"),
  },
};

/** Seen twice with Fix duplicates offered: two extra links to remove, one skill to link in. */
export const TWICE_FIXABLE = {
  ...TWICE,
  id: "seen-twice:opencode:00c0ffee00c0ffee",
  title: "2 skills show up more than once in OpenCode",
  kind: { ...TWICE.kind, skills: ["chart-maker", "release-notes"], extraLinks: ["chart-maker", "release-notes"], linkedIn: ["meeting-notes"], keptLinks: ["sql-formatter"], otherNames: ["csv-wrangler"] },
  fix: { label: "Fix duplicates", outcome: "", turnOff: [] },
};

export const LEFTOVER = {
  ...none,
  id: "leftover:~/.claude/skills/synced",
  severity: "minor",
  title: "A folder in Claude Code's skills folder isn't a skill",
  explanation: "",
  harnesses: ["claude", "opencode"],
  kind: { kind: "leftoverFolder", folder: shown(".claude/skills/synced"), place: { harness: "claude" } },
};

export const MISMATCH = {
  ...none,
  id: "mismatch:claude:codex,opencode:00c0ffee00c0ffee",
  severity: "info",
  title: "43 skills are off in Claude Code but still on in Codex and OpenCode",
  explanation: "",
  harnesses: ["codex", "opencode"],
  kind: { kind: "mismatch", offIn: ["claude"], onIn: ["codex", "opencode"], skills: names },
  fix: {
    label: "Turn them off in Codex and OpenCode too",
    outcome: "Codex and OpenCode will load the same skills as Claude Code. Nothing is deleted.",
    turnOff: [
      { harness: "codex", file: shown(".codex/config.toml"), skills: 43 },
      { harness: "opencode", file: OPENCODE_SETTINGS, skills: 43 },
    ],
  },
};

/** What Check my setup covers, as the core says it. */
export const COVERAGE = {
  checked: ["skillsEverywhere", "plugins", "mcpServers", "projects", "settingsHooks", "commandsAndAgents", "setup"],
  notChecked: ["mcpValues", "openCodePackages", "accountConnectors", "instructionFiles", "commandsInSettings", "worktrees"],
};

export const PARTLY = {
  ...none,
  id: "not-checked:~/.claude/skills/meeting-notes",
  severity: "check-this",
  title: "meeting-notes couldn't be fully checked",
  explanation: "",
  harnesses: ["claude"],
  item: { id: "folder/meeting-notes", name: "meeting-notes", kind: "skill", project: null },
  kind: {
    kind: "notChecked",
    items: [
      {
        name: "meeting-notes",
        folder: shown(".claude/skills/meeting-notes"),
        skipped: [
          { file: shown(".claude/skills/meeting-notes/locked.sh"), reason: "unreadable" },
          { file: shown(".claude/skills/meeting-notes/out.sh"), reason: "linkLeavesItem" },
        ],
        more: 3,
      },
    ],
  },
};

export const ORDINARY = {
  ...none,
  id: "not-checked:ordinary",
  severity: "info",
  title: "Git history, broken links and claude.ai connectors weren't read in 2 items",
  explanation: "",
  harnesses: [],
  kind: {
    kind: "notChecked",
    items: ["chart-maker", "release-notes"].map((name) => ({ name, folder: shown(`.agents/skills/${name}`), skipped: [{ file: shown(`.agents/skills/${name}/.git`), reason: "gitFolder" }], more: 0 })),
  },
};

export const CHECK = { findings: [RISKY, TWICE, LEFTOVER, MISMATCH], itemsChecked: 61, itemsPartlyChecked: 0, ...COVERAGE };

export const DETECTION = {
  harnesses: [
    { harness: "claude", installed: true, version: "2.4.1", config: [shown(".claude"), shown(".claude.json")], installUrl: "https://code.claude.com/docs/en/setup" },
    { harness: "codex", installed: true, version: "0.62.0", config: [shown(".codex/config.toml")], installUrl: "https://developers.openai.com/codex/cli" },
    { harness: "opencode", installed: true, version: "2.4.0", config: [OPENCODE_SETTINGS], installUrl: "https://opencode.ai/docs/" },
  ],
  unsupported: [],
};

/** The shared inventory, with every AI tool's column and MCP servers. */
export const INVENTORY_WITH_MCP = {
  ...INVENTORY,
  harnesses: ["claude", "codex", "opencode"],
  skills: INVENTORY.skills.map((group) => ({
    ...group,
    counts: [...group.counts, { harness: "codex", on: 1, of: 1, managedElsewhere: 0 }, { harness: "opencode", on: 2, of: 2, managedElsewhere: 0 }],
  })),
  seenTwice: [
    { harness: "claude", skills: 0 },
    { harness: "codex", skills: 0 },
    { harness: "opencode", skills: 6 },
  ],
  mcpServers: [
    {
      id: "settings",
      source: { kind: "settings" },
      place: null,
      items: [],
      counts: [
        { harness: "claude", on: 2, of: 3, managedElsewhere: 1 },
        { harness: "codex", on: 1, of: 1, managedElsewhere: 0 },
        { harness: "opencode", on: 0, of: 0, managedElsewhere: 0 },
      ],
    },
  ],
};
