// Uninstall with impact preview (#33): from an item's page, "Uninstall…"
// opens "Uninstall <skill> from everywhere?" with "Keep it" focused, listing
// every AI tool and file the core's plan touches (fixtures/uninstall-plans.json,
// what plan_uninstall returns for the machine fixture, kept honest by
// app/src-tauri/tests/ui_uninstall_fixtures.rs) and the backup note.
// Uninstalling sends that plan back, goes to My setup and offers Undo.
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore, type FakeCoreOptions } from "./support/fakeCore";
import { DETAIL_CORE } from "./support/itemDetail";

const SHOTS = process.env.SHOTS_DIR;
const RELEASE_NOTES = "npx-skills:acme-labs/agent-skills/release-notes";
const SQL_FORMATTER = "npx-skills:acme-labs/agent-skills/sql-formatter";
const PLANS = JSON.parse(readFileSync(fileURLToPath(new URL("./fixtures/uninstall-plans.json", import.meta.url)), "utf8")) as Record<string, unknown>;

async function openUninstall(page: Page, id: string, extra: FakeCoreOptions = {}) {
  await page.setViewportSize({ width: 1280, height: 900 });
  await fakeCore(page, { ...DETAIL_CORE, uninstallPlans: PLANS, ...extra });
  await page.goto(`/#/item?id=${encodeURIComponent(id)}`);
  await page.getByRole("region", { name: "Remove from everywhere" }).getByRole("button", { name: "Uninstall…" }).click();
}

const dialog = (page: Page) => page.getByRole("dialog");
const impact = (page: Page) => dialog(page).getByRole("list", { name: /What changes/ });

