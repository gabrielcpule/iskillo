// A project change an AI tool can only save in a file the team shares
// through git (OpenCode's project settings, Codex's project config for an MCP
// server) is never written from one click: the core refuses it until Shared
// via git is chosen, and the UI asks first, naming the file and saying
// teammates get it. Asked once per file while the app is open; Undo and "Use
// Everywhere setting" don't ask.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { ACME, ACME_INVENTORY, PROJECTS } from "./support/projects";

const fixture = (name: string) => JSON.parse(readFileSync(fileURLToPath(new URL(`./fixtures/${name}.json`, import.meta.url)), "utf8"));
const FILE = `${ACME}/opencode.json`;

async function openAcme(page: Page, options: Parameters<typeof fakeCore>[1] = {}) {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, ...options });
  await page.goto("/#/setup");
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();
}

const opencode = (page: Page, skill: string) => page.getByRole("switch", { name: new RegExp(`^${skill} in OpenCode`) });

test("an OpenCode project switch asks first, naming the file, and writes nothing until asked to", async ({ page }) => {
  await openAcme(page);

  await opencode(page, "csv-wrangler").click();

  const dialog = page.getByRole("dialog", { name: "Change it for the whole team?" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("OpenCode keeps this project setting in a file the project shares through git:");
  await expect(dialog).toContainText(FILE);
  await expect(dialog).toContainText("Teammates get this change too");
  await expect(dialog).toBeFocused();
  expect(await callsTo(page, "set_skill_state")).toEqual([{ cmd: "set_skill_state", args: { itemId: "orchestra/csv-wrangler", harness: "opencode", on: false, project: ACME } }]);

  await dialog.getByRole("button", { name: "Don't change it" }).click();

  await expect(dialog).toHaveCount(0);
  await expect(opencode(page, "csv-wrangler")).toBeFocused();
  await expect(opencode(page, "csv-wrangler")).toHaveAttribute("aria-checked", "true");
  await expect(page.locator(".toast")).toHaveCount(0);
  expect(await callsTo(page, "set_skill_state")).toHaveLength(1);
});

test("saving for the team writes it shared via git, and the same file isn't asked about again", async ({ page }) => {
  await openAcme(page);

  await opencode(page, "csv-wrangler").click();
  await page.getByRole("dialog").getByRole("button", { name: "Change it for the team" }).click();

  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(opencode(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  await expect(page.locator(".toast")).toContainText("Shared via git: teammates get it once the project's files are committed.");
  expect((await callsTo(page, "set_skill_state")).map((c) => c.args.sharing ?? null)).toEqual([null, "sharedViaGit"]);

  // Undo puts it back without asking.
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(opencode(page, "csv-wrangler")).toHaveAttribute("aria-checked", "true");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  // Another OpenCode switch in the same project: same file, so no question.
  await opencode(page, "chart-maker").click();
  await expect(opencode(page, "chart-maker")).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect((await callsTo(page, "set_skill_state")).map((c) => c.args.sharing ?? null)).toEqual([null, "sharedViaGit", null, "sharedViaGit"]);
});

test("Escape closes the question, writes nothing, and puts focus back on the switch", async ({ page }) => {
  await openAcme(page);

  await opencode(page, "csv-wrangler").focus();
  await page.keyboard.press("Space");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");

  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(opencode(page, "csv-wrangler")).toBeFocused();
  await expect(opencode(page, "csv-wrangler")).toHaveAttribute("aria-checked", "true");
});

test("the question has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await openAcme(page);
  await opencode(page, "csv-wrangler").click();
  await expect(page.getByRole("dialog")).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("Use Everywhere setting on a setting the team shares asks first too, and writes nothing until asked to", async ({ page }) => {
  await openAcme(page);
  const row = () => page.getByRole("row", { name: /sql-formatter/ });
  const reset = () => page.getByRole("button", { name: "Use Everywhere setting for sql-formatter in Claude Code" });

  await reset().click();

  const dialog = page.getByRole("dialog", { name: "Change it for the whole team?" });
  await expect(dialog).toContainText("Claude Code keeps this project setting in a file the project shares through git:");
  await expect(dialog).toContainText(`${ACME}/.claude/settings.json`);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  await dialog.getByRole("button", { name: "Don't change it" }).click();

  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("switch", { name: "sql-formatter in Claude Code", exact: true })).toBeFocused();
  await expect(row()).toContainText("Shared via git");

  await reset().click();
  await page.getByRole("dialog").getByRole("button", { name: "Change it for the team" }).click();

  await expect(row()).not.toContainText("Shared via git");
  await expect(page.locator(".toast")).toContainText("sql-formatter in Claude Code follows your Everywhere setting in acme-web again.");
  expect((await callsTo(page, "use_everywhere")).map((c) => c.args.sharing ?? null)).toEqual([null, null, "sharedViaGit"]);
});

test("a Codex MCP switch in a project asks first too, naming the project's Codex config", async ({ page }) => {
  await fakeCore(page, { inventory: fixture("mcp-everywhere"), projects: PROJECTS, projectInventories: { [ACME]: fixture("mcp-acme-web") } });
  await page.goto("/#/setup");
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await page.getByRole("tab", { name: /MCP servers/ }).click();

  await page.getByRole("switch", { name: /^acme-search in Codex/ }).click();

  const dialog = page.getByRole("dialog", { name: "Change it for the whole team?" });
  await expect(dialog).toContainText("Codex keeps this project setting in a file the project shares");
  await expect(dialog).toContainText(`${ACME}/.codex/config.toml`);
  await dialog.getByRole("button", { name: "Change it for the team" }).click();
  await expect(page.getByRole("switch", { name: /^acme-search in Codex/ })).toHaveAttribute("aria-checked", "false");
  expect((await callsTo(page, "set_mcp_state")).map((c) => c.args.sharing ?? null)).toEqual([null, "sharedViaGit"]);
});
