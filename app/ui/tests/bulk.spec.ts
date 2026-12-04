// Changing many skills at once in My setup (#22): the group switch per AI
// tool, multi-select with the selection bar, search and filters, and the
// table at 1024px. Against the stateful fake of the core (plan_skills_state
// works out the change the way the core does; set_skills_state makes it as
// one Activity entry).
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { CODEX_INVENTORY, count, INVENTORY, shown, skill, withOpenCode } from "./support/inventory";
import { ACME, ACME_INVENTORY, PROJECTS } from "./support/projects";
import { RISKY } from "./support/setupCheck";

const groupSwitch = (page: Page, group: string, tool = "Claude Code") => page.getByRole("button", { name: new RegExp(`shown in ${group} for ${tool}:`) });
const rowSwitch = (page: Page, item: string, tool = "Claude Code") => page.getByRole("switch", { name: `${item} in ${tool}`, exact: true });
const groupRow = (page: Page, name: RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");

/** INVENTORY plus a group of eight skills, all on. */
function withBigGroup() {
  const inventory = structuredClone(INVENTORY) as typeof INVENTORY;
  const id = "npx-skills:acme-labs/many";
  const items = Array.from({ length: 8 }, (_, i) => skill(id, `many-${i + 1}`, `many-${i + 1}`, "on"));
  inventory.skills.splice(2, 0, { id, source: { kind: "npxSkills", repository: "acme-labs/many", url: null }, place: shown(".agents/skills"), items, counts: count(8, 8) } as never);
  return inventory;
}

test("a small group that's all on turns off at once, as one change with one Undo", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  const group = groupSwitch(page, "acme-labs/agent-skills");
  await expect(group).toHaveAttribute("aria-pressed", "true");

  await group.click();

  await expect(rowSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "false");
  await expect(rowSwitch(page, "sql-formatter")).toHaveAttribute("aria-checked", "false");
  await expect(group).toHaveAttribute("aria-pressed", "false");
  await expect(group).toBeFocused();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  const sets = await callsTo(page, "set_skills_state");
  expect(sets).toHaveLength(1);
  expect(sets[0].args.turns).toEqual([
    { itemId: "npx-skills:acme-labs/agent-skills/release-notes", harness: "claude" },
    { itemId: "npx-skills:acme-labs/agent-skills/sql-formatter", harness: "claude" },
  ]);
  await expect(page.locator(".toast")).toContainText("Turned off release-notes in Claude Code. Turned off sql-formatter in Claude Code.");

  await page.getByRole("button", { name: "Undo" }).click();

  await expect(rowSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "true");
  await expect(rowSwitch(page, "sql-formatter")).toHaveAttribute("aria-checked", "true");
  expect(await callsTo(page, "undo_activity")).toHaveLength(1);
});

test("a mixed group asks which way: turn on the other one, or turn off all on", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  const group = groupSwitch(page, "Orchestra");
  await expect(group).toHaveAttribute("aria-pressed", "mixed");

  await group.click();

  const pop = page.getByRole("dialog", { name: "Change Orchestra in Claude Code" });
  await expect(pop).toContainText("Orchestra in Claude Code, everywhere: 2 on, 1 off.");
  await expect(pop.getByRole("button", { name: "Turn on the other 1" })).toBeFocused();
  await pop.getByRole("button", { name: "Turn off the 2 that are on" }).click();

  // The count asked about was exactly what changes, so it's made at once.
  await expect(groupRow(page, /Orchestra/)).toContainText("0 of 3 on");
  await expect(rowSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  await expect(rowSwitch(page, "flaky-test-hunter")).toHaveAttribute("aria-checked", "false");
  await expect(group).toBeFocused();
  expect((await callsTo(page, "set_skills_state"))[0].args.on).toBe(false);
});

