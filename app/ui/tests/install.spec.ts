// The Install dialog (variant A plus B's review table), against a fake of
// the install commands that answers with exactly what the core plans.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { CLEAN_LINK, RISKY_LINK } from "./support/fakeBridge";
import { MCP_LINK, PROJECT, RISKY_SKILL_LINK, callsTo, checkPath, fakeInstall } from "./support/fakeInstall";

const bar = (page: Page) => page.getByRole("region", { name: "Install decision" });
const dialog = (page: Page) => page.getByRole("dialog");
const outcome = (page: Page) => dialog(page).locator(".install-outcome li");
const tool = (page: Page, name: string) => dialog(page).getByRole("checkbox", { name });
const turnOn = (page: Page) => dialog(page).getByRole("switch", { name: "Turn on right after installing" });

async function openClean(page: Page, button = "Install and turn on") {
  await fakeInstall(page);
  await page.goto(checkPath(CLEAN_LINK));
  await bar(page).getByRole("button", { name: button }).click();
  await expect(outcome(page).first()).toBeVisible();
}

test("the footer says where it installs, from the core's defaults, and Change opens the dialog", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(CLEAN_LINK));

  await expect(bar(page)).toContainText("Installs for Claude Code, Codex and OpenCode, everywhere.");
  await bar(page).getByRole("button", { name: "Change where it installs" }).click();

  await expect(dialog(page)).toBeVisible();
  await expect(dialog(page).getByRole("heading", { name: "Install web-design-guidelines" })).toBeVisible();
});

test("the dialog asks Where, then which AI tools, then Turn on, then says what will happen, with the defaults", async ({ page }) => {
  await openClean(page);

  const headings = dialog(page).locator(".install-h");
  await expect(headings).toHaveText(["Where", "Which AI tools get it", "Turn on right after installing", "What will happen"]);
  await expect(dialog(page).getByRole("combobox", { name: "Where" })).toHaveValue("everywhere");
  for (const name of ["Claude Code", "Codex", "OpenCode"]) await expect(tool(page, name)).toBeChecked();
  await expect(turnOn(page)).toHaveAttribute("aria-checked", "true");
  await expect(outcome(page)).toHaveText(["Every project gets it, in all 3 AI tools.", "It starts turned on."]);
  await expect(dialog(page)).toContainText("Installing only copies these files and writes settings. Nothing in it runs until your AI tool loads it.");
  await expect(dialog(page).getByRole("button", { name: "Install and turn on" })).toBeEnabled();
  // The footer planned the defaults first; the dialog asks for them with Turn on.
  const asked = (await callsTo(page, "plan_install")).map((c) => c.args);
  expect(asked).toContainEqual({ checkId: "check-1", choices: { skill: null, plugin: null, mcpServer: null, project: null, harnesses: null, turnOn: true, riskAcknowledged: false } });
});

test("unticking a native AI tool says iskillo turns it off there", async ({ page }) => {
  await openClean(page);

  await tool(page, "OpenCode").uncheck();

  await expect(outcome(page)).toHaveText([
    "Every project gets it, in Claude Code and Codex.",
    "It starts turned on.",
    "OpenCode won't use it: iskillo turns it off there, because it reads your library.",
  ]);
  await expect(dialog(page)).toContainText("OpenCode reads your library, so iskillo turns it off there for you.");
});

test("in a project, Claude Code is Just me, and Codex and OpenCode start unticked with the reason", async ({ page }) => {
  await openClean(page);

  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });

  await expect(outcome(page)).toHaveText([
    "Only acme-web gets it, in Claude Code.",
    "It starts turned on.",
    "Codex and OpenCode won't use it: iskillo turns it off there, because they read your library.",
    "Nothing is shared with your team.",
  ]);
  await expect(tool(page, "Claude Code")).toBeChecked();
  await expect(dialog(page).getByRole("radio", { name: "Just me" })).toBeChecked();
  await expect(tool(page, "Codex")).not.toBeChecked();
  await expect(tool(page, "Codex")).toHaveAccessibleDescription(/Codex has one setting for this skill, used everywhere, so it can't keep it to acme-web/);
  await expect(tool(page, "OpenCode")).not.toBeChecked();
  await expect(tool(page, "OpenCode")).toHaveAccessibleDescription(/OpenCode can't keep a project setting just for you/);
});

