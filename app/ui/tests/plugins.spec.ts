// The Plugins tab in My setup: each AI tool's plugins grouped by marketplace,
// one switch in the plugin's own tool column, what each brings, and hooks
// flagged as running commands (managed outside iskillo). Lists are shaped
// like the core's (./support/plugins.ts); switches go through the faked
// set_plugin_state.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { ACME_PLUGINS, PLUGINS } from "./support/plugins";
import { ACME, ACME_INVENTORY, PROJECTS } from "./support/projects";

const pluginSwitch = (page: Page, name: string, tool: string) => page.getByRole("switch", { name: new RegExp(`^${name} in ${tool}`) });
const row = (page: Page, name: string) => page.locator("tr.setup-row", { has: page.locator(".setup-name", { hasText: new RegExp(`^${name}$`) }) });

async function openPlugins(page: Page) {
  await page.goto("/#/setup");
  await page.getByRole("tab", { name: /Plugins/ }).click();
}

test("the Plugins tab lists each AI tool's plugins by marketplace with version and contents", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);

  await expect(page.getByRole("tab", { name: /Plugins/ })).toContainText("7");
  await expect(page.getByRole("columnheader")).toHaveText(["Name", "Claude Code", "Codex", "OpenCode", "Notes"]);
  await expect(pluginSwitch(page, "commit-helper", "Claude Code")).toHaveAttribute("aria-checked", "true");
  await expect(pluginSwitch(page, "pdf-kit", "Claude Code")).toHaveAttribute("aria-checked", "false");
  await expect(row(page, "commit-helper")).toContainText("v1.2.0 · 1 skill, 2 commands, 1 agent, 1 hook");
  await expect(row(page, "eng-kit")).toContainText("2 skills");
  await expect(row(page, "pdf-kit")).toContainText("1 MCP server");
  await expect(row(page, "opencode-wakatime")).toContainText("Code that runs inside OpenCode");
  // A Claude Code plugin has no switch in Codex or OpenCode: a dash, with why.
  const codexCell = row(page, "commit-helper").locator("td.setup-c-h").nth(1);
  await expect(codexCell.locator(".sr-only")).toHaveText("A Claude Code plugin; Codex doesn't load it");
  await expect(page.getByRole("rowheader", { name: /acme-tools/ }).first().locator("xpath=ancestor::tr")).toContainText("2 of 3 on");
});

test("hooks are flagged as running commands and managed outside iskillo", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);

  await expect(page.getByText("Some plugins run commands (hooks) when they're on. iskillo shows hooks but doesn't manage them yet.")).toBeVisible();
  await expect(row(page, "commit-helper").locator("td.setup-c-note")).toHaveText("Runs commands on PreToolUse · managed outside iskillo");
  await expect(row(page, "lint-pack").locator("td.setup-c-note")).toHaveText("Runs commands on SessionStart · managed outside iskillo");
});

test("a plugin from a ChatGPT account is shown read only, with the reason", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);

  const remote = pluginSwitch(page, "visualize", "Codex");
  await expect(remote).toHaveAttribute("aria-disabled", "true");
  await expect(row(page, "visualize").locator("td.setup-c-note")).toContainText("Managed elsewhere: your ChatGPT account turns it on and off");
});

test("an OpenCode plugin whose id can't be read is shown read only, with the reason", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);

  await expect(pluginSwitch(page, "acme.notify", "OpenCode")).not.toHaveAttribute("aria-disabled");
  const wakatime = pluginSwitch(page, "opencode-wakatime", "OpenCode");
  await expect(wakatime).toHaveAttribute("aria-disabled", "true");
  await wakatime.focus();
  await page.keyboard.press("Enter");
  expect(await callsTo(page, "set_plugin_state")).toEqual([]);
  await expect(row(page, "opencode-wakatime").locator("td.setup-c-note")).toContainText("No switch: OpenCode turns plugins off by an id set in their code");
  // It isn't managed elsewhere: nothing else switches it either.
  await expect(page.getByRole("rowheader", { name: /npm packages/ }).locator("xpath=ancestor::tr")).not.toContainText("Managed elsewhere");
});

