// The one Modal: focus moves in, Tab stays in, Escape closes, focus goes back
// to the trigger, and the page behind can't be reached. Exercised through the
// "About iskillo" dialog on Settings.
import { expect, test, type Page } from "@playwright/test";

async function openAbout(page: Page) {
  await page.goto("/#/settings");
  const trigger = page.getByRole("button", { name: "About iskillo" });
  await trigger.click();
  const dialog = page.getByRole("dialog", { name: "About iskillo" });
  await expect(dialog).toBeVisible();
  return { trigger, dialog };
}

test("opening moves focus into the dialog", async ({ page }) => {
  const { dialog } = await openAbout(page);
  await expect(dialog).toHaveAttribute("aria-modal", "true");
  expect(await dialog.evaluate((el) => el.contains(document.activeElement))).toBe(true);
});

test("Tab and Shift+Tab never leave the dialog", async ({ page }) => {
  const { dialog } = await openAbout(page);
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press("Tab");
    expect(await dialog.evaluate((el) => el.contains(document.activeElement))).toBe(true);
  }
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press("Shift+Tab");
    expect(await dialog.evaluate((el) => el.contains(document.activeElement))).toBe(true);
  }
});

test("the page behind is inert while the dialog is open", async ({ page }) => {
  const { dialog } = await openAbout(page);
  await expect(page.locator("#root")).toHaveAttribute("inert", "");
  // Even a direct focus() call can't reach a rail link behind the dialog.
  await page.locator(".rail a").first().evaluate((el: HTMLElement) => el.focus());
  expect(await dialog.evaluate((el) => el.contains(document.activeElement))).toBe(true);
});

test("Escape closes the dialog and focus returns to the trigger", async ({ page }) => {
  const { trigger, dialog } = await openAbout(page);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
  await expect(page.locator("#root")).not.toHaveAttribute("inert", "");
});

test("the close button and Done both close the dialog and return focus", async ({ page }) => {
  const { trigger, dialog } = await openAbout(page);
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();

  await trigger.press("Enter");
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Done" }).click();
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
});
