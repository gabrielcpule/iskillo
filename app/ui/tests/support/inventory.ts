// Inventories shaped like the core's (see
// the_inventory_reaches_the_ui_in_the_shape_bridge_core_ts_expects in
// app/src-tauri/src/commands.rs), for the faked list_inventory command.

export const home = "/home/sam";
export const shown = (rel: string) => ({ path: `${home}/${rel}`, shown: `~/${rel}` });

export function skill(group: string, folder: string, name: string, state: "on" | "off", opts: { category?: string; description?: string; managed?: boolean; at?: string } = {}) {
  return {
    id: `${group}/${folder}`,
    kind: "skill",
    name,
    description: opts.description ?? null,
    category: opts.category ?? null,
    folder: shown(opts.at ?? `.claude/skills/${folder}`),
    harnesses: [
      {
        harness: "claude",
        state,
        placement: opts.managed ? "managedElsewhere" : "linked",
        seenAt: [shown(`.claude/skills/${folder}`)],
      },
    ],
  };
}

export function count(on: number, of: number, managedElsewhere = 0) {
  return [{ harness: "claude", on, of, managedElsewhere }];
}

/** Shaped like the machine fixture (FakeHome::machine) in the core's tests. */
export const INVENTORY = {
  scope: "global",
  harnesses: ["claude"],
  skills: [
    {
      id: "orchestra",
      source: { kind: "orchestra" },
      place: shown(".orchestra/skills"),
      items: [
        skill("orchestra", "chart-maker", "chart-maker", "off", { category: "01-data-tools", description: "Turn a table into a chart." }),
        skill("orchestra", "csv-wrangler", "csv-wrangler", "on", { category: "01-data-tools", description: "Clean and reshape CSV files." }),
        skill("orchestra", "flaky-test-hunter", "flaky-test-hunter", "on", { category: "02-testing" }),
      ],
      counts: count(2, 3),
    },
    {
      id: "npx-skills:acme-labs/agent-skills",
      source: { kind: "npxSkills", repository: "acme-labs/agent-skills", url: "https://github.com/acme-labs/agent-skills.git" },
      place: shown(".agents/skills"),
      items: [
        skill("npx-skills:acme-labs/agent-skills", "release-notes", "release-notes", "on", { description: "Draft release notes from merged changes." }),
        skill("npx-skills:acme-labs/agent-skills", "sql-formatter", "sql-formatter", "on"),
      ],
      counts: count(2, 2),
    },
    {
      id: "npx-skills:jordan-example/deploy-skills",
      source: { kind: "npxSkills", repository: "jordan-example/deploy-skills", url: null },
      place: shown(".agents/skills"),
      items: [skill("npx-skills:jordan-example/deploy-skills", "legacy-deploy", "legacy-deploy", "off")],
      counts: count(0, 1),
    },
    {
      id: "folder",
      source: { kind: "folder" },
      place: shown(".claude/skills"),
      items: [skill("folder", "meeting-notes", "meeting-notes", "on", { description: "Summarise a meeting transcript." })],
      counts: count(1, 1),
    },
    {
      id: "plugin:commit-helper@acme-tools",
      source: { kind: "plugin", plugin: "commit-helper", marketplace: "acme-tools" },
      place: shown(".claude/plugins/cache/acme-tools/commit-helper/1.2.0"),
      items: [skill("plugin:commit-helper@acme-tools", "write-commit", "write-commit", "on", { managed: true })],
      counts: count(0, 0, 1),
    },
  ],
  problems: [
    { kind: "danglingLink", harness: "claude", link: shown(".claude/skills/vanished"), target: `${home}/.orchestra/skills/09-gone/vanished` },
  ],
  seenTwice: [{ harness: "claude", skills: 0 }],
};

type Entry = { harness: string; state: string; placement: string; seenAt: { path: string; shown: string }[] };
type Item = { id: string; name: string; harnesses: Entry[] };
type Group = { id: string; items: Item[]; counts: { harness: string; on: number; of: number; managedElsewhere: number }[] };

/**
 * {@link INVENTORY} with OpenCode's column, as the core builds it for
 * FakeHome::machine(): OpenCode sees every skill but the plugin's, through
 * its own folder (Orchestra's links) or the library, and again through
 * Claude Code's folder; legacy-deploy is denied in opencode.jsonc. So 6 of
 * the 7 are seen twice.
 */
export function withOpenCode() {
  const inventory = structuredClone(INVENTORY) as unknown as { harnesses: string[]; skills: Group[]; seenTwice: unknown };
  inventory.harnesses = ["claude", "opencode"];
  for (const group of inventory.skills) {
    let on = 0;
    let of = 0;
    for (const item of group.items) {
      if (group.id.startsWith("plugin:")) continue;
      const folder = item.id.split("/").pop()!;
      const first = group.id === "orchestra" ? `.config/opencode/skills/${folder}` : group.id.startsWith("npx-skills:") ? `.agents/skills/${folder}` : null;
      const seenAt = [...(first ? [shown(first)] : []), shown(`.claude/skills/${folder}`)];
      const state = item.name === "legacy-deploy" ? "off" : "on";
      item.harnesses.push({ harness: "opencode", state, placement: group.id.startsWith("npx-skills:") ? "native" : "linked", seenAt });
      of += 1;
      if (state === "on") on += 1;
    }
    group.counts.push({ harness: "opencode", on, of, managedElsewhere: 0 });
  }
  inventory.seenTwice = [
    { harness: "claude", skills: 0 },
    { harness: "opencode", skills: 6 },
  ];
  return inventory;
}
