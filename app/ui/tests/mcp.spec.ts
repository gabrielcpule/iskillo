// The MCP servers tab in My setup: servers grouped by where they're defined,
// how each runs in plain words with secret values never shown, a switch per
// AI tool, read-only switches (with the reason) for servers managed
// elsewhere and places an AI tool can't switch them, and Just me / Shared
// via git in a project. The inventories are exactly what the core returns
// for the machine fixture (app/ui/tests/fixtures/mcp-*.json, kept honest by
// app/src-tauri/tests/ui_mcp_fixtures.rs); switches go through a faked
// set_mcp_state.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { ACME, PROJECTS } from "./support/projects";

const fixture = (name: string) => JSON.parse(readFileSync(fileURLToPath(new URL(`./fixtures/${name}.json`, import.meta.url)), "utf8"));
const EVERYWHERE = fixture("mcp-everywhere");
const ACME_WEB = fixture("mcp-acme-web");
const SHOTS = process.env.SHOTS_DIR;

const toggle = (page: Page, server: string, tool: string) => page.getByRole("switch", { name: `${server} in ${tool}` });
const row = (page: Page, name: string) => page.locator("tr.setup-row", { has: page.locator(".setup-name", { hasText: new RegExp(`^${name.replace(/\./g, "\\.")}$`) }) });

async function openTab(page: Page) {
  await fakeCore(page, { inventory: EVERYWHERE, projects: PROJECTS, projectInventories: { [ACME]: ACME_WEB } });
  await page.goto("/#/setup");
  await page.getByRole("tab", { name: /MCP servers/ }).click();
  await expect(page.getByRole("tab", { name: /MCP servers/ })).toHaveAttribute("aria-selected", "true");
}

test("the MCP servers tab lists servers grouped by where they're defined, with a count", async ({ page }) => {
  await openTab(page);

  await expect(page.getByRole("tab", { name: /MCP servers/ }).locator(".count")).toHaveText("5");
  await expect(page.getByRole("columnheader")).toHaveText(["Name", "Claude Code", "Codex", "OpenCode", "Notes"]);
  const groups = page.locator("tr.setup-group .setup-group-label");
  await expect(groups).toHaveText(["Your settings", "lint-pack plugin", "pdf-kit plugin", "Your claude.ai account"]);
  // How each runs, in plain words.
  await expect(row(page, "weather").locator(".setup-desc")).toHaveText("Runs npx -y weather-mcp@1.4.2 · given WEATHER_API_KEY (values hidden)");
  await expect(row(page, "docs-search").locator(".setup-desc")).toHaveText("Talks to https://mcp.docs-search.example/mcp · sends Authorization (values hidden)");
});

test("secret values never reach the page", async ({ page }) => {
  await openTab(page);

  const text = await page.locator("main").innerText();
  expect(text).not.toContain("fixture-secret");
  expect(JSON.stringify(EVERYWHERE)).not.toContain("fixture-secret");
});

test("a Codex switch turns a server off with set_mcp_state and says to restart Codex, with Undo", async ({ page }) => {
  await openTab(page);

  await expect(toggle(page, "weather", "Codex")).toHaveAttribute("aria-checked", "true");
  await toggle(page, "weather", "Codex").click();

  await expect(toggle(page, "weather", "Codex")).toHaveAttribute("aria-checked", "false");
  await expect(toggle(page, "weather", "Codex")).toBeFocused();
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off weather in Codex.");
  await expect(toast).toContainText("Restart Codex to pick this up.");
  expect(await callsTo(page, "set_mcp_state")).toEqual([{ cmd: "set_mcp_state", args: { itemId: "settings/weather", harness: "codex", on: false } }]);
  await expect(page.locator("tr.setup-group", { hasText: "Your settings" })).toContainText("2 of 2 on0 of 2 on1 of 2 on");

  await page.getByRole("button", { name: "Undo" }).click();
  await expect(toggle(page, "weather", "Codex")).toHaveAttribute("aria-checked", "true");
});

test("OpenCode's switch turns a server back on", async ({ page }) => {
  await openTab(page);

  await expect(toggle(page, "docs-search", "OpenCode")).toHaveAttribute("aria-checked", "false");
  await toggle(page, "docs-search", "OpenCode").click();

  await expect(toggle(page, "docs-search", "OpenCode")).toHaveAttribute("aria-checked", "true");
  await expect(page.locator(".toast")).toContainText("Takes effect once OpenCode reloads its settings");
});

test("Claude Code's switches everywhere are read only, with why", async ({ page }) => {
  await openTab(page);

  const weather = toggle(page, "weather", "Claude Code");
  await expect(weather).toHaveAttribute("aria-disabled", "true");
  await expect(weather).toHaveAccessibleDescription("Claude Code turns MCP servers off one project at a time. Pick a project to turn it off there.");
  await weather.click({ force: true });
  expect(await callsTo(page, "set_mcp_state")).toEqual([]);
  await expect(row(page, "weather").locator("td.setup-c-note")).toHaveText("Claude Code: per project only");
});

