// Clear history (#45): Settings' History section opens "Clear history?" with
// "Keep history" focused, saying how many changes lose their backups, about
// how much that frees, and that cleared changes (and the clearing itself)
// can't be undone. The bridge is faked: nothing is removed.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeBridge, type AppFake } from "./support/fakeBridge";

const PREVIEW = { entries: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], bytes: 3_565_158, left: [{ id: 13, reason: "unfinished" }] };

async function openSettings(page: Page, app: AppFake = {}) {
  await fakeBridge(page, {}, {}, app);
  await page.goto("/#/settings");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Settings");
}

const history = (page: Page) => page.getByRole("region", { name: "History" });
const dialog = (page: Page) => page.getByRole("dialog", { name: "Clear history?" });

async function openDialog(page: Page) {
  await history(page).getByRole("button", { name: "Clear history…" }).click();
  await expect(dialog(page)).toBeVisible();
}

test("Clear history asks first, with Keep history focused, and says what can no longer be undone", async ({ page }) => {
  await openSettings(page, { clearPreviews: [PREVIEW] });
  await expect(history(page)).toContainText("It never deletes these backups on its own.");

  await openDialog(page);

  await expect(dialog(page).getByRole("button", { name: "Keep history" })).toBeFocused();
  await expect(dialog(page)).toContainText("This removes the backups of 12 changes in Activity, about 3.4 MB.");
  await expect(dialog(page)).toContainText("Activity keeps listing them, but cleared changes can no longer be undone. Clearing history can't be undone either.");
  await expect(dialog(page)).toContainText("One change iskillo didn't finish keeps its backups, so it can still be undone or finished.");
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("Keep history closes the question and clears nothing", async ({ page }) => {
  await openSettings(page, { clearPreviews: [PREVIEW] });
  await openDialog(page);

  await dialog(page).getByRole("button", { name: "Keep history" }).click();

  await expect(dialog(page)).toHaveCount(0);
  await expect(history(page).getByRole("button", { name: "Clear history…" })).toBeFocused();
  expect(await callsTo(page, "clear_history")).toEqual([]);
});

test("Clear history sends back exactly the preview and says what it freed", async ({ page }) => {
  await openSettings(page, { clearPreviews: [PREVIEW] });
  await openDialog(page);

  await dialog(page).getByRole("button", { name: "Clear history", exact: true }).click();

  await expect(dialog(page)).toHaveCount(0);
  await expect(history(page).getByRole("status")).toHaveText("History cleared: 12 changes, about 3.4 MB freed. They can no longer be undone.");
  const clears = await callsTo(page, "clear_history");
  expect(clears.map((c) => c.args)).toEqual([{ shown: PREVIEW }]);
  await expectNoAxeViolations(page);
});

test("if Activity changed since the preview, nothing is cleared and the new preview shows", async ({ page }) => {
  const newer = { ...PREVIEW, entries: [...PREVIEW.entries, 14], bytes: 3_600_000 };
  await openSettings(page, { clearPreviews: [PREVIEW, newer], clearFailure: { kind: "changed-since-shown" } });
  await openDialog(page);

  await dialog(page).getByRole("button", { name: "Clear history", exact: true }).click();

  await expect(dialog(page).getByRole("alert")).toHaveText("Activity changed since this was worked out, so nothing was cleared. This is what would be cleared now.");
  await expect(dialog(page)).toContainText("This removes the backups of 13 changes in Activity");
  await expect(dialog(page).getByRole("button", { name: "Keep history" })).toBeFocused();
  await expectNoAxeViolations(page);

  await dialog(page).getByRole("button", { name: "Clear history", exact: true }).click();
  await expect(history(page).getByRole("status")).toContainText("13 changes");
  const clears = await callsTo(page, "clear_history");
  expect(clears.map((c) => c.args)).toEqual([{ shown: PREVIEW }, { shown: newer }]);
});

test("with no history, the question says so and can't be confirmed", async ({ page }) => {
  await openSettings(page);
  await openDialog(page);

  await expect(dialog(page)).toContainText("There's no history to clear.");
  await expect(dialog(page).getByRole("button", { name: "Clear history", exact: true })).toBeDisabled();
});

test("the question works from the keyboard: Escape keeps the history", async ({ page }) => {
  await openSettings(page, { clearPreviews: [PREVIEW] });
  await history(page).getByRole("button", { name: "Clear history…" }).focus();
  await page.keyboard.press("Enter");
  await expect(dialog(page).getByRole("button", { name: "Keep history" })).toBeFocused();

  await page.keyboard.press("Escape");

  await expect(dialog(page)).toHaveCount(0);
  expect(await callsTo(page, "clear_history")).toEqual([]);
});

test("what couldn't be deleted is named, without guessing why", async ({ page }) => {
  await openSettings(page, { clearPreviews: [PREVIEW], clearNotRemoved: ["backups/.clearing-3-0"] });
  await openDialog(page);

  await dialog(page).getByRole("button", { name: "Clear history", exact: true }).click();

  await expect(history(page)).toContainText(
    "Couldn't delete backups/.clearing-3-0 in iskillo's data folder. It may be in use or not writable. Clear history again later to try again, or delete it yourself.",
  );
  await expectNoAxeViolations(page);
});

test("a clear that stopped and couldn't move a folder back says those changes can no longer be undone", async ({ page }) => {
  await openSettings(page, {
    clearPreviews: [PREVIEW, { ...PREVIEW, entries: PREVIEW.entries.slice(1) }],
    clearFailure: { kind: "stopped", notPutBack: ["backups/.clearing-1-0"], message: "couldn't clear history" },
  });
  await openDialog(page);

  await dialog(page).getByRole("button", { name: "Clear history", exact: true }).click();

  await expect(dialog(page).getByRole("alert")).toHaveText(
    "Couldn't clear all of the history, and backups/.clearing-1-0 in iskillo's data folder couldn't be moved back. The changes whose backups it holds can no longer be undone. Clear history again to finish removing it.",
  );
  await expect(dialog(page)).toContainText("This removes the backups of 11 changes in Activity");
  await expectNoAxeViolations(page);
});