test("a group of more than five asks first, with the core's count, and Escape keeps everything as it was", async ({ page }) => {
  await fakeCore(page, { inventory: withBigGroup() });
  await page.goto("/#/setup");
  const group = groupSwitch(page, "acme-labs/many");

  await group.click();
  const pop = page.getByRole("dialog", { name: "Change acme-labs/many in Claude Code" });
  await expect(pop).toContainText("Turn off 8 skills in Claude Code everywhere?");
  await expect(pop).toContainText("You can undo it right after, or later in Activity.");
  await expectNoAxeViolations(page);
  await page.keyboard.press("Escape");

  await expect(pop).toHaveCount(0);
  await expect(group).toBeFocused();
  expect(await callsTo(page, "set_skills_state")).toEqual([]);

  await group.click();
  await pop.getByRole("button", { name: "Turn off 8" }).click();

  await expect(groupRow(page, /acme-labs\/many/)).toContainText("0 of 8 on");
  await expect(page.locator(".toast")).toContainText("Turned off 8 skills in Claude Code.");
  expect(await callsTo(page, "set_skills_state")).toHaveLength(1);
});

test("skills managed elsewhere aren't in a group switch, and a group of only those has none", async ({ page }) => {
  const inventory = structuredClone(INVENTORY) as typeof INVENTORY;
  // Orchestra gets a plugin's skill too: still "2 of 3 on" for the switch.
  inventory.skills[0].items.push(skill("orchestra", "plugin-thing", "plugin-thing", "off", { managed: true }) as never);
  await fakeCore(page, { inventory });
  await page.goto("/#/setup");

  await expect(groupSwitch(page, "Orchestra")).toContainText("2 of 3 on");
  await expect(groupRow(page, /commit-helper plugin/)).toContainText("Managed elsewhere");
  await expect(groupRow(page, /commit-helper plugin/).getByRole("button", { name: /shown in/ })).toHaveCount(0);

  await groupSwitch(page, "Orchestra").click();
  await page.getByRole("button", { name: "Turn on the other 1" }).click();

  await expect(rowSwitch(page, "chart-maker")).toHaveAttribute("aria-checked", "true");
  expect((await callsTo(page, "set_skills_state"))[0].args.turns).toEqual([{ itemId: "orchestra/chart-maker", harness: "claude" }]);
});

test("the group switch acts on the rows the filters leave shown", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");

  await page.getByRole("searchbox", { name: "Search skills" }).fill("csv");

  await expect(groupSwitch(page, "Orchestra")).toContainText("1 of 1 on");
  await expect(page.getByRole("status").filter({ hasText: "Showing" })).toHaveText("Showing 1 of 8 skills");
  await groupSwitch(page, "Orchestra").click();
  await expect(rowSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  expect((await callsTo(page, "set_skills_state"))[0].args.turns).toEqual([{ itemId: "orchestra/csv-wrangler", harness: "claude" }]);
  await page.getByRole("searchbox", { name: "Search skills" }).fill("");
  await expect(rowSwitch(page, "flaky-test-hunter")).toHaveAttribute("aria-checked", "true");
});

test("selected skills turn off together from the selection bar, then the selection clears", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");

  await page.getByRole("checkbox", { name: "Select csv-wrangler" }).check();
  await page.getByRole("checkbox", { name: "Select release-notes" }).check();
  const bar = page.getByRole("region", { name: "Change the selected skills" });
  await expect(bar).toContainText("2 selected");
  await expect(page.getByRole("checkbox", { name: "Select every skill shown in Orchestra" })).toHaveJSProperty("indeterminate", true);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);

  await bar.getByRole("button", { name: "Turn off" }).click();

  await expect(rowSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  await expect(rowSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "false");
  await expect(bar).toHaveCount(0);
  const sets = await callsTo(page, "set_skills_state");
  expect(sets).toHaveLength(1);
  expect(sets[0].args.turns).toEqual([
    { itemId: "orchestra/csv-wrangler", harness: "claude" },
    { itemId: "npx-skills:acme-labs/agent-skills/release-notes", harness: "claude" },
  ]);
});

