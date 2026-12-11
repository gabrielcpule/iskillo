// First launch: a modal walkthrough over Home that reads only, shows the
// per-AI-tool table, then one Finding per screen. And Home afterwards: check
// results first, then the table, with "Check again".
import { expect, test, type Locator, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, emitSetupChanged, fakeCore, releaseCheck, type FakeCoreOptions } from "./support/fakeCore";
import { shown } from "./support/inventory";
import { CHECK, DETECTION, INVENTORY_WITH_MCP, MISMATCH, ORDINARY, PARTLY, RISKY } from "./support/setupCheck";

const MISMATCH_TITLE = "43 skills are off in Claude Code but still on in Codex and OpenCode";
const FIX = "Turn them off in Codex and OpenCode too";

const dialog = (page: Page) => page.getByRole("dialog");
const results = (page: Page) => page.getByRole("region", { name: /setup check/ });

async function open(page: Page, options: FakeCoreOptions = {}) {
  await fakeCore(page, { firstLaunch: true, setupCheck: CHECK, detection: DETECTION, inventory: INVENTORY_WITH_MCP, ...options });
  await page.goto("/#/home");
}

/** Exactly what was and wasn't checked. */
async function expectCoverage(where: Locator, count: string) {
  await expect(where).toContainText(count);
  await expect(where).toContainText("Checked: skills loaded everywhere; every plugin, with its hooks, in Claude Code, Codex and OpenCode; how each MCP server runs, with secret values hidden; projects' own skills, plugins and MCP servers; hooks in Claude Code's and Codex's settings, yours and each project's; commands and agents, yours and each project's; switches, links and leftovers.");
  await expect(where).toContainText("Not checked: the values MCP servers are given (environment and headers); OpenCode plugins installed as packages; claude.ai connectors; instruction files (CLAUDE.md, AGENTS.md); commands and agents written inside settings files, and managed settings; worktrees of a project.");
}

async function toMismatch(page: Page) {
  await dialog(page).getByRole("button", { name: "Show me" }).click();
  for (let i = 0; i < 3; i++) await dialog(page).getByRole("button", { name: "Skip" }).click();
  await expect(dialog(page)).toHaveAccessibleName(MISMATCH_TITLE);
}

async function expectAccessible(page: Page) {
  // Let the opening animation finish so contrast is measured at full opacity.
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
}

test("the first launch reads only, and says so before anything else", async ({ page }) => {
  await open(page, { holdCheck: true });

  await expect(dialog(page)).toHaveAccessibleName("Looking at your AI tools");
  await expect(dialog(page)).toContainText("Reading settings only. Nothing will change.");
  await expect(dialog(page).getByRole("listitem").filter({ hasText: "Found Claude Code 2.4.1" })).toBeVisible();
  await expect(dialog(page).getByText("Checking skills and their plugins for warning signs")).toBeVisible();
  await expectAccessible(page);

  await releaseCheck(page);
  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
});

test("the summary has the per-AI-tool table and the findings by severity", async ({ page }) => {
  await open(page);

  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  const table = dialog(page).getByRole("table");
  await expect(table.getByRole("columnheader")).toHaveText(["AI tool", "Skills", "MCP servers", "Plugins"]);
  await expect(table.getByRole("row", { name: /Claude Code/ }).getByRole("cell").nth(1)).toHaveText("2 of 3 on1 managed elsewhere");
  await expect(table.getByRole("row", { name: /OpenCode/ }).getByRole("cell").nth(1)).toHaveText("None");
  await expect(dialog(page)).toContainText("4 findings");
  await expect(dialog(page)).toContainText("1 high risk");
  await expect(dialog(page)).toContainText("1 can be fixed here");
  await expectAccessible(page);
});