test("servers managed elsewhere are read only and labelled", async ({ page }) => {
  await openTab(page);

  const pdf = toggle(page, "pdf", "Claude Code");
  await expect(pdf).toHaveAttribute("aria-disabled", "true");
  await expect(pdf).toHaveAttribute("aria-checked", "false");
  await expect(row(page, "pdf").locator("td.setup-c-note")).toHaveText("Comes with the pdf-kit plugin");
  await expect(row(page, "claude.ai Calendar").locator("td.setup-c-note")).toHaveText("From your claude.ai account");
  await expect(row(page, "claude.ai Calendar").locator(".setup-desc")).toHaveText("Set up in your claude.ai account");
  await expect(page.locator("tr.setup-group", { hasText: "pdf-kit plugin" }).locator("td.setup-c-h").first()).toHaveText("Managed elsewhere");
  // Not set up in Codex: a dash, with the reason for screen readers.
  await expect(row(page, "pdf").locator("td.setup-c-h").nth(1).locator(".sr-only")).toHaveText("Not set up in Codex");
  await pdf.click({ force: true });
  expect(await callsTo(page, "set_mcp_state")).toEqual([]);
});

test("in a project, the project's own servers come first and Claude Code saves just for you", async ({ page }) => {
  await openTab(page);
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();

  const groups = page.locator("tr.setup-group .setup-group-label");
  await expect(groups.nth(0)).toHaveText("This project, just for you");
  await expect(groups.nth(1)).toHaveText("This project, shared via git");
  // docs-search is off here, just for this user (disabledMcpServers).
  const docs = row(page, "docs-search");
  await expect(toggle(page, "docs-search", "Claude Code")).toHaveAttribute("aria-checked", "false");
  await expect(docs.locator("td.setup-c-h").first()).toContainText("Just me");
  // OpenCode would have to copy the whole server into the project.
  await expect(toggle(page, "weather", "OpenCode")).toHaveAttribute("aria-disabled", "true");

  await toggle(page, "weather", "Claude Code").click();
  await expect(toggle(page, "weather", "Claude Code")).toHaveAttribute("aria-checked", "false");
  await expect(page.locator(".toast")).toContainText("Just me");
  expect(await callsTo(page, "set_mcp_state")).toEqual([{ cmd: "set_mcp_state", args: { itemId: "settings/weather", harness: "claude", on: false, project: ACME } }]);
});

test("a Just-me switch in a settings file git tracks is refused plainly, with Shared via git offered", async ({ page }) => {
  await fakeCore(page, {
    inventory: EVERYWHERE,
    projects: PROJECTS,
    projectInventories: { [ACME]: ACME_WEB },
    refuseJustMeTurn: { kind: "shared-through-git", file: "~/code/acme-web/.claude/settings.local.json" },
  });
  await page.goto("/#/setup");
  await page.getByRole("tab", { name: /MCP servers/ }).click();
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  const search = toggle(page, "acme-search", "Claude Code");
  await search.click();

  const alert = page.getByRole("alert");
  await expect(alert).toContainText("This project's settings.local.json is shared through git, so it can't hold a Just-me setting.");
  await expect(search).toHaveAttribute("aria-checked", "true");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);

  await alert.getByRole("button", { name: "Save shared via git instead" }).click();

  await expect(search).toHaveAttribute("aria-checked", "false");
  await expect(search).toBeFocused();
  await expect(page.locator(".toast")).toContainText("Shared via git: teammates get it");
  const calls = await callsTo(page, "set_mcp_state");
  expect(calls.map((call) => call.args.sharing)).toEqual([undefined, "sharedViaGit"]);
  expect(calls[1].args).toMatchObject({ itemId: calls[0].args.itemId, harness: "claude", on: false, project: ACME });
});

test("the MCP servers tab has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await openTab(page);
  await expect(toggle(page, "weather", "Codex")).toBeVisible();
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/23-mcp-tab.png`, fullPage: true });

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);

  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await expect(toggle(page, "acme-db", "Claude Code")).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("a server that reads a variable from the environment says it needs setup, naming the variable only", async ({ page }) => {
  await openTab(page);

  const note = row(page, "docs-search").locator(".setup-c-note");
  await expect(note).toContainText("Needs setup");
  await expect(note.locator(".pill-note", { hasText: "Needs setup" })).toHaveAttribute("title", /Reads DOCS_SEARCH_TOKEN from your environment/);
  await expect(row(page, "weather").locator(".setup-c-note")).not.toContainText("Needs setup");
});