test("ticking OpenCode in a project shares its setting via git, shown in the outcome and the review table", async ({ page }) => {
  await openClean(page);
  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });
  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code.");

  await tool(page, "OpenCode").check();

  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code and OpenCode.");
  await expect(outcome(page).last()).toHaveText("1 setting is shared with your team via git.");
  await dialog(page).getByText(/Show steps and files/).click();
  const row = dialog(page).getByRole("row", { name: /acme-web\/opencode\.json/ });
  await expect(row).toContainText("Turn it on for acme-web");
  await expect(row).toContainText("~/code/acme-web/opencode.json");
  await expect(row).toContainText("Shared via git");
  const last = (await callsTo(page, "plan_install")).at(-1)!;
  expect(last.args.choices).toMatchObject({ project: PROJECT, harnesses: [{ harness: "claude", sharing: "justMe" }, { harness: "opencode", sharing: "sharedViaGit" }] });
});

test("ticking Codex in a project says it gets it everywhere", async ({ page }) => {
  await openClean(page);
  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });
  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code.");

  await tool(page, "Codex").check();

  await expect(outcome(page).nth(1)).toHaveText("Codex gets it everywhere: it has one setting for this skill, used everywhere.");
});

test("Shared via git for Claude Code warns that teammates get it", async ({ page }) => {
  await openClean(page);
  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });
  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code.");

  await dialog(page).getByRole("radio", { name: "Shared via git" }).check();

  await expect(dialog(page)).toContainText("Teammates get this setting when they pull the project.");
  await expect(outcome(page).last()).toHaveText("1 setting is shared with your team via git.");
});

test("Show steps and files lists each AI tool's change, file and who gets it, from the core's plan", async ({ page }) => {
  await openClean(page);

  await dialog(page).getByText("Show steps and files (3 files). Each one is backed up first, and you can undo.").click();

  const rows = dialog(page).locator(".install-review tbody tr");
  await expect(rows).toHaveCount(5);
  await expect(rows.nth(0)).toHaveText(/Library\s*Add web-design-guidelines to your library\s*~\/\.agents\/skills\/web-design-guidelines\s*Just me/);
  await expect(rows.nth(1)).toHaveText(/Library\s*Record where it came from\s*~\/\.agents\/\.skill-lock\.json/);
  await expect(rows.nth(2)).toHaveText(/Claude Code\s*Link it in from your library\s*~\/\.claude\/skills\/web-design-guidelines/);
  await expect(rows.nth(3)).toHaveText(/Codex\s*Uses it from your library\s*No file changes/);
  await expect(rows.nth(4)).toHaveText(/OpenCode\s*Uses it from your library\s*No file changes/);
});

test("a high-risk skill starts off; turning it on needs the one risk confirmation", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(RISKY_SKILL_LINK));
  await bar(page).getByRole("button", { name: "Install, keep it off" }).click();
  await expect(outcome(page).first()).toBeVisible();

  await expect(turnOn(page)).toBeDisabled();
  await expect(turnOn(page)).toHaveAttribute("aria-checked", "false");
  await expect(outcome(page).nth(1)).toHaveText("It stays off until you turn it on.");
  await expect(dialog(page).getByRole("button", { name: "Install, keep it off" })).toBeEnabled();

  await dialog(page).getByRole("checkbox", { name: /I understand the risk/ }).check();
  await expect(turnOn(page)).toBeEnabled();
  await turnOn(page).click();

  await expect(outcome(page).nth(1)).toHaveText("It starts turned on.");
  const install = dialog(page).getByRole("button", { name: "Install and turn on" });
  await expect(install).toHaveClass(/btn-danger/);
  expect((await callsTo(page, "plan_install")).at(-1)!.args.choices).toMatchObject({ turnOn: true, riskAcknowledged: true });
});

test("installing goes to My setup with the new skill highlighted, and the toast's Undo removes it", async ({ page }) => {
  await openClean(page);

  await dialog(page).getByRole("button", { name: "Install and turn on" }).click();

  await expect(page).toHaveURL(/#\/setup\?highlight=npx-skills%3Abrightline-labs%2Fagent-skills%2Fweb-design-guidelines/);
  const row = page.locator(".setup-row.is-new");
  await expect(row).toContainText("web-design-guidelines");
  await expect(row).toContainText("Just installed");
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Installed web-design-guidelines.");
  const [sent] = await callsTo(page, "install");
  expect(sent.args).toMatchObject({ checkId: "check-1", plan: { itemId: "npx-skills:brightline-labs/agent-skills/web-design-guidelines" } });

  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: web-design-guidelines is uninstalled");
  await expect(page.locator(".setup-row", { hasText: "web-design-guidelines" })).toHaveCount(0);
});

test("unticking the last AI tool unticks it and asks to pick one, and ticking it again recovers", async ({ page }) => {
  await openClean(page);
  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });
  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code.");

  await tool(page, "Claude Code").click();

  await expect(dialog(page).getByRole("alert")).toContainText("Pick at least one AI tool.");
  await expect(tool(page, "Claude Code")).not.toBeChecked();
  await expect(dialog(page).getByRole("button", { name: "Install and turn on" })).toBeDisabled();

  await tool(page, "Claude Code").click();

  await expect(outcome(page).first()).toHaveText("Only acme-web gets it, in Claude Code.");
  await expect(dialog(page).getByRole("button", { name: "Install and turn on" })).toBeEnabled();
});

