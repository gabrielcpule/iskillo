// The Codex column in My setup: Codex reads the Library natively, so it has a
// switch for those skills; skills it can't see show a dash with the reason.
// The inventory is shaped like the core's for the machine fixture with Codex
// (see CODEX_INVENTORY), and switches go through the faked set_skill_state.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { CODEX_INVENTORY } from "./support/inventory";

const codexSwitch = (page: Page, name: string) => page.getByRole("switch", { name: `${name} in Codex` });
const groupRow = (page: Page, name: RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");
const row = (page: Page, name: string) => page.locator("tr.setup-row", { has: page.locator(".setup-name", { hasText: new RegExp(`^${name}$`) }) });

test("My setup has a Codex column with each skill's state and 'x of y on' per group", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");

  await expect(page.getByRole("columnheader")).toHaveText(["Select", "Name", "Claude Code", "Codex", "Notes"]);
  await expect(codexSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "true");
  await expect(codexSwitch(page, "legacy-deploy")).toHaveAttribute("aria-checked", "false");
  await expect(codexSwitch(page, "commit-style")).toHaveAttribute("aria-checked", "true");
  await expect(codexSwitch(page, "release-notes")).not.toHaveAttribute("aria-disabled");
  await expect(groupRow(page, /acme-labs/)).toContainText("2 of 2 on2 of 2 on");
  await expect(groupRow(page, /jordan-example/)).toContainText("0 of 1 on0 of 1 on");
});

test("skills Codex can't see show a single dash, with the reason in the note", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");

  await expect(codexSwitch(page, "csv-wrangler")).toHaveCount(0);
  const csv = row(page, "csv-wrangler");
  const codexCell = csv.locator("td.setup-c-h").nth(1);
  await expect(codexCell.locator("[aria-hidden=true]")).toHaveText("–");
  await expect(codexCell.locator(".setup-na")).toHaveAttribute("title", "Codex can't see Orchestra's folder");
  // Screen readers hear the reason in the cell; everyone sees it in the note.
  await expect(codexCell.locator(".sr-only")).toHaveText("Codex can't see Orchestra's folder");
  await expect(csv.locator("td.setup-c-note")).toHaveText("Codex can't see Orchestra's folder");

  await expect(row(page, "write-commit").locator("td.setup-c-note")).toContainText("Codex can't use Claude Code plugins");
  await expect(row(page, "meeting-notes").locator("td.setup-c-note")).toHaveText("Only in ~/.claude/skills, which Codex doesn't read");
  await expect(row(page, "commit-style").locator("td.setup-c-note")).toHaveText("Only in ~/.codex/skills, which Claude Code doesn't read");
  // A group of Orchestra skills Codex can't see at all offers to make them available instead (#37).
  await expect(groupRow(page, /Orchestra/).locator("td.setup-c-h").nth(1).getByRole("button", { name: "Make available in Codex: all 3 skills in Orchestra" })).toBeVisible();
  // The plugin's group, which Codex can't use, has a dash with the reason.
  await expect(groupRow(page, /commit-helper/).locator("td.setup-c-h").nth(1).locator(".sr-only")).toContainText("Codex can't use Claude Code plugins");
});

test("a Codex switch turns the skill off through set_skill_state and says to restart Codex", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");

  await codexSwitch(page, "release-notes").click();

  await expect(codexSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "false");
  await expect(codexSwitch(page, "release-notes")).toBeFocused();
  // Claude Code's switch for the same skill is its own.
  await expect(page.getByRole("switch", { name: "release-notes in Claude Code" })).toHaveAttribute("aria-checked", "true");
  await expect(groupRow(page, /acme-labs/)).toContainText("2 of 2 on1 of 2 on");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off release-notes in Codex.");
  await expect(toast).toContainText("Restart Codex to pick this up.");
  expect(await callsTo(page, "set_skill_state")).toEqual([{ cmd: "set_skill_state", args: { itemId: "npx-skills:acme-labs/agent-skills/release-notes", harness: "codex", on: false } }]);

  await page.getByRole("button", { name: "Undo" }).click();
  await expect(codexSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "true");
});

test("Activity lists the Codex change with config.toml under its files", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");
  await codexSwitch(page, "legacy-deploy").click();
  await expect(codexSwitch(page, "legacy-deploy")).toHaveAttribute("aria-checked", "true");

  await page.goto("/#/activity");

  await expect(page.getByText("Turned on legacy-deploy in Codex everywhere.")).toBeVisible();
  await page.getByText("Show files (1)").click();
  await expect(page.getByText("~/.codex/config.toml")).toBeVisible();
});

test("the Codex column has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");
  await expect(codexSwitch(page, "release-notes")).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
