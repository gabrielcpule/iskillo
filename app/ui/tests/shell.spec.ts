// Smoke test: the app shell opens and the rail reaches every page.
import { expect, test } from "@playwright/test";

const RAIL = ["Home", "My setup", "Search and add", "Updates", "Activity", "Settings"];

test("opens on Home with the rail showing every page", async ({ page }) => {
  await page.goto("/");
  const rail = page.getByRole("navigation", { name: "Main" });
  await expect(rail.getByRole("link")).toHaveText(RAIL);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Home");
  await expect(rail.getByRole("link", { name: "Home" })).toHaveAttribute("aria-current", "page");
});

test("the rail navigates to each page and marks it current", async ({ page }) => {
  await page.goto("/");
  const rail = page.getByRole("navigation", { name: "Main" });
  for (const name of RAIL) {
    await rail.getByRole("link", { name }).click();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(name);
    await expect(rail.getByRole("link", { name })).toHaveAttribute("aria-current", "page");
    await expect(rail.locator('[aria-current="page"]')).toHaveCount(1);
    await expect(page).toHaveTitle(`${name} – iskillo`);
  }
});

test("a page can be opened directly by its address", async ({ page }) => {
  await page.goto("/#/activity");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Activity");
});
