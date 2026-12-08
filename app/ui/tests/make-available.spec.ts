// Make available in Codex (#37): on an Orchestra skill's page, Codex's
// Everywhere cell ("Doesn't work") offers "Make available in Codex"; in My
// setup, a group of Orchestra skills Codex can't see offers it for the whole
// group as one change. Either way the skill turns up in Codex, off, the toast
// says Orchestra still owns it and offers Undo, and focus lands on Codex's new
// switch. Against the stateful fake of the core's commands.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { CODEX_INVENTORY } from "./support/inventory";
import { DETAIL_CORE } from "./support/itemDetail";

const SHOTS = process.env.SHOTS_DIR;
const grid = (page: Page) => page.getByRole("grid", { name: /Where .* is on, by AI tool and place/ });
const groupRow = (page: Page, name: RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");
const toast = (page: Page) => page.locator(".toast");

test("on a skill's page, Codex's Everywhere cell makes it available, off, with Undo in the toast", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, DETAIL_CORE);
  await page.goto(`/#/item?id=${encodeURIComponent("orchestra/chart-maker")}`);
  const make = grid(page).getByRole("button", { name: "Make available in Codex: chart-maker" });
  await expect(make).toBeVisible();
  await expect(make).toHaveAccessibleDescription(/Codex doesn't read Orchestra's folder.*Links it from Orchestra's folder into Codex's skills folder, turned off\. Orchestra still owns and updates it\./);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/37-make-available-cell.png`, fullPage: true });

  await make.click();

  expect((await callsTo(page, "make_available")).map((c) => c.args)).toEqual([{ itemIds: ["orchestra/chart-maker"] }]);
  const codex = grid(page).getByRole("switch", { name: "Codex, everywhere", exact: true });
  await expect(codex).toHaveAttribute("aria-checked", "false");
  await expect(codex).toBeFocused();
  await expect(toast(page)).toContainText("Made chart-maker available in Codex, turned off there. Orchestra still owns and updates it.");

  await toast(page).getByRole("button", { name: "Undo" }).click();

  await expect(toast(page)).toContainText("Undone: Codex doesn't see chart-maker any more.");
  await expect(grid(page).getByRole("button", { name: "Make available in Codex: chart-maker" })).toBeVisible();
});

test("a skill's page offers it only where Codex can't see Orchestra's folder, Everywhere", async ({ page }) => {
  await fakeCore(page, DETAIL_CORE);
  await page.goto(`/#/item?id=${encodeURIComponent("npx-skills:acme-labs/agent-skills/release-notes")}`);
  await expect(grid(page)).toBeVisible();

  await expect(page.getByRole("button", { name: /available in Codex/ })).toHaveCount(0);
});

test("in My setup, a group Codex can't see is made available as one change", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");
  const make = groupRow(page, /Orchestra/).getByRole("button", { name: "Make available in Codex: all 3 skills in Orchestra" });
  await expect(make).toHaveText("Make available in Codex");
  await expectNoAxeViolations(page);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/37-make-available-group.png` });

  await make.click();

  const calls = await callsTo(page, "make_available");
  expect(calls.map((c) => c.args)).toEqual([{ itemIds: ["orchestra/chart-maker", "orchestra/csv-wrangler", "orchestra/flaky-test-hunter"] }]);
  await expect(toast(page)).toContainText("Made 3 skills available in Codex, turned off there. Orchestra still owns and updates them.");
  // Each is in Codex now, off, and the group's Codex cell is its group switch.
  for (const name of ["chart-maker", "csv-wrangler", "flaky-test-hunter"]) {
    await expect(page.getByRole("switch", { name: `${name} in Codex` })).toHaveAttribute("aria-checked", "false");
  }
  await expect(groupRow(page, /Orchestra/).getByRole("button", { name: /available in Codex/ })).toHaveCount(0);
  await expect(groupRow(page, /Orchestra/).locator("td.setup-c-h").nth(1).getByRole("button")).toBeFocused();
  expect(await textUnder12px(page)).toEqual([]);

  await toast(page).getByRole("button", { name: "Undo" }).click();

  await expect(toast(page)).toContainText("Undone: Codex doesn't see those 3 skills any more.");
  await expect(groupRow(page, /Orchestra/).getByRole("button", { name: "Make available in Codex: all 3 skills in Orchestra" })).toBeVisible();
});

test("a group with skills left alone says which and why in the toast", async ({ page }) => {
  await fakeCore(page, {
    inventory: CODEX_INVENTORY,
    skipMakeAvailable: {
      "orchestra/csv-wrangler": { kind: "inTheWay", item: "csv-wrangler", at: { path: "/home/sam/.codex/skills/csv-wrangler", shown: "~/.codex/skills/csv-wrangler" } },
      "orchestra/flaky-test-hunter": { kind: "sameFolderName", item: "flaky-test-hunter", other: "chart-maker" },
    },
  });
  await page.goto("/#/setup");

  await groupRow(page, /Orchestra/).getByRole("button", { name: /available in Codex/ }).click();

  await expect(toast(page)).toContainText("Made chart-maker available in Codex, turned off there.");
  await expect(toast(page)).toContainText("2 skills were left alone: csv-wrangler, because something is already at ~/.codex/skills/csv-wrangler; flaky-test-hunter, because it has the same folder name as chart-maker.");
  await expect(page.getByRole("switch", { name: "chart-maker in Codex" })).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("switch", { name: "csv-wrangler in Codex" })).toHaveCount(0);
});

test("a refusal is said in the toast and changes nothing", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY, refuseMakeAvailable: { kind: "other", message: "something is already at ~/.codex/skills/chart-maker, so chart-maker wasn't linked there Nothing was changed." } });
  await page.goto("/#/setup");

  await groupRow(page, /Orchestra/).getByRole("button", { name: /available in Codex/ }).click();

  await expect(toast(page)).toContainText("something is already at ~/.codex/skills/chart-maker");
  await expect(page.getByRole("switch", { name: "chart-maker in Codex" })).toHaveCount(0);
});
