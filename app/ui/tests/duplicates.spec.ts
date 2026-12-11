// Fix duplicates (#36): Check my setup's "seen twice" finding for OpenCode
// leads with the outcome, keeps the mechanics behind "Show steps", and says
// what only the user can do: stop OpenCode reading Claude Code's folder.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { shown } from "./support/inventory";
import { CHECK, DETECTION, INVENTORY_WITH_MCP, TWICE, TWICE_FIXABLE } from "./support/setupCheck";

const dialog = (page: Page) => page.getByRole("dialog");
const STEP = "run opencode service set env OPENCODE_DISABLE_CLAUDE_CODE_SKILLS 1, then opencode service restart. This also hides every project's .claude/skills folder from OpenCode.";

async function openOn(page: Page, finding: unknown) {
  await fakeCore(page, { firstLaunch: true, setupCheck: { ...CHECK, findings: [finding] }, detection: DETECTION, inventory: INVENTORY_WITH_MCP });
  await page.goto("/#/home");
  await dialog(page).getByRole("button", { name: "Show me" }).click();
}

async function expectAccessible(page: Page) {
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
}

test("Fix duplicates leads with the outcome, with the links behind Show steps and the user's own step after", async ({ page }) => {
  await openOn(page, TWICE_FIXABLE);

  await expect(dialog(page)).toHaveAccessibleName("2 skills show up more than once in OpenCode");
  await expect(dialog(page)).toContainText("Under the same folder name it loads only one copy, so nothing is broken.");
  await expect(dialog(page)).toContainText(
    "If you fix it: 2 skills will show up in one folder fewer in OpenCode. 1 skill OpenCode only finds in Claude Code's folder will stay in OpenCode when you stop it reading that folder. Nothing gets turned off.",
  );
  await expect(dialog(page).getByText("Removes the extra links")).toBeHidden();
  await dialog(page).getByText("Show steps").click();
  await expect(dialog(page)).toContainText("Removes the extra links in ~/.config/opencode/skills to chart-maker, release-notes.");
  await expect(dialog(page)).toContainText("Links meeting-notes into ~/.config/opencode/skills under the same names");
  await expect(dialog(page)).toContainText(STEP);
  await expect(dialog(page)).toContainText("Fix duplicates first, or skills OpenCode only finds in Claude Code's folder will disappear from OpenCode.");
  await expect(dialog(page)).toContainText("csv-wrangler is linked into OpenCode's folder under another name too");
  await expect(dialog(page)).toContainText("The extra link to sql-formatter in OpenCode's folder stays: another skills folder links through it");
  await expectAccessible(page);

  await dialog(page).getByRole("button", { name: "Fix duplicates" }).click();

  expect((await callsTo(page, "fix_setup_finding")).map((c) => c.args)).toEqual([{ findingId: TWICE_FIXABLE.id }]);
  await expect(dialog(page).getByText("Fixed duplicates in OpenCode: removed 2 extra links, linked in 1 skill.")).toBeVisible();
  await dialog(page).getByRole("button", { name: "Undo" }).click();
  await expect(dialog(page)).toContainText("Undone: OpenCode's skills folder is as it was.");
});

test("the steps name OpenCode's own folder where XDG_CONFIG_HOME moved it", async ({ page }) => {
  await openOn(page, { ...TWICE_FIXABLE, kind: { ...TWICE_FIXABLE.kind, ownFolder: shown("dotfiles/config/opencode/skills") } });

  await dialog(page).getByText("Show steps").click();
  await expect(dialog(page)).toContainText("Removes the extra links in ~/dotfiles/config/opencode/skills to chart-maker, release-notes.");
  await expect(dialog(page)).toContainText("Links meeting-notes into ~/dotfiles/config/opencode/skills under the same names");
  await expect(dialog(page)).not.toContainText("~/.config/opencode/skills");
});

test("with nothing iskillo can fix, the finding says what the user can do and offers no button", async ({ page }) => {
  await openOn(page, TWICE);

  await expect(dialog(page)).toHaveAccessibleName("6 skills show up more than once in OpenCode");
  await expect(dialog(page)).toContainText(`What you can do: To have OpenCode find each skill once, stop it reading Claude Code's skills folder yourself: ${STEP}`);
  await expect(dialog(page).getByRole("button", { name: "Fix duplicates" })).toHaveCount(0);
  await expectAccessible(page);
});
