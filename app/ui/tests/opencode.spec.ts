// OpenCode's column in My setup, its switches, and the "seen twice" note on
// Home, against a stateful fake of the core's commands. The inventory is the
// one the core builds for FakeHome::machine() (see withOpenCode).
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { shown, withOpenCode } from "./support/inventory";

const DETECTION = {
  harnesses: [
    { harness: "claude", installed: true, version: "2.0.14", config: [shown(".claude")], installUrl: "https://code.claude.com/docs/en/setup" },
    { harness: "codex", installed: false, version: null, config: [], installUrl: "https://developers.openai.com/codex/cli" },
    { harness: "opencode", installed: true, version: "2.4.1", config: [shown(".config/opencode/opencode.jsonc")], installUrl: "https://opencode.ai/docs/" },
  ],
  unsupported: [],
};

const opencodeSwitch = (page: Page, skill: string) => page.getByRole("switch", { name: `${skill} in OpenCode` });
const groupRow = (page: Page, name: RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");

test("My setup has an OpenCode column with each skill's state", async ({ page }) => {
  await fakeCore(page, { inventory: withOpenCode() });
  await page.goto("/#/setup");

  await expect(page.getByRole("columnheader")).toHaveText(["Select", "Name", "Claude Code", "OpenCode", "Notes"]);
  await expect(opencodeSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "true");
  await expect(opencodeSwitch(page, "legacy-deploy")).toHaveAttribute("aria-checked", "false");
  // Off in Claude Code, still on in OpenCode: each has its own switch.
  await expect(page.getByRole("switch", { name: "chart-maker in Claude Code" })).toHaveAttribute("aria-checked", "false");
  await expect(opencodeSwitch(page, "chart-maker")).toHaveAttribute("aria-checked", "true");
  // OpenCode doesn't load a Claude Code plugin's skills.
  await expect(opencodeSwitch(page, "write-commit")).toHaveCount(0);
  await expect(page.getByText("OpenCode doesn't load this")).toHaveCount(1);
  await expect(groupRow(page, /Orchestra/)).toContainText("2 of 3 on");
  await expect(groupRow(page, /Orchestra/)).toContainText("3 of 3 on");
});

test("an OpenCode switch turns the skill off there only, with Undo and when it takes effect", async ({ page }) => {
  await fakeCore(page, { inventory: withOpenCode() });
  await page.goto("/#/setup");

  await opencodeSwitch(page, "csv-wrangler").click();

  await expect(opencodeSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  await expect(opencodeSwitch(page, "csv-wrangler")).toBeFocused();
  await expect(page.getByRole("switch", { name: "csv-wrangler in Claude Code" })).toHaveAttribute("aria-checked", "true");
  await expect(groupRow(page, /Orchestra/)).toContainText("2 of 3 on");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off csv-wrangler in OpenCode.");
  await expect(toast).toContainText("Takes effect once OpenCode reloads its settings: run opencode reload.");
  expect(await callsTo(page, "set_skill_state")).toEqual([{ cmd: "set_skill_state", args: { itemId: "orchestra/csv-wrangler", harness: "opencode", on: false } }]);

  await page.getByRole("button", { name: "Undo" }).click();
  await expect(opencodeSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "true");
  await expect(toast).toContainText("Undone: csv-wrangler is on again in OpenCode.");
});

test("an OpenCode change shows in Activity with OpenCode's settings file", async ({ page }) => {
  await fakeCore(page, { inventory: withOpenCode() });
  await page.goto("/#/setup");
  await opencodeSwitch(page, "legacy-deploy").click();
  await expect(opencodeSwitch(page, "legacy-deploy")).toHaveAttribute("aria-checked", "true");

  await page.getByRole("link", { name: "Activity" }).click();
  const item = page.getByRole("list", { name: "Changes, newest first" }).locator(":scope > li").first();
  await expect(item).toContainText("Turned on legacy-deploy in OpenCode everywhere.");
  await item.getByText("Show files (1)").click();
  await expect(item.getByText("~/.config/opencode/opencode.jsonc")).toBeVisible();
});

test("Home counts OpenCode's skills and says how many it sees twice", async ({ page }) => {
  await fakeCore(page, { inventory: withOpenCode(), detection: DETECTION });
  await page.goto("/#/home");

  const table = page.getByRole("table", { name: "What each AI tool loads" });
  const opencode = table.getByRole("row", { name: /OpenCode/ });
  await expect(opencode.getByRole("cell").first()).toHaveText("6 of 7 on6 seen twice");
  await expect(opencode.locator(".tools-dupe")).toHaveAttribute("title", /more than one folder/);
  // Claude Code sees each skill once: no note.
  const claude = table.getByRole("row", { name: /Claude Code/ });
  await expect(claude.getByRole("cell").first()).toHaveText("5 of 7 on");
});

test("My setup with OpenCode and Home with the note have no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeCore(page, { inventory: withOpenCode(), detection: DETECTION });
  await page.goto("/#/setup");
  await expect(opencodeSwitch(page, "csv-wrangler")).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);

  await page.goto("/#/home");
  await expect(page.locator(".tools-dupe")).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
