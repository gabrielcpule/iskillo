// A Just-me change in a project whose settings.local.json git tracks (so it
// would reach the team) is refused by the core. The UI says why in plain
// words and offers to save the change Shared via git instead.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { ACME, ACME_INVENTORY, PROJECTS } from "./support/projects";

const REFUSAL = { kind: "shared-through-git", file: "~/code/acme-web/.claude/settings.local.json" };
const MESSAGE = "This project's settings.local.json is shared through git, so it can't hold a Just-me setting.";

async function turnOffInAcme(page: Page) {
  await fakeCore(page, { projects: PROJECTS, projectInventories: { [ACME]: ACME_INVENTORY }, refuseJustMeTurn: REFUSAL });
  await page.goto("/#/setup");
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();
  await page.getByRole("switch", { name: "csv-wrangler in Claude Code, from Everywhere" }).click();
}

test("a Just-me change to a settings file git tracks is refused plainly, with Shared via git offered", async ({ page }) => {
  await turnOffInAcme(page);

  const alert = page.getByRole("alert");
  await expect(alert).toContainText(MESSAGE);
  await expect(page.getByRole("switch", { name: "csv-wrangler in Claude Code, from Everywhere" })).toHaveAttribute("aria-checked", "true");

  await alert.getByRole("button", { name: "Save shared via git instead" }).click();

  const csv = page.getByRole("switch", { name: "csv-wrangler in Claude Code", exact: true });
  await expect(csv).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("row", { name: /csv-wrangler/ })).toContainText("Shared via git");
  await expect(page.locator(".toast")).toContainText("Shared via git: teammates get it once the project's files are committed.");
  await expect(page.getByRole("alert")).toHaveCount(0);
  expect(await callsTo(page, "set_skill_state")).toEqual([
    { cmd: "set_skill_state", args: { itemId: "orchestra/csv-wrangler", harness: "claude", on: false, project: ACME } },
    { cmd: "set_skill_state", args: { itemId: "orchestra/csv-wrangler", harness: "claude", on: false, project: ACME, sharing: "sharedViaGit" } },
  ]);
});

test("the shared-through-git refusal has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await turnOffInAcme(page);
  await expect(page.getByRole("alert")).toContainText(MESSAGE);

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});
