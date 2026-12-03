// Projects in My setup: the Where column (Everywhere and each project,
// worktrees under their repo, the missing count, pin, add a folder), the
// picker at 1024px, and a project's view: outlined switches that follow
// Everywhere, one legend line, Just me / Shared via git tags only on the
// project's own settings, and Use Everywhere setting. Against a stateful
// fake of the core's commands.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { ACME, ACME_INVENTORY, PROJECTS } from "./support/projects";

const SHOTS = process.env.SHOTS_DIR;

async function open(page: Page) {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY } });
  await page.goto("/#/setup");
}

const where = (page: Page) => page.getByRole("complementary", { name: "Where settings apply" });

async function openAcme(page: Page) {
  await open(page);
  await where(page).getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();
}

test("the Where column lists Everywhere and the projects, most recent first, with worktrees and the missing count", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);

  const column = where(page);
  await expect(column.getByRole("button", { name: /^Everywhere/ })).toHaveAttribute("aria-pressed", "true");
  const projects = column.getByRole("button", { name: /^(notes-cli|acme-web)/ });
  await expect(projects).toHaveText([/notes-cli/, /acme-web/]);
  const worktrees = column.getByRole("list", { name: "Worktrees of acme-web" });
  await expect(worktrees).toContainText("fix-login");
  await expect(worktrees).toContainText("follows acme-web");
  // Worktrees are read-only rows: nothing to press.
  await expect(worktrees.getByRole("button")).toHaveCount(0);
  await expect(column).toContainText("1 missing folder hidden");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/21-where-column.png`, fullPage: true });
});

test("a project's view outlines inherited switches, with one legend line and tags only on exceptions", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openAcme(page);

  await expect(page.getByText("An outlined switch follows your Everywhere setting.")).toBeVisible();
  // Inherited: outlined, and named "from Everywhere" for screen readers, with no text of its own.
  const csv = page.getByRole("switch", { name: "csv-wrangler in Claude Code, from Everywhere" });
  await expect(csv).toHaveClass(/is-inherited/);
  const csvRow = page.getByRole("row", { name: /csv-wrangler/ });
  await expect(csvRow).not.toContainText("Just me");
  await expect(csvRow).not.toContainText("Use Everywhere setting");
  // Exceptions: a filled switch with who it reaches.
  const notes = page.getByRole("switch", { name: "release-notes in Claude Code", exact: true });
  await expect(notes).not.toHaveClass(/is-inherited/);
  await expect(notes).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("row", { name: /release-notes/ })).toContainText("Just me");
  await expect(page.getByRole("row", { name: /sql-formatter/ })).toContainText("Shared via git");
  // The project's own skills come first.
  await expect(page.getByRole("rowheader").first()).toContainText("This project's .claude/skills");
  // Codex can't switch a library skill for one project; OpenCode's changes are shared.
  const codex = page.getByRole("switch", { name: "release-notes in Codex, from Everywhere" });
  await expect(codex).toHaveAttribute("aria-disabled", "true");
  await expect(page.getByText("Codex turns a skill on or off everywhere")).toBeVisible();
  await expect(page.getByText("OpenCode has no Just me setting for a project")).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/21-project-view.png`, fullPage: true });
});

