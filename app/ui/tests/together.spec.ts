// Where Install (#30), Just-me settings and git (#47), Plugins (#24) and
// Check my setup (#35) meet in the UI.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { CLEAN_LINK } from "./support/fakeBridge";
import { callsTo, fakeCore } from "./support/fakeCore";
import { PROJECT, callsTo as installCallsTo, checkPath, fakeInstall } from "./support/fakeInstall";
import { shown } from "./support/inventory";
import { ACME_PLUGINS, PLUGINS } from "./support/plugins";
import { ACME, ACME_INVENTORY, PROJECTS } from "./support/projects";
import { CHECK, DETECTION, INVENTORY_WITH_MCP } from "./support/setupCheck";

const REFUSAL = { kind: "shared-through-git", file: "~/code/acme-web/.claude/settings.local.json" };
const MESSAGE = "This project's settings.local.json is shared through git, so it can't hold a Just-me setting.";

const dialog = (page: Page) => page.getByRole("dialog");
const outcome = (page: Page) => dialog(page).locator(".install-outcome li");
const tool = (page: Page, name: string) => dialog(page).getByRole("checkbox", { name });
const installButton = (page: Page) => dialog(page).getByRole("button", { name: "Install and turn on" });

// --- Installing just for you where git tracks the Just-me file -------------

async function installInTrackedProject(page: Page) {
  await fakeInstall(page, { refuseJustMe: REFUSAL });
  await page.goto(checkPath(CLEAN_LINK));
  await page.getByRole("region", { name: "Install decision" }).getByRole("button", { name: "Install and turn on" }).click();
  await expect(outcome(page).first()).toBeVisible();
  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });
  await expect(dialog(page).getByRole("alert")).toContainText(MESSAGE);
}

test("an install a tracked settings file refuses says why, and shows what was asked for", async ({ page }) => {
  await installInTrackedProject(page);

  await expect(installButton(page)).toBeDisabled();
  await expect(tool(page, "Claude Code")).toBeChecked();
  await expect(tool(page, "Codex")).not.toBeChecked();
  await expect(tool(page, "OpenCode")).not.toBeChecked();
  await expect(dialog(page).getByRole("radio", { name: "Just me" })).toBeChecked();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("its way out installs shared via git, with focus kept in the dialog", async ({ page }) => {
  await installInTrackedProject(page);

  await dialog(page).getByRole("button", { name: "Share the setting via git instead" }).click();

  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code.");
  await expect(outcome(page).last()).toHaveText("1 setting is shared with your team via git.");
  await expect(dialog(page).getByRole("alert")).toHaveCount(0);
  await expect(dialog(page).getByRole("radio", { name: "Shared via git" })).toBeChecked();
  await expect(dialog(page).getByRole("heading", { name: "What will happen" })).toBeFocused();
  await expect(installButton(page)).toBeEnabled();
  expect((await installCallsTo(page, "plan_install")).at(-1)!.args.choices).toMatchObject({ project: PROJECT, harnesses: [{ harness: "claude", sharing: "sharedViaGit" }] });
});

test("Shared via git can be picked under Claude Code too", async ({ page }) => {
  await installInTrackedProject(page);

  await dialog(page).getByRole("radio", { name: "Shared via git" }).check();

  await expect(outcome(page).last()).toHaveText("1 setting is shared with your team via git.");
  await expect(installButton(page)).toBeEnabled();
});

test("installing turned off isn't refused, since nothing is written in the project", async ({ page }) => {
  await installInTrackedProject(page);

  await dialog(page).getByRole("switch", { name: "Turn on right after installing" }).click();

  await expect(outcome(page).nth(1)).toHaveText("It stays off until you turn it on.");
  await expect(dialog(page).getByRole("alert")).toHaveCount(0);
});

// --- A plugin's Just-me switch where git tracks the Just-me file -----------

test("a Just-me plugin switch in a settings file git tracks is refused plainly, with Shared via git offered", async ({ page }) => {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, plugins: PLUGINS, projectPlugins: { [ACME]: ACME_PLUGINS }, refuseJustMeTurn: REFUSAL });
  await page.goto("/#/setup");
  await page.getByRole("button", { name: /^acme-web/ }).click();
  await page.getByRole("tab", { name: /Plugins/ }).click();
  const engKit = page.getByRole("switch", { name: /^eng-kit in Claude Code/ });
  await engKit.click();

  const alert = page.getByRole("alert");
  await expect(alert).toContainText(MESSAGE);
  await expect(engKit).toHaveAttribute("aria-checked", "true");

  await alert.getByRole("button", { name: "Save shared via git instead" }).click();

  await expect(engKit).toHaveAttribute("aria-checked", "false");
  await expect(engKit).toBeFocused();
  await expect(page.locator(".toast")).toContainText("Shared via git: teammates get it");
  expect((await callsTo(page, "set_plugin_state")).map((c) => c.args.sharing)).toEqual([undefined, "sharedViaGit"]);
});

