// Turning a skill on or off from My setup, the toast with Undo, and the
// Activity page, against a stateful fake of the core's commands.
import { expect, test } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, entry, fakeCore } from "./support/fakeCore";

const csv = (page: import("@playwright/test").Page) => page.getByRole("switch", { name: "csv-wrangler in Claude Code" });
const groupRow = (page: import("@playwright/test").Page, name: RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");

test("pressing a switch turns the skill off, keeps focus there, and says when it takes effect", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");

  await csv(page).click();

  await expect(csv(page)).toHaveAttribute("aria-checked", "false");
  await expect(csv(page)).toBeFocused();
  await expect(groupRow(page, /Orchestra/)).toContainText("1 of 3 on");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off csv-wrangler in Claude Code.");
  await expect(toast).toContainText("Takes effect in new Claude Code sessions.");
  expect(await callsTo(page, "set_skill_state")).toEqual([{ cmd: "set_skill_state", args: { itemId: "orchestra/csv-wrangler", harness: "claude", on: false } }]);
});

test("the keyboard turns a skill on with Space", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  const chart = page.getByRole("switch", { name: "chart-maker in Claude Code" });

  await chart.focus();
  await page.keyboard.press("Space");

  await expect(chart).toHaveAttribute("aria-checked", "true");
  await expect(chart).toBeFocused();
});

test("Undo in the toast turns it back and returns focus to the switch", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  await csv(page).click();
  await expect(csv(page)).toHaveAttribute("aria-checked", "false");

  await page.getByRole("button", { name: "Undo" }).click();

  await expect(csv(page)).toHaveAttribute("aria-checked", "true");
  await expect(csv(page)).toBeFocused();
  await expect(page.locator(".toast")).toContainText("Undone: csv-wrangler is on again in Claude Code.");
  expect(await callsTo(page, "undo_activity")).toEqual([{ cmd: "undo_activity", args: { id: 1 } }]);
});

test("Escape dismisses the toast and focus goes back to the page", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  await csv(page).click();
  const undo = page.getByRole("button", { name: "Undo" });
  await undo.focus();

  await page.keyboard.press("Escape");

  await expect(undo).toHaveCount(0);
  await expect(page.locator("#main")).toBeFocused();
});

test("a switch is busy while the change is written, and ignores a second press", async ({ page }) => {
  await fakeCore(page, { delayMs: 400 });
  await page.goto("/#/setup");

  await csv(page).click();
  await expect(csv(page)).toHaveAttribute("aria-busy", "true");
  await csv(page).click();

  await expect(csv(page)).toHaveAttribute("aria-checked", "false");
  await expect(csv(page)).not.toHaveAttribute("aria-busy");
  expect(await callsTo(page, "set_skill_state")).toHaveLength(1);
});

test("plugin skills can't be switched here", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  const managed = page.getByRole("switch", { name: "write-commit in Claude Code" });

  await managed.click({ force: true });

  await expect(managed).toHaveAttribute("aria-checked", "true");
  expect(await callsTo(page, "set_skill_state")).toEqual([]);
});

test("if the change is refused, an alert says why and the switch stays as it was", async ({ page }) => {
  await fakeCore(page, { refuseTurn: "~/.claude/settings.json changed after this change was planned, so nothing was written. Look again and retry." });
  await page.goto("/#/setup");

  await csv(page).click();

  await expect(page.getByRole("alert")).toContainText("Couldn't change that. ~/.claude/settings.json changed after this change was planned");
  await expect(csv(page)).toHaveAttribute("aria-checked", "true");
});

test("Activity lists changes newest first, with their files behind Show files", async ({ page }) => {
  await fakeCore(page, {
    activity: [entry(2, true, "legacy-deploy", "2026-11-25T10:05:00Z"), entry(1, false, "csv-wrangler", "2026-11-25T10:00:00Z", "2026-11-25T10:07:00Z")],
  });
  await page.goto("/#/activity");

  const items = page.getByRole("list", { name: "Changes, newest first" }).locator(":scope > li");
  await expect(items).toHaveCount(2);
  await expect(items.nth(0)).toContainText("Turned on legacy-deploy in Claude Code everywhere.");
  await expect(items.nth(1)).toContainText("Turned off csv-wrangler in Claude Code everywhere.");
  await expect(items.nth(1)).toContainText(/Undone at /);
  await expect(items.nth(1).getByRole("button", { name: /Undo/ })).toHaveCount(0);

  await items.nth(0).getByText("Show files (1)").click();
  await expect(items.nth(0).getByText("~/.claude/settings.json")).toBeVisible();
});

