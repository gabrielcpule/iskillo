// An item's page (Item detail A): reached from My setup, an AI tool × place
// grid of switches with arrow-key movement, Compatibility in the column
// headers and "how it gets here" as notes, switches with toast Undo, "Use
// Everywhere setting", Codex's read-only project cells (ADR 0008), an item
// Orchestra owns, and Uninstall waiting at the foot. Against a stateful fake
// of the core's commands.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { DETAIL_CORE } from "./support/itemDetail";
import { ACME, NOTES } from "./support/projects";

const SHOTS = process.env.SHOTS_DIR;
const RELEASE_NOTES = "npx-skills:acme-labs/agent-skills/release-notes";

async function openItem(page: Page, id: string) {
  await fakeCore(page, DETAIL_CORE);
  await page.goto(`/#/item?id=${encodeURIComponent(id)}`);
  await expect(page.getByRole("grid")).toBeVisible();
}

const grid = (page: Page) => page.getByRole("grid", { name: /Where .* is on, by AI tool and place/ });

test("an item's name in My setup opens its page, with Everywhere, each project and its worktree", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, DETAIL_CORE);
  await page.goto("/#/setup");

  await page.getByRole("link", { name: "release-notes" }).click();

  await expect(page).toHaveURL(new RegExp(`#/item\\?id=${encodeURIComponent(RELEASE_NOTES)}$`));
  await expect(page.getByRole("heading", { level: 1, name: "release-notes" })).toBeVisible();
  await expect(page.getByRole("navigation", { name: "Breadcrumb" }).getByRole("link", { name: "My setup" })).toBeVisible();
  await expect(page.getByText("Draft release notes from merged changes.")).toBeVisible();
  await expect(page.getByText("From acme-labs/agent-skills, updated Oct 28, 2026.")).toBeVisible();
  await expect(grid(page).getByRole("rowheader")).toHaveText([/^Everywhere/, /^notes-cli/, /^acme-web/, /^fix-login.*Worktree, follows acme-web/]);
  // React runs effects twice in development; every read asks for the same item.
  expect((await callsTo(page, "item_detail")).at(-1)).toEqual({ cmd: "item_detail", args: { itemId: RELEASE_NOTES } });
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/25-item-detail.png`, fullPage: true });
});

test("a project's own skill opens from that project's view", async ({ page }) => {
  await fakeCore(page, { ...DETAIL_CORE, itemFacts: { ...DETAIL_CORE.itemFacts, "project:.claude/skills/acme-release": { source: { kind: "project" }, groupId: "project:.claude/skills", version: null, update: null, managedElsewhere: null, compatibility: [], reach: [] } } });
  await page.goto("/#/setup");
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();

  await page.getByRole("link", { name: "acme-release" }).click();

  await expect(page.getByRole("heading", { level: 1, name: "acme-release" })).toBeVisible();
  expect((await callsTo(page, "item_detail")).at(-1)).toEqual({ cmd: "item_detail", args: { itemId: "project:.claude/skills/acme-release", project: ACME } });
  // Only acme-web has it: no Everywhere row.
  await expect(grid(page).getByRole("rowheader")).toHaveText([/^acme-web/, /^fix-login/]);
});

test("column headers show only Compatibility, and how it gets to each AI tool is a note", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);

  await expect(grid(page).getByRole("columnheader")).toHaveText(["Where", "Claude CodeWorks", "CodexWorks", "OpenCodePartly works"]);
  const notes = page.getByRole("region", { name: "How it gets to each AI tool" });
  await expect(notes).toContainText("Claude Code sees it through a link in ~/.claude/skills, which points to ~/.agents/skills/release-notes.");
  await expect(notes).toContainText("Codex reads it straight from ~/.agents/skills.");
  await expect(notes).toContainText("OpenCode ignores that, so there it can use any tool.");
  // Pin a copy waits under Advanced (tests/pin.spec.ts).
  await notes.getByText("Advanced").first().click();
  await expect(notes.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" })).toBeVisible();
  // No Update known: no Review update.
  await expect(page.getByRole("link", { name: "Review update" })).toHaveCount(0);
});

test("Review update leads the header when an Update is known", async ({ page }) => {
  await openItem(page, "npx-skills:acme-labs/agent-skills/sql-formatter");

  const review = page.getByRole("button", { name: "Review update" });
  await expect(review).toBeVisible();
  await expect(page.getByText("Version 2.0.0 is available. Nothing changes until you review it.")).toBeVisible();

  // v0.1: what changed comes next; the dialog links to the source and applies nothing.
  await review.click();
  const dialog = page.getByRole("dialog", { name: "Update for sql-formatter" });
  await expect(dialog.getByText("Seeing what changed comes next")).toBeVisible();
  await expect(dialog.getByRole("link", { name: "See it on GitHub" })).toHaveAttribute("href", "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/sql-formatter");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  await dialog.getByRole("button", { name: "Done" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(review).toBeFocused();
});

test("a plugin's skill Claude Code keeps current says so instead of offering a review", async ({ page }) => {
  await fakeCore(page, { ...DETAIL_CORE, itemFacts: { ...DETAIL_CORE.itemFacts, "npx-skills:acme-labs/agent-skills/release-notes": { ...(DETAIL_CORE.itemFacts["npx-skills:acme-labs/agent-skills/release-notes"] as object), update: { kind: "autoUpdates" } } } });
  await page.goto(`/#/item?id=${encodeURIComponent(RELEASE_NOTES)}`);

  await expect(page.getByText("Auto-updates via Claude Code.", { exact: false })).toBeVisible();
  await expect(page.getByRole("button", { name: "Review update" })).toHaveCount(0);
});