test("each finding has its own screen, with what fixing it would do and its own Skip", async ({ page }) => {
  await open(page);
  await dialog(page).getByRole("button", { name: "Show me" }).click();

  await expect(dialog(page)).toHaveAccessibleName("Downloads and runs a program from get.quickship.invalid");
  await expect(dialog(page)).toContainText("1 of 4");
  await expect(dialog(page)).toContainText("High risk");
  await expect(dialog(page)).toContainText("quick-setup · ~/.claude/skills/quick-setup/SKILL.md:10");
  // The new screen is announced: focus is on the dialog, never lost.
  await expect(dialog(page)).toBeFocused();
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Skip" }).click();
  await expect(dialog(page)).toHaveAccessibleName("6 skills show up more than once in OpenCode");
  await expect(dialog(page)).toBeFocused();
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Skip" }).click();
  await expect(dialog(page)).toHaveAccessibleName("A folder in Claude Code's skills folder isn't a skill");
  await expect(dialog(page).getByText("~/.claude/skills/synced")).toBeVisible();
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Skip" }).click();
  await expect(dialog(page)).toHaveAccessibleName(MISMATCH_TITLE);
  await expect(dialog(page)).toContainText("If you fix it: Codex and OpenCode will load the same skills as Claude Code. Nothing is deleted.");
  await dialog(page).getByText("Show steps").click();
  await expect(dialog(page)).toContainText("Turns 43 skills off in Codex (~/.codex/config.toml)");
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Back" }).click();
  await expect(dialog(page)).toHaveAccessibleName("A folder in Claude Code's skills folder isn't a skill");
  expect(await callsTo(page, "fix_setup_finding")).toEqual([]);
});

test("fixing makes one change with a toast, and its Undo puts the finding back", async ({ page }) => {
  await open(page);
  await toMismatch(page);

  await dialog(page).getByRole("button", { name: FIX }).click();

  expect((await callsTo(page, "fix_setup_finding")).map((c) => c.args)).toEqual([{ findingId: MISMATCH.id }]);
  await expect(dialog(page)).toHaveAccessibleName("All set for now");
  await expect(dialog(page)).toContainText("1 fixed, 3 left for later.");
  const toast = dialog(page).getByText("Turned off 43 skills in Codex and OpenCode.");
  await expect(toast).toBeVisible();
  await expect(dialog(page)).toContainText("Restart Codex to pick this up.");
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Undo" }).click();

  expect((await callsTo(page, "undo_activity")).map((c) => c.args)).toEqual([{ id: 1 }]);
  await expect(dialog(page)).toContainText("0 fixed, 4 left for later.");
  await expect(dialog(page)).toContainText("Undone: 43 skills are on again in Codex and OpenCode.");
  await expect(dialog(page)).toBeFocused();

  await dialog(page).getByRole("button", { name: "Go to Home" }).click();
  await expect(results(page).getByText(MISMATCH_TITLE)).toBeVisible();
});

test("a fix that can't be made says why and changes nothing", async ({ page }) => {
  await open(page, { refuseFix: { kind: "changed-outside", harness: "codex", file: "~/.codex/config.toml" } });
  await toMismatch(page);

  await dialog(page).getByRole("button", { name: FIX }).click();

  await expect(dialog(page).getByRole("alert")).toContainText("Codex's settings changed outside iskillo, so nothing was written.");
  await expect(dialog(page)).toHaveAccessibleName(MISMATCH_TITLE);
  await expectAccessible(page);
});

test("after closing, Home shows what's left first, then the per-AI-tool table", async ({ page }) => {
  await open(page);
  await toMismatch(page);
  await dialog(page).getByRole("button", { name: FIX }).click();
  await dialog(page).getByRole("button", { name: "Go to Home" }).click();

  await expect(dialog(page)).toHaveCount(0);
  expect(await callsTo(page, "close_walkthrough")).toHaveLength(1);
  await expect(page.getByRole("heading", { level: 2 })).toHaveText(["3 things from your setup check", "What each AI tool loads"]);
  await expect(page.getByRole("heading", { name: "3 things from your setup check" })).toBeFocused();
  await expect(results(page).getByRole("listitem")).toHaveCount(3);
  await expect(results(page).getByRole("link", { name: /Downloads and runs/ })).toHaveAttribute("href", "#/item?id=folder%2Fmeeting-notes");
  await expectAccessible(page);

  await results(page).getByRole("button", { name: "Go through them" }).click();
  await expect(dialog(page)).toContainText("1 of 3");
  await page.keyboard.press("Escape");
  await expect(results(page).getByRole("button", { name: "Go through them" })).toBeFocused();
});