test("a change made in My setup shows in Activity, and its Undo marks it undone and moves focus there", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  await csv(page).click();
  await expect(csv(page)).toHaveAttribute("aria-checked", "false");

  await page.getByRole("link", { name: "Activity" }).click();
  const undo = page.getByRole("button", { name: "Undo: Turned off csv-wrangler in Claude Code everywhere." });
  await undo.click();

  const undone = page.getByText(/^Undone at /);
  await expect(undone).toBeVisible();
  await expect(undone).toBeFocused();
  await expect(undo).toHaveCount(0);
  await expect(page.getByRole("list", { name: "Changes, newest first" }).locator(":scope > li")).toHaveCount(1);

  await page.getByRole("link", { name: "My setup" }).click();
  await expect(csv(page)).toHaveAttribute("aria-checked", "true");
});

test("an Undo that's refused says why, next to the entry", async ({ page }) => {
  await fakeCore(page, {
    activity: [entry(1, false, "csv-wrangler", "2026-11-25T10:00:00Z")],
    refuseUndo: "~/.claude/settings.json has changed since, so undoing this would overwrite a newer change. Nothing was changed.",
  });
  await page.goto("/#/activity");

  await page.getByRole("button", { name: /^Undo: / }).click();

  await expect(page.getByRole("alert")).toContainText("Couldn't undo that. ~/.claude/settings.json has changed since");
  await expect(page.getByRole("button", { name: /^Undo: / })).toBeEnabled();
});

test("a change iskillo stopped partway through says so in Activity, and its Undo puts it back", async ({ page }) => {
  await fakeCore(page, { activity: [{ ...entry(1, false, "csv-wrangler", "2026-11-25T10:00:00Z"), unfinished: true }] });
  await page.goto("/#/activity");

  const row = page.locator(".activity-entry");
  await expect(row).toContainText(
    "Didn't finish: Turned off csv-wrangler in Claude Code everywhere. iskillo stopped partway. Undo puts back what it changed.",
  );
  await expectNoAxeViolations(page);
  await row.getByRole("button", { name: /^Undo: Didn't finish/ }).click();

  await expect(row).toContainText("Undone at");
});

test("an Undo iskillo stopped partway through says to undo again to finish it", async ({ page }) => {
  await fakeCore(page, { activity: [{ ...entry(1, false, "csv-wrangler", "2026-11-25T10:00:00Z"), undoing: true }] });
  await page.goto("/#/activity");

  const row = page.locator(".activity-entry");
  await expect(row).toContainText("Turned off csv-wrangler in Claude Code everywhere.");
  await expect(row).toContainText("The undo stopped partway. Undo again to finish it.");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  await row.getByRole("button", { name: /^Undo: / }).click();

  await expect(row).toContainText("Undone at");
  await expect(row).not.toContainText("The undo stopped partway");
});

test("a change whose history was cleared stays listed and says it can't be undone, with no Undo", async ({ page }) => {
  await fakeCore(page, {
    activity: [
      entry(2, true, "legacy-deploy", "2026-11-25T10:05:00Z"),
      { ...entry(1, false, "csv-wrangler", "2026-11-25T10:00:00Z"), historyClearedAt: "2026-12-01T09:00:00Z" },
    ],
  });
  await page.goto("/#/activity");

  const items = page.getByRole("list", { name: "Changes, newest first" }).locator(":scope > li");
  await expect(items.nth(1)).toContainText("Turned off csv-wrangler in Claude Code everywhere.");
  await expect(items.nth(1)).toContainText("Can't be undone: history cleared");
  await expect(items.nth(1).getByRole("button", { name: /Undo/ })).toHaveCount(0);
  await expect(items.nth(0).getByRole("button", { name: /^Undo: / })).toBeEnabled();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("with no changes yet, Activity says how to make one", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/activity");

  await expect(page.getByText("Nothing changed yet. Turn something on or off in My setup and it shows up here.")).toBeVisible();
});

test("outside the desktop app, Activity says where it shows", async ({ page }) => {
  await page.goto("/#/activity");

  await expect(page.getByText("Activity shows when iskillo runs as the desktop app.")).toBeVisible();
});

test("My setup with the toast, and Activity with files open, have no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeCore(page, { activity: [entry(1, true, "legacy-deploy", "2026-11-24T10:00:00Z", "2026-11-24T10:02:00Z")] });
  await page.goto("/#/setup");
  await csv(page).click();
  await expect(page.getByRole("button", { name: "Undo" })).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).hover();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);

  await page.getByRole("link", { name: "Activity" }).click();
  await page.getByText("Show files (1)").first().click();
  await expect(page.getByText(/^Undone at /)).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("a refused change's alert has no WCAG A/AA violations", async ({ page }) => {
  await fakeCore(page, { refuseTurn: "couldn't write ~/.claude/settings.json: permission denied" });
  await page.goto("/#/setup");
  await csv(page).click();
  await expect(page.getByRole("alert")).toContainText("permission denied");

  await expectNoAxeViolations(page);
});
