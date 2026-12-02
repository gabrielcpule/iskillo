// Home's per-AI-tool table, filled from the detect_tools command. There is no
// Tauri in the browser, so a fake `invoke` answers with a detection shaped
// like the core's (see detected_tools_reach_the_ui_in_the_shape_bridge_core_ts_expects
// in app/src-tauri/src/commands.rs).
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { PLUGINS } from "./support/plugins";

const DETECTION = {
  harnesses: [
    {
      harness: "claude",
      installed: true,
      version: "2.0.14",
      config: [
        { path: "/home/sam/.claude", shown: "~/.claude" },
        { path: "/home/sam/.claude.json", shown: "~/.claude.json" },
      ],
      installUrl: "https://code.claude.com/docs/en/setup",
    },
    {
      harness: "codex",
      installed: false,
      version: null,
      config: [],
      installUrl: "https://developers.openai.com/codex/cli",
    },
    {
      harness: "opencode",
      installed: true,
      version: null,
      config: [{ path: "/home/sam/.config/opencode/opencode.jsonc", shown: "~/.config/opencode/opencode.jsonc" }],
      installUrl: "https://opencode.ai/docs/",
    },
  ],
  unsupported: [
    { name: "Continue", folder: { path: "/home/sam/.continue", shown: "~/.continue" } },
    { name: "Kiro", folder: { path: "/home/sam/.kiro", shown: "~/.kiro" } },
  ],
};

async function fakeDesktopApp(page: Page, answer: unknown, inventory: unknown = null, plugins: unknown = null) {
  await page.addInitScript(
    ([detection, inventory, plugins]) => {
      const w = window as unknown as Record<string, unknown>;
      w.isTauri = true;
      w.__TAURI_INTERNALS__ = {
        invoke: (cmd: string) => {
          if (cmd === "detect_tools") return detection === "fail" ? Promise.reject("couldn't tell where your home folder is") : Promise.resolve(detection);
          if (cmd === "list_inventory" && inventory) return Promise.resolve(inventory);
          if (cmd === "list_plugins" && plugins) return Promise.resolve(plugins);
          return Promise.reject(new Error(`unknown command ${cmd}`));
        },
        transformCallback: () => 0,
      };
    },
    [answer, inventory, plugins],
  );
}

/** Two Source groups of Claude Code Skills (see setup.spec.ts for the full shape). */
const INVENTORY = {
  scope: "global",
  harnesses: ["claude"],
  skills: [
    { id: "orchestra", source: { kind: "orchestra" }, place: null, items: [], counts: [{ harness: "claude", on: 2, of: 3, managedElsewhere: 0 }] },
    { id: "folder", source: { kind: "folder" }, place: null, items: [], counts: [{ harness: "claude", on: 3, of: 4, managedElsewhere: 1 }] },
  ],
  problems: [],
};

test("Home counts the skills that are on in Claude Code, from the inventory", async ({ page }) => {
  await fakeDesktopApp(page, DETECTION, INVENTORY);
  await page.goto("/#/home");

  const claude = page.getByRole("row", { name: /Claude Code/ });
  await expect(claude.getByRole("cell")).toHaveText(["5 of 7 on", "—Not counted yet", "—Not counted yet"]);
  // AI tools the inventory doesn't cover yet keep the dash.
  await expect(page.getByRole("row", { name: /OpenCode/ }).getByRole("cell").first()).toHaveText("—Not counted yet");
});

test("Home counts the skills that are on in Codex too", async ({ page }) => {
  const detection = structuredClone(DETECTION);
  detection.harnesses[1] = { ...detection.harnesses[1], installed: true, config: [{ path: "/home/sam/.codex/config.toml", shown: "~/.codex/config.toml" }] };
  const inventory = {
    ...INVENTORY,
    harnesses: ["claude", "codex"],
    skills: INVENTORY.skills.map((group, i) => ({ ...group, counts: [...group.counts, { harness: "codex", on: i, of: 2, managedElsewhere: 0 }] })),
  };
  await fakeDesktopApp(page, detection, inventory);
  await page.goto("/#/home");

  await expect(page.getByRole("row", { name: /Codex/ }).getByRole("cell").first()).toHaveText("1 of 4 on");
});

test("Home counts the plugins each AI tool has and loads", async ({ page }) => {
  await fakeDesktopApp(page, DETECTION, INVENTORY, PLUGINS);
  await page.goto("/#/home");

  const cells = (tool: RegExp) => page.getByRole("row", { name: tool }).getByRole("cell");
  await expect(cells(/Claude Code/)).toHaveText(["5 of 7 on", "—Not counted yet", "2 of 3 on"]);
  await expect(cells(/OpenCode/)).toHaveText(["—Not counted yet", "—Not counted yet", "2 of 2 on"]);
  // Codex isn't installed here, so nothing is claimed about it.
  await expect(cells(/Codex/).last()).toHaveText("—Not counted yet");
});

const WCAG_A_AA = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22a", "wcag22aa"];

test("Home shows each AI tool with its version and config location", async ({ page }) => {
  await fakeDesktopApp(page, DETECTION);
  await page.goto("/#/home");

  const table = page.getByRole("table", { name: "What each AI tool loads" });
  await expect(table.getByRole("columnheader")).toHaveText(["AI tool", "Skills", "MCP servers", "Plugins"]);

  const claude = table.getByRole("row", { name: /Claude Code/ });
  await expect(claude).toContainText("Version 2.0.14");
  await expect(claude).toContainText("~/.claude, ~/.claude.json");

  const opencode = table.getByRole("row", { name: /OpenCode/ });
  await expect(opencode).toContainText("Version unknown");
  await expect(opencode).toContainText("~/.config/opencode/opencode.jsonc");

  // Counts arrive with the inventory; until then each cell says so.
  await expect(claude.getByRole("cell")).toHaveText(["—Not counted yet", "—Not counted yet", "—Not counted yet"]);

  // Each AI tool has its shape, so colour is never the only cue.
  await expect(claude.locator("svg.hshape-claude circle")).toHaveCount(1);
  await expect(opencode.locator("svg.hshape-opencode path")).toHaveCount(1);
});

test("a missing AI tool shows 'not installed' with its official install link", async ({ page }) => {
  await fakeDesktopApp(page, DETECTION);
  await page.goto("/#/home");

  const codex = page.getByRole("row", { name: /Codex/ });
  await expect(codex).toContainText("Not installed");
  await expect(codex.getByRole("link", { name: "How to install Codex" })).toHaveAttribute("href", "https://developers.openai.com/codex/cli");
});

test("AI tools iskillo doesn't support yet are named under the table", async ({ page }) => {
  await fakeDesktopApp(page, DETECTION);
  await page.goto("/#/home");

  await expect(page.getByText("Continue and Kiro are installed but not supported yet.")).toBeVisible();
});

test("if detection fails, Home says so", async ({ page }) => {
  await fakeDesktopApp(page, "fail");
  await page.goto("/#/home");

  await expect(page.getByRole("alert")).toContainText("Couldn't look at your AI tools: couldn't tell where your home folder is");
});

test("outside the desktop app, Home says where the AI tools show", async ({ page }) => {
  await page.goto("/#/home");

  await expect(page.getByText("Your AI tools show when iskillo runs as the desktop app.")).toBeVisible();
});

test("the filled table has no WCAG A/AA violations", async ({ page }) => {
  await fakeDesktopApp(page, DETECTION);
  await page.goto("/#/home");
  await expect(page.getByRole("table", { name: "What each AI tool loads" })).toBeVisible();

  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_A_AA).analyze();
  expect(violations.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(" ")).join(", ")})`)).toEqual([]);
});