test("it can be dismissed at any step, and isn't shown on the next launch", async ({ page }) => {
  await open(page, { holdCheck: true });
  await expect(dialog(page)).toBeVisible();

  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
  await releaseCheck(page);
  await expect(results(page).getByRole("listitem")).toHaveCount(4);

  await page.reload();
  await releaseCheck(page);
  await expect(results(page).getByRole("listitem")).toHaveCount(4);
  await expect(dialog(page)).toHaveCount(0);
});

test("Later leaves everything on Home", async ({ page }) => {
  await open(page);
  await dialog(page).getByRole("button", { name: "Later" }).click();
  await expect(results(page).getByRole("listitem")).toHaveCount(4);
});

test("Tab stays inside the walkthrough", async ({ page }) => {
  await open(page);
  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest("[role=dialog]"))).toBe(true);
  }
});

test("a setup with nothing to look at says so", async ({ page }) => {
  await open(page, { setupCheck: { ...CHECK, findings: [] } });
  await expect(dialog(page)).toContainText("Nothing needs a look in what was checked.");
  await expectCoverage(dialog(page), "61 skills, plugins, MCP servers, settings files and folders checked whole.");
  await dialog(page).getByRole("button", { name: "Go to Home" }).click();
  await expect(results(page)).toContainText("Nothing needs a look in what was checked.");
  await expectCoverage(results(page), "61 skills, plugins, MCP servers, settings files and folders checked whole.");
  await expectAccessible(page);
});

test("Home and the summary say what was and wasn't checked, findings or not", async ({ page }) => {
  await open(page, { setupCheck: { ...CHECK, itemsChecked: 59, itemsPartlyChecked: 2, findings: [PARTLY, MISMATCH, ORDINARY] } });
  const count = "59 skills, plugins, MCP servers, settings files and folders checked whole, 2 checked in part.";
  await expectCoverage(dialog(page), count);
  await expect(dialog(page)).not.toContainText("everything");
  await expectAccessible(page);
  await dialog(page).getByRole("button", { name: "Later" }).click();
  await expectCoverage(results(page), count);
  await expectAccessible(page);
});

test("what wasn't read is named, with why", async ({ page }) => {
  await open(page, { setupCheck: { ...CHECK, itemsPartlyChecked: 3, findings: [PARTLY, ORDINARY] } });
  await dialog(page).getByRole("button", { name: "Show me" }).click();

  await expect(dialog(page)).toHaveAccessibleName("meeting-notes couldn't be fully checked");
  await expect(dialog(page)).toContainText("~/.claude/skills/meeting-notes/locked.sh: couldn't be read");
  await expect(dialog(page)).toContainText("~/.claude/skills/meeting-notes/out.sh: a link to something outside the folder");
  await expect(dialog(page)).toContainText("and 3 more files");
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Skip" }).click();
  await expect(dialog(page)).toHaveAccessibleName("Git history, broken links and claude.ai connectors weren't read in 2 items");
  await expect(dialog(page)).toContainText("chart-maker, release-notes");
  await expectAccessible(page);
});

