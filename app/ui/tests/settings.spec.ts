// Settings: which AI tool runs Explain this, the update check switch, and a
// quiet "new version" note. The bridge is faked: nothing is saved to disk
// and nothing reaches the network.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, checkPath, fakeBridge, knownRisky, RISKY_LINK, type AppFake } from "./support/fakeBridge";

async function openSettings(page: Page, app: AppFake = {}) {
  await fakeBridge(page, {}, {}, app);
  await page.goto("/#/settings");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Settings");
}

function saved(settings: { explainHarness: string | null; checkForUpdates: boolean }, problem: unknown = null) {
  return { settings: { value: { settings, problem } } };
}

const explainGroup = (page: Page) => page.getByRole("radiogroup", { name: "AI tool for Explain this" });
const updateSwitch = (page: Page) => page.getByRole("switch", { name: "Check for updates when iskillo opens" });

async function expectAccessible(page: Page) {
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
}

test("with nothing saved, Explain this picks automatically and the update check is on", async ({ page }) => {
  await openSettings(page);

  const group = explainGroup(page);
  await expect(group.getByRole("radio", { name: /Automatic/ })).toBeChecked();
  await expect(group.getByRole("radio", { name: /Automatic/ })).toHaveAccessibleDescription(
    "The first one on this computer: Claude Code, then Codex.",
  );
  await expect(group.getByRole("radio", { name: "Claude Code" })).not.toBeChecked();
  await expect(group.getByRole("radio", { name: "Codex" })).not.toBeChecked();
  await expect(updateSwitch(page)).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("Asks GitHub for the newest version of iskillo and of the skills and plugins you added from GitHub. GitHub sees which ones are asked about. Nothing else about you or your setup is sent, and nothing is updated without you.")).toBeVisible();
});

test("OpenCode is shown but can't be chosen, with the reason", async ({ page }) => {
  await openSettings(page);

  const opencode = explainGroup(page).getByRole("radio", { name: "OpenCode" });
  await expect(opencode).toBeDisabled();
  await expect(opencode).toHaveAccessibleDescription("Can't run without tools, so Explain this doesn't use it.");
  await expect(page.getByText("Can't run without tools, so Explain this doesn't use it.")).toBeVisible();
});

test("choosing an AI tool saves it straight away", async ({ page }) => {
  await openSettings(page);

  await explainGroup(page).getByRole("radio", { name: "Codex" }).check();

  await expect(explainGroup(page).getByRole("radio", { name: "Codex" })).toBeChecked();
  await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
  const saves = await callsTo(page, "save_settings");
  expect(saves.map((c) => c.args)).toEqual([{ settings: { explainHarness: "codex", checkForUpdates: true } }]);
});

test("switching the update check off saves it straight away", async ({ page }) => {
  await openSettings(page);

  await updateSwitch(page).click();

  await expect(updateSwitch(page)).toHaveAttribute("aria-checked", "false");
  const saves = await callsTo(page, "save_settings");
  expect(saves.map((c) => c.args)).toEqual([{ settings: { explainHarness: null, checkForUpdates: false } }]);
  await expect(page.getByRole("status").filter({ hasText: "Saved." })).toBeVisible();
});

test("saved settings show when the page opens", async ({ page }) => {
  await openSettings(page, saved({ explainHarness: "claude", checkForUpdates: false }));

  await expect(explainGroup(page).getByRole("radio", { name: "Claude Code" })).toBeChecked();
  await expect(updateSwitch(page)).toHaveAttribute("aria-checked", "false");
});

test("a new version shows quietly on Settings and in About, never as a prompt", async ({ page }) => {
  await openSettings(page, { updateStatus: { state: "available", version: "0.2.0" } });

  const updates = page.getByRole("region", { name: "Updates" });
  await expect(updates.getByText("iskillo 0.2.0 is available.")).toBeVisible();
  await expect(updates.getByRole("link", { name: "Get it from GitHub" })).toHaveAttribute(
    "href",
    "https://github.com/gabrielcpule/iskillo/releases/latest",
  );
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("button", { name: "About iskillo" }).click();
  await expect(page.getByRole("dialog", { name: "About iskillo" })).toContainText("iskillo 0.2.0 is available.");
});

