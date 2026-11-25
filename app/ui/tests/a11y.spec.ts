// Accessibility and legibility on every page and on an open Modal:
// axe-core finds no WCAG 2.x A/AA violations, and no UI text is under 12px.
import { expect, test } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";

const PAGES = [
  { path: "home", name: "Home" },
  { path: "setup", name: "My setup" },
  { path: "add", name: "Search and add" },
  { path: "updates", name: "Updates" },
  { path: "activity", name: "Activity" },
  { path: "settings", name: "Settings" },
];

for (const { path, name } of PAGES) {
  test(`${name} has no WCAG A/AA violations and no text under 12px`, async ({ page }) => {
    await page.goto(`/#/${path}`);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(name);
    await expectNoAxeViolations(page);
    expect(await textUnder12px(page)).toEqual([]);
  });
}

test("an open Modal has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await page.goto("/#/settings");
  await page.getByRole("button", { name: "About iskillo" }).click();
  await expect(page.getByRole("dialog", { name: "About iskillo" })).toBeVisible();
  // Let the opening animation finish so contrast is measured at full opacity.
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