// --- Home's table and the walkthrough's ------------------------------------

async function home(page: Page, plugins: unknown, firstLaunch: boolean) {
  await fakeCore(page, { firstLaunch, setupCheck: CHECK, detection: DETECTION, inventory: INVENTORY_WITH_MCP, plugins });
  await page.goto("/#/home");
}

test("Home's table fills the Skills, MCP servers and Plugins columns together", async ({ page }) => {
  await home(page, PLUGINS, false);

  const cells = (name: RegExp) => page.getByRole("table", { name: "What each AI tool loads" }).getByRole("row", { name }).getByRole("cell");
  await expect(cells(/Claude Code/).nth(1)).toHaveText("2 of 3 on1 managed elsewhere");
  await expect(cells(/Claude Code/).nth(2)).toHaveText("2 of 3 on");
  await expect(cells(/Codex/).nth(2)).toHaveText("2 of 2 on");
  await expect(cells(/OpenCode/).nth(1)).toHaveText("None");
  await expect(cells(/OpenCode/).nth(2)).toHaveText("2 of 2 on");
});

test("the first-launch table fills the Plugins column too, and an AI tool without plugins says None", async ({ page }) => {
  await home(page, { ...PLUGINS, groups: PLUGINS.groups.filter((g) => g.harness !== "codex") }, true);

  await expect(dialog(page)).toHaveAccessibleName("Here's your setup");
  const cells = (name: RegExp) => dialog(page).getByRole("row", { name }).getByRole("cell");
  await expect(cells(/Claude Code/).nth(2)).toHaveText("2 of 3 on");
  await expect(cells(/Codex/).nth(2)).toHaveText("None");
});

// --- Summing up many steps -------------------------------------------------

test("only a change to many skills is summed up as skills, whatever else Activity holds", async ({ page }) => {
  const file = shown(".claude/settings.json");
  const step = (item: string, kind?: string) => ({ harness: "claude", change: { kind: "turnOff", item }, file, sharing: null, ...(kind ? { kind } : {}) });
  const entry = (id: number, steps: unknown[]) => ({ id, at: "2026-11-25T14:03:09Z", summary: "x", steps, files: [{ file, format: "json", backup: null, written: null }], undoneAt: null });
  const library = { harness: null, change: { kind: "addToLibrary", item: "tidy" }, file: shown(".agents/skills/tidy"), sharing: null };
  const names = ["a", "b", "c", "d", "e"];
  await fakeCore(page, {
    activity: [
      entry(3, [library, library, ...names.map(() => step("tidy"))]),
      entry(2, names.map((n) => step(`plugin-${n}`, "plugin"))),
      entry(1, names.map((n) => step(`skill-${n}`))),
    ],
  });
  await page.goto("/#/activity");

  await expect(page.getByText("Installed tidy.", { exact: true })).toBeVisible();
  await expect(page.getByText(/Turned off plugin-a in Claude Code everywhere\. .*Turned off plugin-e in Claude Code everywhere\./)).toBeVisible();
  await expect(page.getByText("Turned off 5 skills in Claude Code everywhere.", { exact: true })).toBeVisible();
});