test("when up to date, or when the check couldn't run, nothing nags", async ({ page }) => {
  await openSettings(page, { updateStatus: { state: "unknown" } });

  await expect(page.getByRole("region", { name: "Updates" })).not.toContainText("available");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a settings file that couldn't be read says the defaults are in use", async ({ page }) => {
  await openSettings(page, saved({ explainHarness: null, checkForUpdates: true }, { file: "/home/sam/.local/share/iskillo/settings.json", reason: "expected value at line 1 column 1" }));

  await expect(page.getByText("Your saved settings couldn't be read, so iskillo is using the defaults. Changing a setting saves them again.")).toBeVisible();
  await expect(page.getByText("expected value at line 1 column 1")).toBeVisible();
});

test("if saving fails, the choice goes back and says why", async ({ page }) => {
  await openSettings(page, { saveFailure: { kind: "other", message: "disk full" } });

  await updateSwitch(page).click();

  await expect(page.getByRole("alert")).toContainText("Couldn't save your settings.");
  await expect(page.getByRole("alert")).toContainText("disk full");
  await expect(updateSwitch(page)).toHaveAttribute("aria-checked", "true");
});

test("Settings, with a new version and a settings problem, has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await openSettings(page, {
    ...saved({ explainHarness: "codex", checkForUpdates: true }, { file: "/x/settings.json", reason: "bad" }),
    updateStatus: { state: "available", version: "0.2.0" },
  });
  await expect(page.getByText("iskillo 0.2.0 is available.")).toBeVisible();
  await expectAccessible(page);

  await page.getByRole("button", { name: "About iskillo" }).click();
  await expect(page.getByRole("dialog", { name: "About iskillo" })).toContainText("0.2.0");
  await expectAccessible(page);
});

test("everything on Settings works from the keyboard", async ({ page }) => {
  await openSettings(page);

  await explainGroup(page).getByRole("radio", { name: /Automatic/ }).focus();
  await page.keyboard.press("ArrowDown");
  await expect(explainGroup(page).getByRole("radio", { name: "Claude Code" })).toBeChecked();
  await updateSwitch(page).focus();
  await page.keyboard.press("Space");
  await expect(updateSwitch(page)).toHaveAttribute("aria-checked", "false");
});

test("Explain this on a Safety Check asks the AI tool chosen in Settings", async ({ page }) => {
  await fakeBridge(page, { [RISKY_LINK]: { fixture: knownRisky } }, { harness: { value: "codex" } }, saved({ explainHarness: "codex", checkForUpdates: true }));
  await page.goto(checkPath(RISKY_LINK));
  const card = page.getByRole("region", { name: "Second opinion" });
  await expect(card.getByRole("button", { name: "Explain this" })).toBeVisible();

  const asked = await callsTo(page, "explain_harness");
  expect(asked.length).toBeGreaterThan(0);
  for (const call of asked) expect(call.args).toEqual({ harness: "codex" });
});

test("when the AI tool chosen in Settings isn't installed, Explain this says so and points to Settings", async ({ page }) => {
  await fakeBridge(
    page,
    { [RISKY_LINK]: { fixture: knownRisky } },
    { harness: { failure: { kind: "unavailable", harness: "codex" } } },
    saved({ explainHarness: "codex", checkForUpdates: true }),
  );
  await page.goto(checkPath(RISKY_LINK));
  const card = page.getByRole("region", { name: "Second opinion" });

  await expect(card.getByRole("alert")).toContainText("Codex isn't on this computer");
  await expect(card.getByRole("alert")).toContainText("Install it, or choose another AI tool in Settings.");
  await expect(card.getByRole("link", { name: "Settings" })).toHaveAttribute("href", "#/settings");
});