test("the preview names every AI tool and file, with the backup note, and Keep it has focus", async ({ page }) => {
  await openUninstall(page, RELEASE_NOTES);

  await expect(dialog(page)).toHaveAccessibleName("Uninstall release-notes from everywhere?");
  await expect(dialog(page).getByRole("button", { name: "Keep it" })).toBeFocused();
  const rows = impact(page).getByRole("listitem");
  await expect(rows).toHaveCount(6);
  await expect(rows.nth(0)).toContainText("Remove release-notes from your library");
  await expect(rows.nth(0)).toContainText("~/.agents/skills/release-notes");
  await expect(rows.nth(1)).toContainText("~/.agents/.skill-lock.json");
  await expect(impact(page)).toContainText("Remove the link in Claude Code");
  await expect(impact(page)).toContainText("~/.claude/skills/release-notes");
  await expect(impact(page)).toContainText("Clear its on/off setting for acme-web in Claude Code (just me)");
  await expect(impact(page)).toContainText("~/code/acme-web/.claude/settings.local.json");
  await expect(impact(page)).toContainText("Codex stops seeing it");
  await expect(impact(page)).toContainText("OpenCode stops seeing it");
  await expect(dialog(page)).toContainText("Every file is backed up first, and the skill's folder is kept, so you can undo this in Activity.");
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/33-uninstall-preview.png` });
  expect(await callsTo(page, "uninstall")).toEqual([]);
});

test("a setting the team shares via git is named as staying", async ({ page }) => {
  await openUninstall(page, SQL_FORMATTER);

  const stays = impact(page).locator("li.is-stays");
  await expect(stays).toHaveCount(1);
  await expect(stays).toContainText("Stays: its setting for acme-web in Claude Code, which your team shares via git and may still use.");
  await expect(stays).toContainText("~/code/acme-web/.claude/settings.json");
  await expectNoAxeViolations(page);
});

test("Keep it closes the dialog and changes nothing", async ({ page }) => {
  await openUninstall(page, RELEASE_NOTES);

  await dialog(page).getByRole("button", { name: "Keep it" }).click();

  await expect(dialog(page)).toHaveCount(0);
  expect(await callsTo(page, "uninstall")).toEqual([]);
  await expect(page.getByRole("region", { name: "Remove from everywhere" }).getByRole("button", { name: "Uninstall…" })).toBeFocused();
});

test("uninstalling sends the shown plan, goes to My setup, and the toast's Undo puts it back", async ({ page }) => {
  await openUninstall(page, RELEASE_NOTES);
  await expect(impact(page)).toBeVisible();

  await dialog(page).getByRole("button", { name: "Uninstall from everywhere" }).click();

  await expect(page).toHaveURL(/#\/setup$/);
  const [sent] = await callsTo(page, "uninstall");
  // Only the preview's number goes back: the app kept the plan itself (#79).
  expect(sent.args).toEqual({ shown: (PLANS[RELEASE_NOTES] as { shown: number }).shown });
  const toast = page.locator(".toast");
  await expect(toast).toContainText("Uninstalled release-notes from your library and every AI tool.");
  await expect(page.getByRole("link", { name: "release-notes" })).toHaveCount(0);

  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: release-notes is back in your library");
  await expect(page.getByRole("link", { name: "release-notes" })).toBeVisible();
});

test("a file changed since the preview changes nothing, says so and shows the preview again", async ({ page }) => {
  await openUninstall(page, RELEASE_NOTES, { refuseUninstall: { kind: "changed-outside", file: "~/.claude/settings.json" } });
  await expect(impact(page)).toBeVisible();
  const planned = (await callsTo(page, "plan_uninstall")).length;

  await dialog(page).getByRole("button", { name: "Uninstall from everywhere" }).click();

  await expect(dialog(page).getByRole("alert")).toContainText("~/.claude/settings.json changed after this was shown, so nothing was uninstalled.");
  await expect(dialog(page).getByRole("button", { name: "Keep it" })).toBeFocused();
  await expect.poll(async () => (await callsTo(page, "plan_uninstall")).length).toBeGreaterThan(planned);
  await expect(impact(page)).toBeVisible();
  await expectNoAxeViolations(page);
});

test("a preview the app no longer keeps changes nothing, says so and shows the preview again", async ({ page }) => {
  await openUninstall(page, RELEASE_NOTES, { refuseUninstall: { kind: "changed-since-shown" } });
  await expect(impact(page)).toBeVisible();
  const planned = (await callsTo(page, "plan_uninstall")).length;

  await dialog(page).getByRole("button", { name: "Uninstall from everywhere" }).click();

  await expect(dialog(page).getByRole("alert")).toContainText("This preview is out of date, so nothing was uninstalled.");
  await expect.poll(async () => (await callsTo(page, "plan_uninstall")).length).toBeGreaterThan(planned);
  await expect(impact(page)).toBeVisible();
});

test("a link to it inside the library is named as going too", async ({ page }) => {
  const plan = structuredClone(PLANS[RELEASE_NOTES]) as { plan: { steps: unknown[] } };
  const alias = { path: "/home/sam/.agents/skills/notes-alias", shown: "~/.agents/skills/notes-alias" };
  plan.plan.steps.splice(2, 0, { harness: null, change: { kind: "unlink", item: "release-notes" }, file: alias, sharing: null });
  await openUninstall(page, RELEASE_NOTES, { uninstallPlans: { [RELEASE_NOTES]: plan } });

  const row = impact(page).getByRole("listitem").nth(2);
  await expect(row).toContainText("Remove this other name for it in your library, a link that would lead nowhere");
  await expect(row).toContainText("~/.agents/skills/notes-alias");
});

test("a folder that holds other skills is refused, naming them", async ({ page }) => {
  await openUninstall(page, RELEASE_NOTES, { refusePlanUninstall: { kind: "nested-skills", item: "release-notes", nested: ["lint", "format"] } });

  await expect(dialog(page).getByRole("alert")).toContainText("release-notes's folder also holds lint and format, which uninstalling it would remove too");
  await expect(dialog(page).getByRole("button", { name: "Uninstall from everywhere" })).toBeDisabled();
  await expectNoAxeViolations(page);
});
