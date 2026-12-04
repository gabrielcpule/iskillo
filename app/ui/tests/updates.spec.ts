// Item Updates (#49): the "Update available" marker in My setup, the Updates
// page's simple list with Check now, and "Review update" opening the v0.2
// placeholder with a link to the source. Results are shaped like the core's
// (ItemUpdates in bridge/core.ts); nothing here applies an update.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { PLUGINS } from "./support/plugins";

const SHOTS = process.env.SHOTS_DIR;
const RELEASE_NOTES = "npx-skills:acme-labs/agent-skills/release-notes";

/** What item_updates answers after a check found: one skill and one plugin with updates, one plugin Claude Code updates, one skill up to date, one that couldn't be checked. */
const FOUND = {
  checkedAt: "2026-11-25T09:30:00Z",
  items: [
    {
      item: { kind: "skill", name: "release-notes", repository: "acme-labs/agent-skills" },
      installed: "1f0c9a3be2d4c5e6f708192a3b4c5d6e7f809112",
      state: { state: "available", latest: "9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e" },
      link: "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/release-notes",
      itemIds: [RELEASE_NOTES],
    },
    {
      item: { kind: "skill", name: "sql-formatter", repository: "acme-labs/agent-skills" },
      installed: "2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b",
      state: { state: "up-to-date" },
      link: "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/sql-formatter",
      itemIds: ["npx-skills:acme-labs/agent-skills/sql-formatter"],
    },
    {
      item: { kind: "skill", name: "legacy-deploy", repository: "jordan-example/deploy-skills" },
      installed: "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d",
      state: { state: "unknown", reason: "unreachable" },
      link: null,
      itemIds: [],
    },
    {
      item: { kind: "plugin", key: "commit-helper@acme-tools" },
      installed: "1.2.0",
      state: { state: "available", latest: "1.3.0" },
      link: "https://github.com/acme-labs/acme-tools/tree/HEAD/plugins/commit-helper",
      itemIds: ["claude:commit-helper@acme-tools", "plugin:commit-helper@acme-tools/write-commit"],
    },
    {
      item: { kind: "plugin", key: "code-review@claude-plugins-official" },
      installed: "1.0.0",
      state: { state: "auto-updates" },
      link: "https://github.com/anthropics/claude-plugins-official",
      itemIds: ["claude:code-review@claude-plugins-official"],
    },
  ],
};

const list = (page: Page, name: string) => page.getByRole("region", { name });

test("the Updates page lists what has an update and what Claude Code keeps current", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, { itemUpdates: FOUND });
  await page.goto("/#/updates");

  await expect(page.getByRole("heading", { level: 1, name: "Updates" })).toBeVisible();
  await expect(page.getByText("Last checked Nov 25, 2026.")).toBeVisible();
  const available = list(page, "Update available");
  await expect(available.getByRole("listitem")).toHaveCount(2);
  await expect(available.getByRole("listitem").first()).toContainText("release-notes");
  await expect(available.getByRole("listitem").first()).toContainText("Skill · From acme-labs/agent-skills");
  await expect(available.getByRole("link", { name: "release-notes" })).toHaveAttribute("href", `#/item?id=${encodeURIComponent(RELEASE_NOTES)}`);
  await expect(available.getByRole("listitem").nth(1)).toContainText("commit-helper");
  await expect(available.getByRole("listitem").nth(1)).toContainText("Plugin · From acme-tools · Version 1.3.0");
  const auto = list(page, "Kept up to date by Claude Code");
  await expect(auto.getByRole("listitem")).toHaveCount(1);
  await expect(auto).toContainText("code-review");
  await expect(auto).toContainText("Auto-updates via Claude Code");
  await expect(auto.getByRole("button")).toHaveCount(0);
  // Up to date is not listed; couldn't-check is only counted, never called up to date.
  await expect(page.getByText("sql-formatter")).toHaveCount(0);
  await expect(page.getByText("1 item couldn't be checked (offline, or not from GitHub). They aren't marked as up to date.")).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/49-updates.png`, fullPage: true });
});

test("Review update opens what comes next, with a link to the source, and changes nothing", async ({ page }) => {
  await fakeCore(page, { itemUpdates: FOUND });
  await page.goto("/#/updates");

  const review = page.getByRole("button", { name: "Review update for commit-helper" });
  await review.click();

  const dialog = page.getByRole("dialog", { name: "Update for commit-helper" });
  await expect(dialog.getByText("Seeing what changed comes next")).toBeVisible();
  await expect(dialog.getByText("The newer version is 1.3.0.")).toBeVisible();
  await expect(dialog.getByRole("link", { name: "See it on GitHub" })).toHaveAttribute("href", "https://github.com/acme-labs/acme-tools/tree/HEAD/plugins/commit-helper");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/49-review-update.png` });
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(review).toBeFocused();
  // Only reads: nothing was asked to change.
  const calls = (await page.evaluate(() => (window as unknown as { __calls: { cmd: string }[] }).__calls)).map((c) => c.cmd);
  expect(calls.filter((c) => !["item_updates", "plugin:event|listen", "plugin:event|unlisten"].includes(c))).toEqual([]);
});