test("a plugin whose state can't be told says so instead of showing a switch", async ({ page }) => {
  const plugins = structuredClone(PLUGINS);
  const wakatime = plugins.groups.flatMap((g) => g.plugins).find((p) => p.name === "opencode-wakatime")!;
  wakatime.stateUnknown = true;
  await fakeCore(page, { plugins });
  await openPlugins(page);

  await expect(pluginSwitch(page, "opencode-wakatime", "OpenCode")).toHaveCount(0);
  await expect(row(page, "opencode-wakatime")).toContainText("Whether opencode-wakatime is on in OpenCode isn't known");
  await expect(row(page, "opencode-wakatime").locator("td.setup-c-note")).toContainText("An OpenCode setting may or may not turn this one off");
  await expectNoAxeViolations(page);
});

test("plugins the organization decides, or turned off altogether, are read only with the reason", async ({ page }) => {
  const plugins = structuredClone(PLUGINS);
  const all = plugins.groups.flatMap((g) => g.plugins);
  all.find((p) => p.name === "pdf-kit")!.noSwitch = "organization";
  all.find((p) => p.name === "lint-pack")!.noSwitch = "codexPluginsOff";
  all.find((p) => p.name === "acme.notify")!.noSwitch = "openCodeOffElsewhere";
  await fakeCore(page, { plugins });
  await openPlugins(page);

  for (const [name, tool, why] of [
    ["pdf-kit", "Claude Code", "your organization's settings decide this"],
    ["lint-pack", "Codex", "plugins are turned off altogether in Codex's settings"],
    ["acme.notify", "OpenCode", "another OpenCode setting turns it off"],
  ] as const) {
    await expect(pluginSwitch(page, name, tool)).toHaveAttribute("aria-disabled", "true");
    await expect(row(page, name).locator("td.setup-c-note")).toContainText(why);
  }
});

test("the tab's plugin count shows on the other tabs and follows the place picked", async ({ page }) => {
  const fewer = { ...ACME_PLUGINS, groups: ACME_PLUGINS.groups.slice(0, 1) };
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, plugins: PLUGINS, projectPlugins: { [ACME]: fewer } });
  await page.goto("/#/setup");

  await expect(page.getByRole("tab", { name: /Skills/ })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("tab", { name: /Plugins/ })).toContainText("7");
  await page.getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("tab", { name: /Plugins/ })).toContainText("3");
});

test("a plugin switch turns it off with its tool's own switch, says when it takes effect, and Undo puts it back", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);

  await pluginSwitch(page, "commit-helper", "Claude Code").click();

  await expect(pluginSwitch(page, "commit-helper", "Claude Code")).toHaveAttribute("aria-checked", "false");
  await expect(pluginSwitch(page, "commit-helper", "Claude Code")).toBeFocused();
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Turned off commit-helper in Claude Code.");
  await expect(toast).toContainText("Takes effect in new Claude Code sessions, or after /reload-plugins.");
  expect(await callsTo(page, "set_plugin_state")).toEqual([{ cmd: "set_plugin_state", args: { pluginId: "claude:commit-helper@acme-tools", harness: "claude", on: false } }]);

  await page.getByRole("button", { name: "Undo" }).click();
  await expect(pluginSwitch(page, "commit-helper", "Claude Code")).toHaveAttribute("aria-checked", "true");
});

test("a Codex plugin switch says to restart Codex", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);

  await pluginSwitch(page, "lint-pack", "Codex").click();

  await expect(page.locator(".toast")).toContainText("Restart Codex to pick this up.");
});

test("in a project, a plugin switch saves just for you and is labelled so", async ({ page }) => {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, plugins: PLUGINS, projectPlugins: { [ACME]: ACME_PLUGINS } });
  await page.goto("/#/setup");
  await page.getByRole("button", { name: /^acme-web/ }).click();
  await page.getByRole("tab", { name: /Plugins/ }).click();

  await pluginSwitch(page, "eng-kit", "Claude Code").click();

  await expect(pluginSwitch(page, "eng-kit", "Claude Code")).toHaveAttribute("aria-checked", "false");
  await expect(row(page, "eng-kit")).toContainText("Just me");
  await expect(page.locator(".toast")).toContainText("Just me: teammates don't get it.");
  expect(await callsTo(page, "set_plugin_state")).toEqual([{ cmd: "set_plugin_state", args: { pluginId: "claude:eng-kit@acme-tools", harness: "claude", on: false, project: ACME } }]);
});

test("the Plugins tab has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeCore(page, { plugins: PLUGINS });
  await openPlugins(page);
  await expect(pluginSwitch(page, "commit-helper", "Claude Code")).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