test("a file that changed outside iskillo refuses the install, and the reason stays while the plan is shown again", async ({ page }) => {
  await fakeInstall(page, { installFailure: { kind: "changed-outside", harness: "codex", file: "~/.codex/config.toml" } });
  await page.goto(checkPath(CLEAN_LINK));
  await bar(page).getByRole("button", { name: "Install and turn on" }).click();
  await expect(outcome(page).first()).toBeVisible();
  const planned = (await callsTo(page, "plan_install")).length;

  await dialog(page).getByRole("button", { name: "Install and turn on" }).click();

  await expect.poll(async () => (await callsTo(page, "plan_install")).length).toBe(planned + 1);
  await expect(dialog(page).getByRole("alert")).toContainText("Codex changed outside iskillo, so nothing was installed.");
  await expect(outcome(page).first()).toHaveText("Every project gets it, in all 3 AI tools.");
  await expect(dialog(page).getByRole("button", { name: "Install and turn on" })).toBeEnabled();
});

test("two skills with one name are told apart by their path, and each can be picked", async ({ page }) => {
  const skills = ["a/twin/SKILL.md", "b/twin/SKILL.md"].map((path) => ({ name: "twin", description: null, path }));
  await fakeInstall(page, { skills });
  await page.goto(checkPath(CLEAN_LINK));
  await bar(page).getByRole("button", { name: "Install and turn on" }).click();
  await expect(dialog(page).getByRole("alert")).toContainText("Pick which skill to install.");
  const which = dialog(page).getByRole("combobox", { name: "Which skill" });

  await which.selectOption({ label: "twin (b/twin/SKILL.md)" });

  await expect(outcome(page).first()).toBeVisible();
  await expect(which).toHaveValue("b/twin/SKILL.md");
  expect((await callsTo(page, "plan_install")).at(-1)!.args.choices).toMatchObject({ skill: "b/twin/SKILL.md" });
});

for (const { failure, words, checkAgain } of [
  { failure: { kind: "nested-skills", skill: "bundle", nested: ["skills/hidden/SKILL.md"] }, words: "bundle's folder also holds other skills (skills/hidden/SKILL.md). Codex would load those even while bundle is off, so iskillo can't install it yet.", checkAgain: false },
  { failure: { kind: "copy-changed" }, words: "The files changed since they were checked, so iskillo can't install them. Check the link again.", checkAgain: true },
  { failure: { kind: "same-file-everywhere", harness: "claude", file: "~/.claude/settings.json" }, words: "This project's settings file is also the one used everywhere (~/.claude/settings.json), so Claude Code can't keep the skill to this project that way.", checkAgain: false },
]) {
  test(`${failure.kind} says why it can't be installed`, async ({ page }) => {
    await fakeInstall(page, { planFailure: failure });
    await page.goto(checkPath(CLEAN_LINK));
    await bar(page).getByRole("button", { name: "Install and turn on" }).click();

    await expect(dialog(page).getByRole("alert")).toContainText(words);
    await expect(dialog(page).getByRole("button", { name: "Check again" })).toHaveCount(checkAgain ? 1 : 0);
    await expect(dialog(page).getByRole("button", { name: "Install and turn on" })).toBeDisabled();
  });
}

test("an install that didn't finish says so in Activity and can be undone", async ({ page }) => {
  const step = { harness: null, change: { kind: "addToLibrary", item: "habit-tracker" }, file: { path: "/home/you/.agents/skills/habit-tracker", shown: "~/.agents/skills/habit-tracker" }, sharing: null };
  await fakeInstall(page, { activity: [{ id: 1, at: "2026-11-25T12:00:00Z", summary: "", steps: [step], files: [], folders: [], unfinished: true, undoneAt: null, itemId: "x" }] });
  await page.goto("/#/activity");

  const row = page.locator(".activity-entry");
  await expect(row).toContainText("Started installing habit-tracker, but iskillo stopped before it finished. Undo puts everything back.");
  await row.getByRole("button", { name: /Undo/ }).click();

  await expect(row).toContainText("Undone at");
});

