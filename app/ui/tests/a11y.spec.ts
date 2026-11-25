// Accessibility and legibility on every page and on an open Modal:
// axe-core finds no WCAG 2.x A/AA violations, and no UI text is under 12px.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

const PAGES = [
  { path: "home", name: "Home" },
  { path: "setup", name: "My setup" },
  { path: "add", name: "Search and add" },
  { path: "updates", name: "Updates" },
  { path: "activity", name: "Activity" },
  { path: "settings", name: "Settings" },
];

const WCAG_A_AA = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22a", "wcag22aa"];

async function expectNoAxeViolations(page: Page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_A_AA).analyze();
  const summary = violations.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(" ")).join(", ")})`);
  expect(summary).toEqual([]);
}

/** Every visible element that holds text directly, with a font size under 12px. */
async function textUnder12px(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const small: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const el = node.parentElement;
      if (!el || !node.textContent?.trim() || el.getClientRects().length === 0) continue;
      if (el.closest(".sr-only, .skip")) continue;
      const size = parseFloat(getComputedStyle(el).fontSize);
      if (size < 12) small.push(`${size}px: "${node.textContent.trim().slice(0, 40)}"`);
    }
    return small;
  });
}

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