test("arrow keys, Home and End move between the grid's cells, one tab stop at a time", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);
  const cell = (name: string) => grid(page).getByRole("switch", { name, exact: true });

  const first = cell("Claude Code, everywhere");
  await first.focus();
  await page.keyboard.press("ArrowRight");
  await expect(cell("Codex, everywhere")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(cell("Codex, notes-cli, follows Everywhere")).toBeFocused();
  await page.keyboard.press("End");
  await expect(cell("OpenCode, notes-cli, follows Everywhere")).toBeFocused();
  await page.keyboard.press("Home");
  await expect(cell("Claude Code, notes-cli, follows Everywhere")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(cell("Claude Code, fix-login: off, follows acme-web")).toBeFocused();
  // Only the focused cell is in the tab order.
  await expect(grid(page).locator('[data-r][tabindex="0"]')).toHaveCount(1);
});

test("turning a switch off everywhere shows a toast whose Undo turns it back on", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);
  const claude = grid(page).getByRole("switch", { name: "Claude Code, everywhere", exact: true });

  await claude.click();

  await expect(claude).toHaveAttribute("aria-checked", "false");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off release-notes in Claude Code.");
  expect(await callsTo(page, "set_skill_state")).toEqual([{ cmd: "set_skill_state", args: { itemId: RELEASE_NOTES, harness: "claude", on: false } }]);

  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(claude).toHaveAttribute("aria-checked", "true");
  await expect(claude).toBeFocused();
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/25-toggle-toast.png` });
});

test("a project change saves Just me by default, or Shared via git when chosen", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);

  await page.getByRole("radio", { name: "Shared via git" }).check();
  await grid(page).getByRole("switch", { name: "Claude Code, notes-cli, follows Everywhere" }).click();

  const exception = grid(page).getByRole("switch", { name: "Claude Code, notes-cli", exact: true });
  await expect(exception).toHaveAttribute("aria-checked", "false");
  await expect(grid(page).getByRole("row", { name: /^notes-cli/ })).toContainText("Shared via git");
  expect(await callsTo(page, "set_skill_state")).toEqual([{ cmd: "set_skill_state", args: { itemId: RELEASE_NOTES, harness: "claude", on: false, project: NOTES, sharing: "sharedViaGit" } }]);
});

test("Use Everywhere setting resets a project's exception, with Undo", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);
  const acme = () => grid(page).getByRole("row", { name: /^acme-web/ });
  await expect(acme()).toContainText("Just me");

  await page.getByRole("button", { name: "Use Everywhere setting for release-notes in Claude Code in acme-web" }).click();

  const inherited = grid(page).getByRole("switch", { name: "Claude Code, acme-web, follows Everywhere" });
  await expect(inherited).toHaveAttribute("aria-checked", "true");
  await expect(inherited).toHaveClass(/is-inherited/);
  await expect(inherited).toBeFocused();
  await expect(acme()).not.toContainText("Just me");
  expect(await callsTo(page, "use_everywhere")).toEqual([{ cmd: "use_everywhere", args: { itemId: RELEASE_NOTES, harness: "claude", project: ACME } }]);

  await page.locator(".toast").getByRole("button", { name: "Undo" }).click();

  await expect(acme()).toContainText("Just me");
});

test("Codex's project cells are read-only and say why, and worktree rows follow their project", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);

  const codex = grid(page).getByRole("switch", { name: "Codex, acme-web, follows Everywhere" });
  await expect(codex).toHaveAttribute("aria-disabled", "true");
  await expect(codex).toHaveAccessibleDescription("Codex only has one setting for this skill, used everywhere, so its project cells follow Everywhere.");
  await codex.click({ force: true });
  const worktree = grid(page).getByRole("switch", { name: "Claude Code, fix-login: off, follows acme-web" });
  await expect(worktree).toHaveAttribute("aria-disabled", "true");
  await worktree.click({ force: true });
  expect(await callsTo(page, "set_skill_state")).toEqual([]);
  await expect(page.getByRole("region", { name: "How it gets to each AI tool" })).toContainText("Codex only has one setting for this skill, used everywhere");
});

test("an item Orchestra owns can be switched, but Uninstall is left to Orchestra, and Codex can't use it", async ({ page }) => {
  await openItem(page, "orchestra/chart-maker");

  await expect(page.getByText("Orchestra installed this skill. Update or uninstall it with Orchestra.")).toBeVisible();
  await expect(grid(page).getByRole("columnheader", { name: /Codex/ })).toContainText("Doesn't work");
  // Codex's Everywhere cell offers to make it available (#37); every other Codex cell is a dash with the reason.
  await expect(grid(page).getByRole("button", { name: "Make available in Codex: chart-maker" })).toBeVisible();
  await expect(grid(page).getByRole("img", { name: /^Codex, .*: can't use it\. Codex doesn't read Orchestra's folder/ })).toHaveCount(3);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/25-orchestra-item.png`, fullPage: true });
  // Still switchable here.
  const claude = grid(page).getByRole("switch", { name: "Claude Code, everywhere", exact: true });
  await claude.click();
  await expect(claude).toHaveAttribute("aria-checked", "true");
  // Uninstall sits at the foot, disabled, pointing at Orchestra.
  const foot = page.getByRole("region", { name: "Remove from everywhere" });
  const uninstall = foot.getByRole("button", { name: "Uninstall it with Orchestra" });
  await expect(uninstall).toHaveAttribute("aria-disabled", "true");
  await expect(uninstall).toHaveAccessibleDescription("Orchestra installed this skill, so uninstall it with Orchestra.");
});

test("a library skill's foot offers Uninstall, below everything else", async ({ page }) => {
  await openItem(page, RELEASE_NOTES);

  const foot = page.getByRole("region", { name: "Remove from everywhere" });
  await expect(foot).toContainText("To stop using it in one place, turn it off there instead.");
  const uninstall = foot.getByRole("button", { name: "Uninstall…" });
  await expect(uninstall).not.toHaveAttribute("aria-disabled", "true");
  await expect(uninstall).toHaveAttribute("aria-haspopup", "dialog");
  // It's the last thing on the page.
  const below = await foot.evaluate((el) => el.nextElementSibling === null && el.parentElement?.lastElementChild === el);
  expect(below).toBe(true);
});

test("an item that's gone says so and points to Activity", async ({ page }) => {
  await fakeCore(page, DETAIL_CORE);
  await page.goto("/#/item?id=orchestra%2Fgone");

  await expect(page.getByRole("heading", { level: 1, name: "This item isn't installed any more" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Open Activity" })).toHaveAttribute("href", "#/activity");
  await expectNoAxeViolations(page);
});

test("at 1024px the grid fits without scrolling the page sideways", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 800 });
  await openItem(page, RELEASE_NOTES);

  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
