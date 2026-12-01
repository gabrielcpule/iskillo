// What the per-AI-tool table shows, on Home and in the first-launch summary:
// the AI tools on this computer, and what's on in each of them.
import { useEffect, useState } from "react";
import { detectTools, listInventory, listPlugins, type Detection, type GroupCount, type Inventory, type SeenTwice } from "./bridge/core";

export type Tools =
  | { state: "loading" }
  | { state: "outside-desktop-app" }
  | { state: "failed"; reason: string }
  | { state: "found"; detection: Detection };

/**
 * Asks the core which AI tools are on this computer, on each visit to Home
 * and again when `version` moves on. A re-read keeps the table on screen.
 */
export function useDetectedTools(version: number): Tools {
  const [tools, setTools] = useState<Tools>({ state: "loading" });
  useEffect(() => {
    let current = true;
    detectTools().then(
      (detection) => current && setTools(detection ? { state: "found", detection } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setTools({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, [version]);
  return tools;
}

export type ToolCounts = {
  state: "loading" | "read" | "failed";
  skills: GroupCount[];
  /** Empty when the core doesn't list MCP servers. */
  mcp: GroupCount[];
  /** From the plugins list, which is read on its own. */
  plugins: GroupCount[];
  seenTwice: SeenTwice[];
  /** How many different skills and MCP servers there are, over every AI tool. */
  totals: { skills: number; mcp: number };
};

const NOTHING: Omit<ToolCounts, "plugins"> = { state: "loading", skills: [], mcp: [], seenTwice: [], totals: { skills: 0, mcp: 0 } };

/**
 * How many plugins each AI tool has and how many it loads, with or without a
 * switch here: the question the table answers. Empty until it arrives, or if
 * it can't be read. Read again when `version` moves on.
 */
function usePluginCounts(version: number): GroupCount[] {
  const [counts, setCounts] = useState<GroupCount[]>([]);
  useEffect(() => {
    let current = true;
    listPlugins().then(
      (plugins) => {
        if (!current || !plugins) return;
        setCounts(
          plugins.harnesses.map((harness) => {
            const own = plugins.groups.flatMap((g) => g.plugins).filter((p) => p.harness === harness);
            return { harness, on: own.filter((p) => p.state === "on" && !p.stateUnknown).length, of: own.length, managedElsewhere: 0 };
          }),
        );
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [version]);
  return counts;
}

/**
 * How many skills, MCP servers and plugins are on in each AI tool, added up
 * over the inventory's groups and the plugins list, and how many skills each
 * one sees twice. Empty until it arrives, or if it can't be read: the cells
 * then stay "not counted yet". Read again when `version` moves on.
 */
export function useToolCounts(version: number): ToolCounts {
  const plugins = usePluginCounts(version);
  return { ...useInventoryCounts(version), plugins };
}

function useInventoryCounts(version: number): Omit<ToolCounts, "plugins"> {
  const [counts, setCounts] = useState(NOTHING);
  useEffect(() => {
    let current = true;
    listInventory().then(
      (inventory) => current && inventory && setCounts(countsOf(inventory)),
      () => current && setCounts({ ...NOTHING, state: "failed" }),
    );
    return () => {
      current = false;
    };
  }, [version]);
  return counts;
}

type Group = { items: unknown[]; counts: GroupCount[] };

function countsOf(inventory: Inventory): Omit<ToolCounts, "plugins"> {
  const add = (groups: Group[]) =>
    inventory.harnesses.map((harness) => {
      const total = { harness, on: 0, of: 0, managedElsewhere: 0 };
      for (const count of groups.flatMap((g) => g.counts)) {
        if (count.harness !== harness) continue;
        total.on += count.on;
        total.of += count.of;
        total.managedElsewhere += count.managedElsewhere;
      }
      return total;
    });
  const size = (groups: Group[]) => groups.reduce((n, g) => n + g.items.length, 0);
  const mcp = inventory.mcpServers;
  return {
    state: "read",
    skills: add(inventory.skills),
    mcp: mcp ? add(mcp) : [],
    seenTwice: inventory.seenTwice ?? [],
    totals: { skills: size(inventory.skills), mcp: size(mcp ?? []) },
  };
}