test("before any check the page says so, and Check now asks and shows what it found", async ({ page }) => {
  await fakeCore(page, { checkedUpdates: FOUND, delayMs: 300 });
  await page.goto("/#/updates");

  await expect(page.getByText("Not checked yet.", { exact: false })).toBeVisible();
  await expect(page.getByRole("region", { name: "Update available" })).toHaveCount(0);
  await expectNoAxeViolations(page);

  await page.getByRole("button", { name: "Check now" }).click();

  await expect(page.getByRole("status").filter({ hasText: "Checking…" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Check now" })).toBeDisabled();
  await expect(list(page, "Update available").getByRole("listitem")).toHaveCount(2);
  await expect(page.getByRole("button", { name: "Check now" })).toBeEnabled();
  expect(await callsTo(page, "check_item_updates")).toHaveLength(1);
});

test("a check that fails says so quietly and keeps what was known", async ({ page }) => {
  await fakeCore(page, { itemUpdates: FOUND, checkedUpdates: "couldn't keep the results" });
  await page.goto("/#/updates");
  await expect(list(page, "Update available").getByRole("listitem")).toHaveCount(2);

  await page.getByRole("button", { name: "Check now" }).click();

  await expect(page.getByRole("alert")).toHaveText("Couldn't check: couldn't keep the results");
  await expect(list(page, "Update available").getByRole("listitem")).toHaveCount(2);
});

test("My setup marks skills and plugins with an update available", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, { itemUpdates: FOUND, plugins: PLUGINS });
  await page.goto("/#/setup");

  const releaseNotes = page.locator("tr.setup-row", { has: page.getByRole("link", { name: "release-notes", exact: true }) });
  await expect(releaseNotes.getByText("Update available")).toBeVisible();
  const sqlFormatter = page.locator("tr.setup-row", { has: page.getByRole("link", { name: "sql-formatter", exact: true }) });
  await expect(sqlFormatter.getByText("Update available")).toHaveCount(0);
  // The plugin's own skill is marked too.
  const writeCommit = page.locator("tr.setup-row", { has: page.getByRole("link", { name: "write-commit", exact: true }) });
  await expect(writeCommit.getByText("Update available")).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/49-setup-marker.png` });

  await page.getByRole("tab", { name: /Plugins/ }).click();
  const commitHelper = page.locator("tr.setup-row", { has: page.locator(".setup-name", { hasText: /^commit-helper/ }) });
  await expect(commitHelper.getByText("Update available")).toBeVisible();
  const pdfKit = page.locator("tr.setup-row", { has: page.locator(".setup-name", { hasText: /^pdf-kit/ }) });
  await expect(pdfKit.getByText("Update available")).toHaveCount(0);
  await expectNoAxeViolations(page);
});

test("a background check's new results reach My setup without a reload", async ({ page }) => {
  await fakeCore(page, { checkedUpdates: FOUND });
  await page.goto("/#/setup");
  const releaseNotes = page.locator("tr.setup-row", { has: page.getByRole("link", { name: "release-notes", exact: true }) });
  await expect(releaseNotes).toBeVisible();
  await expect(releaseNotes.getByText("Update available")).toHaveCount(0);

  // The app's launch-time check finished: the core kept new results and the app says so.
  await page.evaluate(async () => {
    const w = window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string) => Promise<unknown> }; __emit: (event: string) => void };
    await w.__TAURI_INTERNALS__.invoke("check_item_updates");
    w.__emit("item-updates-changed");
  });

  await expect(releaseNotes.getByText("Update available")).toBeVisible();
});