test("a check that is no longer kept asks to check again", async ({ page }) => {
  await fakeInstall(page, { planFailure: { kind: "unknown-check" } });
  await page.goto(checkPath(CLEAN_LINK));
  await bar(page).getByRole("button", { name: "Install and turn on" }).click();

  await expect(dialog(page).getByRole("alert")).toContainText("This check has expired");
  await expect(dialog(page).getByRole("button", { name: "Check again" })).toBeVisible();
  await expect(dialog(page).getByRole("button", { name: "Install and turn on" })).toBeDisabled();
});

test("a plugin installs for the AI tools that can load it, exactly as checked, and OpenCode says why it's left out", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(RISKY_LINK));
  await bar(page).getByRole("button", { name: "Install, keep it off" }).click();
  await expect(outcome(page).first()).toBeVisible();

  await expect(dialog(page).getByRole("heading", { name: "Install deploy-helper" })).toBeVisible();
  await expect(dialog(page).locator(".install-lede")).toContainText("Plugin from github.com/quickship--invalid/deploy-helper, exactly as checked, at commit");
  await expect(tool(page, "Claude Code")).toBeChecked();
  await expect(tool(page, "Codex")).toBeChecked();
  await expect(tool(page, "OpenCode")).not.toBeChecked();
  await expect(dialog(page)).toContainText("OpenCode can't load this.");
  await expect(outcome(page)).toHaveText(["Every project gets it, in Claude Code and Codex.", "It stays off until you turn it on."]);
  await dialog(page).getByText(/Show steps and files/).click();
  await expect(dialog(page).locator(".install-review")).toContainText("Copy deploy-helper in, exactly as checked");
  await expect(dialog(page).locator(".install-review")).toContainText("~/.claude/iskillo-marketplace/deploy-helper");
  await expect(turnOn(page)).toBeDisabled();

  await dialog(page).getByRole("button", { name: "Install, keep it off" }).click();

  await expect(page).toHaveURL(/#\/setup\?highlight=claude%3Adeploy-helper%40iskillo&tab=plugins/);
  await expect(page.locator(".toast")).toContainText("Installed deploy-helper.");
  const [sent] = await callsTo(page, "install");
  expect(sent.args).toMatchObject({ plan: { kind: "plugin", itemId: "claude:deploy-helper@iskillo" } });
});

test("an MCP server installs its exact version and says it needs setup, never asking for the secret", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(MCP_LINK));
  await bar(page).getByRole("button", { name: "Install and turn on" }).click();
  await expect(outcome(page).first()).toBeVisible();

  await expect(dialog(page).getByRole("heading", { name: "Install forecast" })).toBeVisible();
  await expect(dialog(page).locator(".install-lede")).toContainText("MCP server from github.com/brightline-labs/forecast-mcp, version 1.4.2 of its package. The safety check read this repository at commit");
  await expect(dialog(page).locator(".install-lede")).toContainText("That download and the packages it needs weren't checked");
  await expect(outcome(page)).toHaveText([
    "Every project gets it, in all 3 AI tools.",
    "It starts turned on.",
    "Needs setup: set FORECAST_API_KEY in your environment, then restart Claude Code, Codex and OpenCode. iskillo writes only a reference to it, never the value.",
  ]);
  await expect(dialog(page).getByRole("textbox")).toHaveCount(0);

  await turnOn(page).click();

  await expect(tool(page, "Claude Code")).not.toBeChecked();
  await expect(dialog(page)).toContainText("Claude Code can't keep an MCP server off everywhere, so it only gets it turned on.");
  await expect(outcome(page).first()).toHaveText("Every project gets it, in Codex and OpenCode.");

  await dialog(page).getByRole("button", { name: "Install, keep it off" }).click();

  await expect(page).toHaveURL(/tab=mcp/);
  await expect(page.locator(".toast")).toContainText("Installed forecast.");
});

test("the MCP server's Install dialog is accessible, with no text under 12px", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(MCP_LINK));
  await bar(page).getByRole("button", { name: "Install and turn on" }).click();
  await expect(outcome(page).last()).toContainText("Needs setup");
  await dialog(page).getByText(/Show steps and files/).click();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("the Install dialog is accessible, with no text under 12px, in a project with the review table open", async ({ page }) => {
  await openClean(page);
  await dialog(page).getByRole("combobox", { name: "Where" }).selectOption({ label: "acme-web" });
  await tool(page, "OpenCode").check();
  await expect(outcome(page).last()).toHaveText("1 setting is shared with your team via git.");
  await dialog(page).getByText(/Show steps and files/).click();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("the risk confirmation is accessible", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(RISKY_SKILL_LINK));
  await bar(page).getByRole("button", { name: "Install, keep it off" }).click();
  await expect(outcome(page).first()).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