test("turning a skill off in a project saves it just for me and makes it an exception", async ({ page }) => {
  await openAcme(page);

  await page.getByRole("switch", { name: "csv-wrangler in Claude Code, from Everywhere" }).click();

  const csv = page.getByRole("switch", { name: "csv-wrangler in Claude Code", exact: true });
  await expect(csv).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("row", { name: /csv-wrangler/ })).toContainText("Just me");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off csv-wrangler in Claude Code in acme-web.");
  await expect(toast).toContainText("Just me: teammates don't get it.");
  expect(await callsTo(page, "set_skill_state")).toEqual([
    { cmd: "set_skill_state", args: { itemId: "orchestra/csv-wrangler", harness: "claude", on: false, project: ACME } },
  ]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/21-just-me-change.png` });
});

test("an OpenCode change in a project says it's shared via git", async ({ page }) => {
  await openAcme(page);

  await page.getByRole("switch", { name: "csv-wrangler in OpenCode, from Everywhere" }).click();
  // Asked first: OpenCode keeps it in the project's shared file.
  await page.getByRole("dialog", { name: "Change it for the whole team?" }).getByRole("button", { name: "Change it for the team" }).click();

  await expect(page.getByRole("row", { name: /csv-wrangler/ })).toContainText("Shared via git");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("OpenCode has no Just me setting, so this is shared via git.");
});

test("Use Everywhere setting drops the exception, and Undo brings it back", async ({ page }) => {
  await openAcme(page);
  const row = () => page.getByRole("row", { name: /release-notes/ });

  await page.getByRole("button", { name: "Use Everywhere setting for release-notes in Claude Code" }).click();

  const inherited = page.getByRole("switch", { name: "release-notes in Claude Code, from Everywhere" });
  await expect(inherited).toHaveAttribute("aria-checked", "true");
  await expect(inherited).toBeFocused();
  await expect(row()).not.toContainText("Just me");
  await expect(page.locator(".toast")).toContainText("release-notes in Claude Code follows your Everywhere setting in acme-web again.");
  expect(await callsTo(page, "use_everywhere")).toEqual([{ cmd: "use_everywhere", args: { itemId: "npx-skills:acme-labs/agent-skills/release-notes", harness: "claude", project: ACME } }]);

  await page.getByRole("button", { name: "Undo" }).click();

  await expect(page.getByRole("switch", { name: "release-notes in Claude Code", exact: true })).toHaveAttribute("aria-checked", "false");
  await expect(row()).toContainText("Just me");
});

test("pinning a project moves it to the top and keeps it pressed", async ({ page }) => {
  await open(page);
  const pin = where(page).getByRole("button", { name: "Pin acme-web" });

  await pin.click();

  await expect(where(page).getByRole("button", { name: "Unpin acme-web" })).toHaveAttribute("aria-pressed", "true");
  await expect(where(page).getByRole("button", { name: /^(notes-cli|acme-web)/ })).toHaveText([/acme-web/, /notes-cli/]);
  expect(await callsTo(page, "pin_project")).toEqual([{ cmd: "pin_project", args: { folder: ACME, pinned: true } }]);
});

test("adding a project folder lists it and opens its view", async ({ page }) => {
  await open(page);
  await page.getByRole("button", { name: "Add a project folder" }).click();
  const dialog = page.getByRole("dialog", { name: "Add a project folder" });
  await expect(dialog.getByRole("textbox", { name: "Folder" })).toBeFocused();
  await expectNoAxeViolations(page);

  await dialog.getByRole("textbox", { name: "Folder" }).fill("not/a/path");
  await dialog.getByRole("button", { name: "Add folder" }).click();
  await expect(dialog.getByRole("alert")).toContainText("Couldn't add it: not/a/path isn't a folder");

  await dialog.getByRole("textbox", { name: "Folder" }).fill("/home/sam/work/side-quest");
  await dialog.getByRole("button", { name: "Add folder" }).click();

  await expect(dialog).toBeHidden();
  await expect(where(page).getByRole("button", { name: /^side-quest/ })).toHaveAttribute("aria-pressed", "true");
  expect((await callsTo(page, "list_inventory")).at(-1)).toEqual({ cmd: "list_inventory", args: { project: "/home/sam/work/side-quest" } });
});

test("at 1024px the Where column becomes a picker that lists the projects", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 800 });
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY } });
  await page.goto("/#/setup");

  await expect(where(page)).toBeHidden();
  const picker = page.getByRole("combobox", { name: "Where" });
  await expect(picker.locator("option")).toHaveText(["Everywhere", "notes-cli", "acme-web"]);
  await picker.selectOption({ label: "acme-web" });

  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();
  await expect(page.getByText("An outlined switch follows your Everywhere setting.")).toBeVisible();
  // Nothing scrolls the page sideways.
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/21-picker-1024.png`, fullPage: true });
});

test("a Just-me change written to the repository's one file says it applies to all of the repository", async ({ page }) => {
  const file = { path: `${ACME}/.claude/settings.local.json`, shown: "~/code/acme-web/.claude/settings.local.json" };
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, turnNotes: [{ kind: "appliesToRepository", harness: "claude", repository: "acme-web", file }] });
  await page.goto("/#/setup");
  await where(page).getByRole("button", { name: /^acme-web/ }).click();

  await page.getByRole("switch", { name: "csv-wrangler in Claude Code, from Everywhere" }).click();

  await expect(page.locator(".toast")).toContainText("Claude Code keeps one Just-me file for all of acme-web, so this applies to all of acme-web: its other folders and worktrees too.");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