test("selected skills that can't change are listed with why, and only the rest are counted", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  await page.getByRole("checkbox", { name: "Select csv-wrangler" }).check();
  await page.getByRole("checkbox", { name: "Select chart-maker" }).check();
  await page.getByRole("checkbox", { name: "Select write-commit" }).check();

  await page.getByRole("region", { name: "Change the selected skills" }).getByRole("button", { name: "Turn off" }).click();

  const dialog = page.getByRole("dialog", { name: "Turn off skills" });
  await expect(dialog).toContainText("Turn off 1 skill in Claude Code everywhere?");
  await expect(dialog).toContainText("1 is already off.");
  await expect(dialog).toContainText("1 can't be changed here, so it stays as it is:");
  await expect(dialog).toContainText("write-commit in Claude Code: write-commit is managed elsewhere");
  await expectNoAxeViolations(page);
  await dialog.getByRole("button", { name: "Turn off 1" }).click();

  await expect(rowSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  await expect(rowSwitch(page, "write-commit")).toHaveAttribute("aria-checked", "true");
});

test("in a project, a change to a file shared through git asks first, even for a small group", async ({ page }) => {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY } });
  await page.goto("/#/setup");
  await page.getByRole("button", { name: /^acme-web/ }).click();
  const group = groupSwitch(page, "Orchestra", "OpenCode");
  await expect(group).toHaveAttribute("aria-pressed", "true");

  await group.click();

  // Shared via git isn't chosen yet (#57): each skill is left out with why,
  // naming the file, and nothing is offered to turn off.
  const pop = page.getByRole("dialog", { name: "Change Orchestra in OpenCode" });
  await expect(pop).toContainText(`OpenCode keeps this project setting in a file the project shares through git: ${ACME}/opencode.jsonc.`);
  await expect(pop.getByRole("button", { name: "Turn off 2" })).toHaveCount(0);
  expect(await callsTo(page, "set_skills_state")).toEqual([]);

  await pop.getByRole("button", { name: "Save these shared via git instead" }).click();

  await expect(pop).toContainText("Turn off 2 skills in OpenCode in acme-web?");
  await expect(pop).toContainText(`This changes ${ACME}/opencode.jsonc, which is shared with your team through git`);
  await pop.getByRole("button", { name: "Turn off 2" }).click();

  await expect(rowSwitch(page, "csv-wrangler", "OpenCode")).toHaveAttribute("aria-checked", "false");
  const sets = await callsTo(page, "set_skills_state");
  expect(sets).toHaveLength(1);
  expect(sets[0].args.project).toBe(ACME);
  expect((sets[0].args.turns as { sharing?: string }[]).every((t) => t.sharing === "sharedViaGit")).toBe(true);
});

test("in a project, Codex skills it can only switch everywhere have no group switch", async ({ page }) => {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY } });
  await page.goto("/#/setup");
  await page.getByRole("button", { name: /^acme-web/ }).click();

  await expect(groupRow(page, /acme-labs\/agent-skills/)).toContainText("2 of 2 on");
  await expect(groupSwitch(page, "acme-labs/agent-skills", "Codex")).toHaveCount(0);
  await expect(groupSwitch(page, "acme-labs/agent-skills", "OpenCode")).toHaveCount(1);
});

test("filters: on or off, Source, AI tool, and nothing matching", async ({ page }) => {
  await fakeCore(page, { inventory: CODEX_INVENTORY });
  await page.goto("/#/setup");
  const names = () => page.locator(".setup-row .setup-name").allTextContents();

  await page.getByRole("button", { name: "Off in every AI tool" }).click();
  expect(await names()).toEqual(["chart-maker", "legacy-deploy"]);

  await page.getByRole("button", { name: "All", exact: true }).click();
  await page.getByRole("combobox", { name: "AI tool" }).selectOption("codex");
  await expect(page.getByRole("columnheader")).toHaveText(["Select", "Name", "Codex", "Notes"]);
  expect(await names()).toEqual(["release-notes", "sql-formatter", "legacy-deploy", "commit-style"]);

  await page.getByRole("combobox", { name: "Source" }).selectOption("folder:codex");
  expect(await names()).toEqual(["commit-style"]);

  await page.getByRole("searchbox", { name: "Search skills" }).fill("nothing like this");
  await expect(page.getByText("Nothing matches these filters.")).toBeVisible();
  await page.getByRole("button", { name: "Clear filters" }).click();
  await expect(page.locator(".setup-row")).toHaveCount(9);
});

