// Noticing outside edits: when the app's file watcher says the setup changed
// (another installer or a hand edit), My setup and Home read it again in
// place; and when a change is refused because a file changed outside
// iskillo, the UI says so plainly and shows the current state.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, editOutside, emitSetupChanged, fakeCore } from "./support/fakeCore";

const csv = (page: Page) => page.getByRole("switch", { name: "csv-wrangler in Claude Code" });
const groupRow = (page: Page, name: RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");
const CSV = { itemId: "orchestra/csv-wrangler", harness: "claude", on: false };

const DETECTION = {
  harnesses: [
    { harness: "claude", installed: true, version: "2.0.14", config: [{ path: "/home/sam/.claude", shown: "~/.claude" }], installUrl: "https://code.claude.com/docs/en/setup" },
    { harness: "codex", installed: false, version: null, config: [], installUrl: "https://developers.openai.com/codex/cli" },
    { harness: "opencode", installed: false, version: null, config: [], installUrl: "https://opencode.ai/docs/" },
  ],
  unsupported: [],
};

test("an outside edit updates My setup in place and keeps focus on the switch", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  await expect(csv(page)).toHaveAttribute("aria-checked", "true");
  await csv(page).focus();

  await editOutside(page, CSV);
  await emitSetupChanged(page);

  await expect(csv(page)).toHaveAttribute("aria-checked", "false");
  await expect(groupRow(page, /Orchestra/)).toContainText("1 of 3 on");
  await expect(csv(page)).toBeFocused();
});

test("a refresh keeps the scroll position", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 320 });
  await fakeCore(page);
  await page.goto("/#/setup");
  await expect(csv(page)).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 150));
  const before = await page.evaluate(() => window.scrollY);
  expect(before).toBeGreaterThan(0);

  await editOutside(page, CSV);
  await emitSetupChanged(page);

  await expect(csv(page)).toHaveAttribute("aria-checked", "false");
  expect(await page.evaluate(() => window.scrollY)).toBe(before);
});

test("Home reads the counts again after an outside edit", async ({ page }) => {
  await fakeCore(page, { detection: DETECTION });
  await page.goto("/#/home");
  const claude = page.getByRole("row", { name: /Claude Code/ });
  const before = (await claude.textContent()) ?? "";
  await expect(claude).toContainText(/\d+ of \d+ on/);
  const [, on, of] = before.match(/(\d+) of (\d+) on/) ?? [];

  await editOutside(page, CSV);
  await emitSetupChanged(page);

  await expect(claude).toContainText(`${Number(on) - 1} of ${of} on`);
});

test("a change refused because Claude Code's settings changed outside iskillo says so and shows the current state", async ({ page }) => {
  await fakeCore(page, {
    refuseTurn: { kind: "changed-outside", harness: "claude", file: "~/.claude/settings.json" },
    // What the other tool did: turned on chart-maker meanwhile.
    outsideEditOnTurn: { itemId: "orchestra/chart-maker", harness: "claude", on: true },
  });
  await page.goto("/#/setup");
  const chart = page.getByRole("switch", { name: "chart-maker in Claude Code" });
  await expect(chart).toHaveAttribute("aria-checked", "false");

  await csv(page).click();

  const alert = page.getByRole("alert");
  await expect(alert).toContainText("Claude Code's settings changed outside iskillo, so nothing was written. Here's the current state.");
  await expect(alert).toContainText("Try again if you still want the change.");
  await expect(csv(page)).toHaveAttribute("aria-checked", "true");
  await expect(chart).toHaveAttribute("aria-checked", "true");
  await expect(csv(page)).toBeFocused();
});

test("a refusal for a file that isn't an AI tool's own names the file", async ({ page }) => {
  await fakeCore(page, { refuseTurn: { kind: "changed-outside", harness: null, file: "~/.agents/.skill-lock.json" } });
  await page.goto("/#/setup");

  await csv(page).click();

  await expect(page.getByRole("alert")).toContainText("~/.agents/.skill-lock.json changed outside iskillo, so nothing was written.");
});

test("one outside edit is one refresh, however often the page was visited", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  await expect(csv(page)).toBeVisible();
  await page.getByRole("link", { name: "Activity" }).click();
  await page.getByRole("link", { name: "My setup" }).click();
  await expect(csv(page)).toBeVisible();
  const before = (await callsTo(page, "list_inventory")).length;

  await editOutside(page, CSV);
  await emitSetupChanged(page);

  await expect(csv(page)).toHaveAttribute("aria-checked", "false");
  expect((await callsTo(page, "list_inventory")).length).toBe(before + 1);
});

test("the outside-edit message has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeCore(page, { refuseTurn: { kind: "changed-outside", harness: "codex", file: "~/.codex/config.toml" } });
  await page.goto("/#/setup");
  await csv(page).click();
  await expect(page.getByRole("alert")).toContainText("Codex's settings changed outside iskillo");

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