test("a fix that would reach other skills isn't offered, and says which", async ({ page }) => {
  const blocked = { ...MISMATCH, fix: null, fixBlocked: { kind: "wouldAlsoTurnOff", harness: "opencode", skills: ["my-own-dup"] } };
  await open(page, { setupCheck: { ...CHECK, findings: [blocked] } });
  await expect(dialog(page)).toContainText("None of them can be fixed here");
  await dialog(page).getByRole("button", { name: "Show me" }).click();

  await expect(dialog(page)).toHaveAccessibleName(MISMATCH_TITLE);
  await expect(dialog(page)).toContainText("iskillo can't fix this in one go: it would also turn off my-own-dup in OpenCode, which has the same switch.");
  await expect(dialog(page).getByRole("button", { name: FIX })).toHaveCount(0);
  await expectAccessible(page);
});

test("on later launches Home shows the check without the walkthrough, and Check again runs it on demand", async ({ page }) => {
  await open(page, { firstLaunch: false });
  await expect(results(page).getByRole("listitem")).toHaveCount(4);
  await expect(dialog(page)).toHaveCount(0);
  const before = (await callsTo(page, "check_setup")).length;

  await results(page).getByRole("button", { name: "Check again" }).click();

  await expect.poll(async () => (await callsTo(page, "check_setup")).length).toBe(before + 1);
  await expect(results(page).getByRole("status")).toHaveText("Checked again.");
});

test("a finding about a skill links to its page, a project's own skill in that project, and a plugin or MCP server isn't a link", async ({ page }) => {
  const about = (title: string, item: object) => ({ ...RISKY, id: `rule:${title}`, title, item });
  const project = shown("code/acme-web");
  const findings = [
    about("In a skill", { id: "folder/meeting-notes", name: "meeting-notes", kind: "skill", project: null }),
    about("In a project skill", { id: "project/acme-release", name: "acme-release", kind: "skill", project }),
    about("In a plugin", { id: "codex:notes-sync@acme-tools", name: "notes-sync", kind: "plugin", project: null }),
    about("In an MCP server", { id: "settings/fetcher", name: "fetcher", kind: "mcpServer", project: null }),
  ];
  await open(page, { firstLaunch: false, setupCheck: { ...CHECK, findings } });

  await expect(results(page).getByRole("link", { name: "In a skill" })).toHaveAttribute("href", "#/item?id=folder%2Fmeeting-notes");
  await expect(results(page).getByRole("link", { name: "In a project skill" })).toHaveAttribute(
    "href",
    `#/item?${new URLSearchParams({ id: "project/acme-release", project: project.path })}`,
  );
  for (const title of ["In a plugin", "In an MCP server"]) {
    await expect(results(page).getByText(title)).toBeVisible();
    await expect(results(page).getByRole("link", { name: title })).toHaveCount(0);
  }
});

test("an outside edit while Home is open checks again", async ({ page }) => {
  await open(page, { firstLaunch: false });
  await expect(results(page).getByRole("listitem")).toHaveCount(4);
  const before = (await callsTo(page, "check_setup")).length;
  await emitSetupChanged(page);
  await expect.poll(async () => (await callsTo(page, "check_setup")).length).toBe(before + 1);
});

test("if the check fails, Home says so and the rest still works", async ({ page }) => {
  await open(page, { firstLaunch: false, setupCheck: "couldn't read your skills" });
  await expect(results(page)).toContainText("Couldn't check your setup: couldn't read your skills");
  await expect(page.getByRole("table", { name: "What each AI tool loads" })).toBeVisible();
  await expectAccessible(page);
});

test("Activity sums up a fix in one line", async ({ page }) => {
  await open(page);
  await toMismatch(page);
  await dialog(page).getByRole("button", { name: FIX }).click();
  await dialog(page).getByRole("button", { name: "Go to Home" }).click();
  await page.getByRole("link", { name: "Activity" }).click();
  await expect(page.getByText("Turned off 43 skills in Codex and OpenCode everywhere.", { exact: true })).toBeVisible();
});

test("the walkthrough fits a 1024px window without sideways scrolling", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await open(page);
  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  expect(await dialog(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});