test("filters: Changed in this project, and Has findings from Check my setup", async ({ page }) => {
  const inventory = withOpenCode();
  await fakeCore(page, { inventory, projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, setupCheck: { findings: [RISKY], itemsChecked: 7, itemsPartlyChecked: 0, checked: [], notChecked: [] } });
  await page.goto("/#/setup");
  const names = () => page.locator(".setup-row .setup-name").allTextContents();
  await expect(page.getByRole("button", { name: "Changed in this project" })).toHaveCount(0);

  await page.getByRole("button", { name: /Has findings/ }).click();
  await expect(page.getByRole("button", { name: /Has findings/ })).toContainText("1");
  expect(await names()).toEqual(["meeting-notes"]);

  await page.getByRole("button", { name: /^acme-web/ }).click();
  await page.getByRole("button", { name: /Changed in this project/ }).click();
  await expect(page.getByRole("button", { name: /Changed in this project/ })).toContainText("2");
  expect(await names()).toEqual(["release-notes", "sql-formatter"]);
});

test("at 1024px the table scrolls inside its own box, with the checkboxes and names kept in view, and the page never scrolls sideways", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 768 });
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY } });
  await page.goto("/#/setup");
  await page.getByRole("combobox", { name: "Where" }).selectOption(ACME);
  await page.getByRole("checkbox", { name: "Select csv-wrangler" }).check();
  const wrap = page.locator(".setup-table-wrap");

  const sizes = await wrap.evaluate((el) => ({ scroll: el.scrollWidth, client: el.clientWidth }));
  expect(sizes.scroll, "the table is wider than its box").toBeGreaterThan(sizes.client);
  const sideways = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
  expect(sideways, "page scrolls sideways").toBe(false);

  const box = await wrap.boundingBox();
  await wrap.evaluate((el) => el.scrollTo({ left: 400 }));
  const check = await page.getByRole("checkbox", { name: "Select csv-wrangler" }).boundingBox();
  const name = await page.locator(".setup-row", { hasText: "csv-wrangler" }).locator(".setup-c-name").boundingBox();
  expect(check!.x - box!.x).toBeLessThan(40);
  expect(name!.x - box!.x).toBeGreaterThanOrEqual(39);
  expect(name!.x - box!.x).toBeLessThan(42);
  await expectNoAxeViolations(page);
});

test("at 1024px the whole question shows, the shared-via-git warning and the Undo note included", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 768 });
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY } });
  await page.goto("/#/setup");
  await page.getByRole("combobox", { name: "Where" }).selectOption(ACME);
  // The last group, at the bottom of the table's box.
  const group = groupSwitch(page, "acme-labs/agent-skills", "OpenCode");
  await group.scrollIntoViewIfNeeded();

  await group.click();
  const pop = page.getByRole("dialog", { name: "Change acme-labs/agent-skills in OpenCode" });
  await pop.getByRole("button", { name: "Save these shared via git instead" }).click();

  await expect(pop.getByText(/shared with your team through git/)).toBeInViewport({ ratio: 1 });
  await expect(pop.getByText("You can undo it right after, or later in Activity.")).toBeInViewport({ ratio: 1 });
  await expect(pop.getByRole("button", { name: "Turn off 2" })).toBeInViewport({ ratio: 1 });
  await expectNoAxeViolations(page);
});

test("the group control is a toggle button that says it's mixed and opens a question, which closes when focus leaves it", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  const group = groupSwitch(page, "Orchestra");
  await expect(group).toHaveAccessibleName("All 3 shown in Orchestra for Claude Code: 2 of 3 on");
  await expect(group).toHaveAttribute("aria-haspopup", "dialog");
  await expect(group).toHaveAttribute("aria-expanded", "false");

  await group.click();
  await expect(group).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("button", { name: "Turn on the other 1" })).toBeFocused();
  await expect(page.getByRole("button", { name: "Turn off the 2 that are on" })).toBeVisible();
  await page.getByRole("searchbox", { name: "Search skills" }).focus();

  await expect(page.getByRole("dialog", { name: "Change Orchestra in Claude Code" })).toHaveCount(0);
  await expect(group).toHaveAttribute("aria-expanded", "false");
});

