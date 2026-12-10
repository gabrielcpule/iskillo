// Check my setup at work (#98): it shows how far it has got from the core's
// own count, and for how long; it's announced politely; the first-launch
// walkthrough finishes on the first result even when the setup changed
// meanwhile and another run is queued; and the user can go on without
// waiting for it.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, emitSetupChanged, fakeCore, releaseCheck, sendProgress, type FakeCoreOptions } from "./support/fakeCore";
import { CHECK, DETECTION, INVENTORY_WITH_MCP } from "./support/setupCheck";

const dialog = (page: Page) => page.getByRole("dialog");
const results = (page: Page) => page.getByRole("region", { name: /setup check/ });
/** What screen readers are told about the check's progress. */
const announced = (where: ReturnType<Page["getByRole"]>) => where.locator("[aria-live=polite]").filter({ hasText: /Checked|Reading what's installed/ });

async function open(page: Page, options: FakeCoreOptions = {}) {
  await fakeCore(page, { firstLaunch: true, setupCheck: CHECK, detection: DETECTION, inventory: INVENTORY_WITH_MCP, ...options });
  await page.goto("/#/home");
}

async function expectAccessible(page: Page) {
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
}

test("while the first launch checks, it shows how far it has got, what it's reading, and for how long", async ({ page }) => {
  await open(page, { holdCheck: "each" });
  await expect(dialog(page)).toHaveAccessibleName("Looking at your AI tools");
  await expect.poll(async () => (await callsTo(page, "check_setup")).length).toBe(1);

  // Before the core has counted what it will read.
  await expect(dialog(page)).toContainText("Reading what's installed");
  await sendProgress(page, { checked: 0, total: 203, reading: "quick-setup" });
  await expect(dialog(page)).toContainText("Checked 0 of 203");
  await expect(dialog(page)).toContainText("Reading quick-setup");
  await sendProgress(page, { checked: 40, total: 203, reading: "meeting-notes" });

  const bar = dialog(page).getByRole("progressbar", { name: "Setup check" });
  await expect(bar).toHaveAttribute("value", "40");
  await expect(bar).toHaveAttribute("max", "203");
  await expect(dialog(page)).toContainText(/Checked 40 of 203 · \d+ s/);
  await expect(dialog(page)).toContainText("Reading meeting-notes");
  await expect(announced(dialog(page))).toHaveText("Checked 40 of 203");
  await expectAccessible(page);

  await releaseCheck(page);
  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  await expect(dialog(page)).toContainText("4 findings");
});

test("progress is announced a tenth of the way at a time, not at every step", async ({ page }) => {
  await open(page, { holdCheck: "each" });
  await expect.poll(async () => (await callsTo(page, "check_setup")).length).toBe(1);

  await sendProgress(page, { checked: 21, total: 100, reading: "a" });
  await expect(announced(dialog(page))).toHaveText("Checked 21 of 100");
  await sendProgress(page, { checked: 25, total: 100, reading: "b" });
  await expect(dialog(page)).toContainText("Checked 25 of 100");
  await expect(announced(dialog(page))).toHaveText("Checked 21 of 100");
  await sendProgress(page, { checked: 30, total: 100, reading: "c" });
  await expect(announced(dialog(page))).toHaveText("Checked 30 of 100");
});

test("the walkthrough finishes on the first result, even when the setup changed and another run is queued", async ({ page }) => {
  await open(page, { holdCheck: "each" });
  await expect.poll(async () => (await callsTo(page, "check_setup")).length).toBe(1);

  // Claude Code (say) changes a file the check reads while it runs.
  await emitSetupChanged(page);
  await releaseCheck(page);

  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  await expect(dialog(page)).toContainText("4 findings");
  // The run after it is under way, and Home (behind the dialog) says why.
  await expect.poll(async () => (await callsTo(page, "check_setup")).length).toBe(2);
  await expect(page.locator("#root")).toContainText("Checking again, because your setup changed while it was being checked. What's shown is from the check before.");
  await expect(dialog(page).getByRole("button", { name: "Show me" })).toBeVisible();

  await releaseCheck(page);
  await expect(page.locator("#root")).not.toContainText("Checking again");
  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
});

test("the user can go on without waiting, and the findings show up when the check is done", async ({ page }) => {
  await open(page, { holdCheck: true });
  await sendProgress(page, { checked: 3, total: 12, reading: "quick-setup" });

  await dialog(page).getByRole("button", { name: "Show what's found so far" }).click();

  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  await expect(dialog(page).getByRole("table")).toBeVisible();
  await expect(dialog(page)).toContainText("Checking skills and their plugins for warning signs");
  await expect(dialog(page)).toContainText("It keeps going while you look. What it finds shows here and on Home when it's done.");
  await expect(dialog(page).getByRole("button", { name: "Show me" })).toHaveCount(0);
  await expectAccessible(page);

  await sendProgress(page, { checked: 9, total: 12, reading: "meeting-notes" });
  await expect(dialog(page)).toContainText("Checked 9 of 12");
  await releaseCheck(page);

  await expect(dialog(page)).toContainText("4 findings");
  await expect(dialog(page)).not.toContainText("It keeps going");
  await expect(dialog(page).getByRole("button", { name: "Show me" })).toBeVisible();
});

test("Home shows the check at work, then its result", async ({ page }) => {
  await open(page, { firstLaunch: false, holdCheck: true });
  await expect(results(page).getByRole("status")).toHaveText("Checking your setup. Reading only.");

  await sendProgress(page, { checked: 40, total: 203, reading: "meeting-notes" });

  await expect(results(page)).toContainText(/Checked 40 of 203 · \d+ s/);
  await expect(results(page).getByRole("progressbar", { name: "Setup check" })).toBeVisible();
  await expect(announced(results(page))).toHaveText("Checked 40 of 203");
  await expectAccessible(page);

  await releaseCheck(page);
  await expect(results(page).getByRole("listitem")).toHaveCount(4);
  await expect(results(page).getByRole("progressbar")).toHaveCount(0);
  await expect(results(page)).not.toContainText("Checked 40 of 203");
});
