// An install that would change a skill it doesn't install is refused: the
// dialog names the skill in the way and the AI tool, and lets the user leave
// that AI tool out or cancel. And an item's page opened from a project shows
// Everywhere's own states.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { CLEAN_LINK } from "./support/fakeBridge";
import { fakeCore } from "./support/fakeCore";
import { callsTo, checkPath, fakeInstall } from "./support/fakeInstall";
import { DETAIL_CORE } from "./support/itemDetail";
import { ACME } from "./support/projects";

const target = (harness: string) => ({ harness, ticked: true, sharing: null, sharingChoices: [], readsLibrary: harness !== "claude", notes: [] });
const FAILURE = {
  kind: "would-change-others",
  skill: "web-design-guidelines",
  conflicts: [{ harness: "opencode", skills: ["My guidelines"], on: true, project: null }],
  targets: ["claude", "codex", "opencode"].map(target),
};
const MESSAGE = "Installing web-design-guidelines would also turn on My guidelines in OpenCode, which knows them by the same name. Nothing was installed. Untick that AI tool, or rename one of the skills first.";

const dialog = (page: Page) => page.getByRole("dialog");
const tool = (page: Page, name: string) => dialog(page).getByRole("checkbox", { name });
const installButton = (page: Page) => dialog(page).getByRole("button", { name: "Install and turn on" });

async function openDialog(page: Page, failure: Record<string, unknown> = FAILURE) {
  await fakeInstall(page, { inTheWay: { harness: "opencode", failure } });
  await page.goto(checkPath(CLEAN_LINK));
  await page.getByRole("region", { name: "Install decision" }).getByRole("button", { name: "Install and turn on" }).click();
}

test("the dialog names the skill in the way and the AI tool, with every AI tool to choose from", async ({ page }) => {
  await openDialog(page);

  await expect(dialog(page).getByRole("alert")).toHaveText(MESSAGE);
  await expect(installButton(page)).toBeDisabled();
  for (const name of ["Claude Code", "Codex", "OpenCode"]) await expect(tool(page, name)).toBeChecked();
  expect(await callsTo(page, "install")).toEqual([]);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("a Claude Code value already under the new folder's name is said plainly, with Claude Code to untick", async ({ page }) => {
  await openDialog(page, { kind: "claude-code-lists-the-name", name: "web-design-guidelines", listing: "nameOnly", file: "~/.claude/settings.json" });

  await expect(dialog(page).getByRole("alert")).toHaveText(
    "Claude Code's settings already list a skill called web-design-guidelines as “name only” (~/.claude/settings.json), a setting iskillo leaves as it is. Nothing was installed. Remove that entry with /skills in Claude Code, or untick Claude Code.",
  );
  await expect(installButton(page)).toBeDisabled();
  await expectNoAxeViolations(page);
});

test("unticking that AI tool plans the rest, with focus where it was", async ({ page }) => {
  await openDialog(page);

  await tool(page, "OpenCode").focus();
  await page.keyboard.press("Space");

  await expect(dialog(page).getByRole("alert")).toHaveCount(0);
  await expect(dialog(page).locator(".install-outcome li").first()).toHaveText("Every project gets it, in Claude Code and Codex.");
  await expect(tool(page, "OpenCode")).not.toBeChecked();
  await expect(tool(page, "OpenCode")).toBeFocused();
  await expect(installButton(page)).toBeEnabled();

  // Ticking it again says it again.
  await page.keyboard.press("Space");
  await expect(dialog(page).getByRole("alert")).toHaveText(MESSAGE);
  await expect(tool(page, "OpenCode")).toBeFocused();
});

test("Cancel closes it and gives focus back", async ({ page }) => {
  await openDialog(page);
  await expect(dialog(page).getByRole("alert")).toBeVisible();

  await dialog(page).getByRole("button", { name: "Cancel" }).click();

  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Install decision" }).getByRole("button", { name: "Install and turn on" })).toBeFocused();
});

test("several skills in several places are all named", async ({ page }) => {
  await openDialog(page, {
    ...FAILURE,
    conflicts: [
      { harness: "claude", skills: ["one", "two"], on: true, project: null },
      { harness: "opencode", skills: ["three"], on: false, project: "acme-web" },
    ],
  });

  await expect(dialog(page).getByRole("alert")).toHaveText(
    "Installing web-design-guidelines would also turn on one and two in Claude Code and turn off three in OpenCode in acme-web, which know them by the same name. Nothing was installed. Choose differently, or rename one of the skills first.",
  );
});

test("an AI tool whose leaving out wouldn't help isn't offered as the way out", async ({ page }) => {
  await openDialog(page, { ...FAILURE, targets: FAILURE.targets.map((t) => (t.harness === "opencode" ? { ...t, ticked: false } : t)) });

  await expect(dialog(page).getByRole("alert")).toContainText("Nothing was installed. Choose differently, or rename one of the skills first.");
});

// --- An item's page opened from a project ------------------------------------

const RELEASE_NOTES = "npx-skills:acme-labs/agent-skills/release-notes";

test("an item's page opened from a project shows Everywhere's own states, and a dash where only the project has it", async ({ page }) => {
  const acme = DETAIL_CORE.projectInventories![ACME] as { skills: { items: { id: string; harnesses: unknown[] }[] }[] };
  const onlyThere = { ...structuredClone(acme.skills.flatMap((g) => g.items).find((i) => i.id === RELEASE_NOTES)!), id: "plugin:release-bot@acme-tools/cut-release", name: "cut-release" };
  const inventory = { ...acme, skills: [...acme.skills, { id: "plugin:release-bot@acme-tools", source: { kind: "plugin", plugin: "release-bot", marketplace: "acme-tools" }, place: null, items: [onlyThere], counts: [] }] };
  const facts = (DETAIL_CORE.itemFacts as Record<string, object>)[RELEASE_NOTES];
  await fakeCore(page, {
    ...DETAIL_CORE,
    projectInventories: { ...DETAIL_CORE.projectInventories, [ACME]: inventory },
    itemFacts: { ...DETAIL_CORE.itemFacts, [onlyThere.id]: { ...facts, source: { kind: "plugin", plugin: "release-bot", marketplace: "acme-tools" } } },
  });
  const row = (name: RegExp) => page.getByRole("grid").getByRole("row").filter({ has: page.getByRole("rowheader", { name }) });

  await page.goto(`/#/item?id=${encodeURIComponent(RELEASE_NOTES)}&project=${encodeURIComponent(ACME)}`);
  await expect(row(/^Everywhere/).getByRole("switch").first()).toHaveAttribute("aria-checked", "true");
  await expect(row(/^acme-web/).getByRole("switch").first()).toHaveAttribute("aria-checked", "false");

  await page.goto(`/#/item?id=${encodeURIComponent(onlyThere.id)}&project=${encodeURIComponent(ACME)}`);
  await expect(page.getByRole("heading", { level: 1, name: "cut-release" })).toBeVisible();
  await expect(row(/^Everywhere/).getByRole("switch")).toHaveCount(0);
  await expect(row(/^Everywhere/).getByRole("img").first()).toBeVisible();
  await expect(row(/^acme-web/).getByRole("switch").first()).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