test("Tab and Shift+Tab at the question's edges close it and go back to the group control; a group that changes at once has no popup", async ({ page }) => {
  await fakeCore(page);
  await page.goto("/#/setup");
  const group = groupSwitch(page, "Orchestra");
  const pop = page.getByRole("dialog", { name: "Change Orchestra in Claude Code" });
  await expect(groupSwitch(page, "acme-labs/agent-skills")).not.toHaveAttribute("aria-haspopup");

  await group.click();
  await expect(page.getByRole("button", { name: "Turn on the other 1" })).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(pop).toHaveCount(0);
  await expect(group).toBeFocused();

  await group.press("Enter");
  await expect(page.getByRole("button", { name: "Turn on the other 1" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Turn off the 2 that are on" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(pop).toHaveCount(0);
  await expect(group).toBeFocused();
});

test("skills not picked that a change switches too are named, and even a small group asks first", async ({ page }) => {
  await fakeCore(page, { bulkAlso: [{ harness: "claude", skills: ["dup-library", "dup-opencode"], on: false, project: null }] });
  await page.goto("/#/setup");

  await groupSwitch(page, "acme-labs/agent-skills").click();

  const pop = page.getByRole("dialog", { name: "Change acme-labs/agent-skills in Claude Code" });
  await expect(pop).toContainText("Also turns off dup-library and dup-opencode in Claude Code: Claude Code knows them by the same name as a skill you picked.");
  expect(await callsTo(page, "set_skills_state")).toEqual([]);
  await pop.getByRole("button", { name: "Turn off 2" }).click();
  await expect(rowSwitch(page, "release-notes")).toHaveAttribute("aria-checked", "false");
});

test("selected skills refused as Just me because the file is shared through git can be saved shared via git instead", async ({ page }) => {
  const refused = { kind: "shared-through-git", file: `${ACME}/.claude/settings.local.json` };
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, refuseJustMeTurn: refused });
  await page.goto("/#/setup");
  await page.getByRole("button", { name: /^acme-web/ }).click();
  await page.getByRole("checkbox", { name: "Select csv-wrangler" }).check();
  await page.getByRole("region", { name: "Change the selected skills" }).getByRole("button", { name: "Turn off" }).click();
  const dialog = page.getByRole("dialog", { name: "Turn off skills" });
  await expect(dialog).toContainText("This project's settings.local.json is shared through git");

  await dialog.getByRole("button", { name: "Save these shared via git instead" }).click();

  await expect(dialog).toContainText("Turn off 1 skill in Claude Code in acme-web?");
  await expect(dialog).toContainText(`This changes ${ACME}/.claude/settings.json, which is shared with your team through git`);
  await dialog.getByRole("button", { name: "Turn off 1" }).click();
  await expect(rowSwitch(page, "csv-wrangler")).toHaveAttribute("aria-checked", "false");
  expect((await callsTo(page, "set_skills_state"))[0].args.turns).toEqual([{ itemId: "orchestra/csv-wrangler", harness: "claude", sharing: "sharedViaGit" }]);
});

test("when the change isn't made, the selection stays", async ({ page }) => {
  await fakeCore(page, { refuseTurn: { kind: "changed-since-shown" } });
  await page.goto("/#/setup");
  await page.getByRole("checkbox", { name: "Select csv-wrangler" }).check();
  const bar = page.getByRole("region", { name: "Change the selected skills" });

  await bar.getByRole("button", { name: "Turn off" }).click();

  await expect(page.getByRole("alert")).toContainText("Your setup changed since this was shown, so nothing was written.");
  await expect(bar).toContainText("1 selected");
  await expect(page.getByRole("checkbox", { name: "Select csv-wrangler" })).toBeChecked();
});
