// The Bundles tab in My setup: one card per tool (headroom, RTK, graphify,
// caveman, and the ones heuristics guessed), listing its parts. Skills, MCP
// servers and plugins switch from the card through the same commands as their
// own tabs; programs, hooks and instruction lines are labelled "Managed
// outside iskillo". The list is exactly what list_bundles returns for the
// testkit's machine with these tools installed
// (app/ui/tests/fixtures/bundles-everywhere.json, kept honest by
// app/src-tauri/tests/ui_bundles_fixtures.rs).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";

const BUNDLES = JSON.parse(readFileSync(fileURLToPath(new URL("./fixtures/bundles-everywhere.json", import.meta.url)), "utf8"));

const card = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const parts = (page: Page, name: string) => card(page, name).getByRole("list", { name: `Parts of ${name}` }).getByRole("listitem");

async function openBundles(page: Page, bundles = BUNDLES) {
  await fakeCore(page, { bundles });
  await page.goto("/#/setup");
  await page.getByRole("tab", { name: /Bundles/ }).click();
  await expect(page.getByRole("tab", { name: /Bundles/ })).toHaveAttribute("aria-selected", "true");
}

test("the Bundles tab shows one card per tool, with a count", async ({ page }) => {
  await openBundles(page);

  await expect(page.getByRole("tab", { name: /Bundles/ }).locator(".count")).toHaveText("6");
  await expect(page.locator(".bundle h3")).toHaveText(["caveman", "graphify", "headroom", "RTK", "lintel", "tokenwise"]);
  await expect(card(page, "RTK")).toContainText("Recognised from its repository, rtk-ai/rtk");
  await expect(card(page, "tokenwise")).toContainText("Guessed: a plugin that brings its own program and hooks");
});

test("a card lists every part, and labels programs, hooks and instruction lines as managed outside iskillo", async ({ page }) => {
  await openBundles(page);

  const rtk = parts(page, "RTK");
  await expect(rtk).toHaveCount(6);
  await expect(rtk.nth(0)).toContainText("Program");
  await expect(rtk.nth(0)).toContainText("rtk program");
  await expect(rtk.nth(0)).toContainText("Found at ~/.cargo/bin/rtk");
  await expect(rtk.nth(0)).toContainText("Managed outside iskillo");
  await expect(rtk.nth(2)).toContainText("Runs a command on PreToolUse in Claude Code");
  await expect(rtk.nth(2)).toContainText("Managed outside iskillo");
  await expect(rtk.nth(4)).toContainText("@RTK.md line");
  await expect(rtk.nth(4)).toContainText("In ~/.claude/CLAUDE.md");
  await expect(rtk.nth(4)).toContainText("Managed outside iskillo");
  // Hook commands and instruction text never reach the page.
  const text = await page.locator("main").innerText();
  expect(text).not.toContain("rtk hook claude");
  expect(text).not.toContain("headroom init hook ensure");
});

test("a skill on a card switches with set_skill_state, with Undo in the toast", async ({ page }) => {
  await openBundles(page);

  const toggle = card(page, "graphify").getByRole("switch", { name: "graphify in Claude Code" });
  await expect(toggle).toHaveAttribute("aria-checked", "true");
  await toggle.click();

  await expect(toggle).toHaveAttribute("aria-checked", "false");
  await expect(toggle).toBeFocused();
  await expect(page.locator(".toast")).toContainText("graphify");
  const calls = await callsTo(page, "set_skill_state");
  expect(calls.at(-1)?.args).toMatchObject({ itemId: "folder/graphify", harness: "claude", on: false });
});

test("a plugin on a card switches with set_plugin_state; the skill it brings is read only, with why", async ({ page }) => {
  await openBundles(page);
  const headroom = card(page, "headroom");

  await headroom.getByRole("switch", { name: "headroom plugin in Claude Code" }).click();

  await expect(headroom.getByRole("switch", { name: "headroom plugin in Claude Code" })).toHaveAttribute("aria-checked", "false");
  const calls = await callsTo(page, "set_plugin_state");
  expect(calls.at(-1)?.args).toMatchObject({ pluginId: "claude:headroom@headroom-marketplace", harness: "claude", on: false });
  // The headroom skill comes with headroom-skill: on and off with its plugin.
  const skill = parts(page, "headroom").filter({ hasText: /^Skill/ });
  await expect(skill.getByRole("switch")).toHaveAttribute("aria-disabled", "true");
  await expect(skill).toContainText("Comes with a plugin, which turns it on and off");
});

test("Everywhere, Claude Code's switch for an MCP server is read only, with why", async ({ page }) => {
  await openBundles(page);

  const server = parts(page, "headroom").filter({ hasText: /^MCP server/ });
  await expect(server.getByRole("switch", { name: "headroom MCP server in Claude Code" })).toHaveAttribute("aria-disabled", "true");
});

test("two parts of one name on a card get switches named apart, each described by where it is", async ({ page }) => {
  const bundles = structuredClone(BUNDLES);
  const graphify = bundles.bundles.find((b: { id: string }) => b.id === "graphify");
  const skill = graphify.parts.find((p: { kind: string }) => p.kind === "skill");
  const copyOfIt = structuredClone(skill);
  copyOfIt.item.id = "folder/graphify-again";
  copyOfIt.item.folder = { ...copyOfIt.item.folder, shown: "~/.agents/skills/graphify" };
  graphify.parts.splice(graphify.parts.indexOf(skill) + 1, 0, copyOfIt);
  await openBundles(page, bundles);

  const card = page.getByRole("region", { name: "graphify", exact: true });
  const first = card.getByRole("switch", { name: `graphify (${skill.item.folder.shown}) in Claude Code` });
  const second = card.getByRole("switch", { name: "graphify (~/.agents/skills/graphify) in Claude Code" });
  await expect(first).toHaveCount(1);
  await expect(second).toHaveAccessibleDescription("~/.agents/skills/graphify");
});

test("a hook whose event no AI tool documents is listed without one", async ({ page }) => {
  const bundles = structuredClone(BUNDLES);
  const rtk = bundles.bundles.find((b: { id: string }) => b.id === "rtk");
  const hook = rtk.parts.find((p: { kind: string }) => p.kind === "hook");
  hook.event = null;
  await openBundles(page, bundles);

  await expect(parts(page, "RTK").filter({ hasText: /^Hook/ }).first()).toContainText("Runs a command in Claude Code");
});

test("the Bundles tab has no axe violations and no text under 12px", async ({ page }) => {
  await openBundles(page);
  await expect(card(page, "RTK")).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
