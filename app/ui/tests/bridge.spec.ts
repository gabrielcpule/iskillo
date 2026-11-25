// The UI reaches the core through Tauri commands. In the browser there is no
// Tauri, so these tests stand in for its IPC with a fake `invoke`.
import { expect, test } from "@playwright/test";

test("About shows the core's version from the core_version command", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, unknown>;
    w.isTauri = true;
    w.__TAURI_INTERNALS__ = {
      invoke: (cmd: string) => (cmd === "core_version" ? Promise.resolve("9.8.7") : Promise.reject(new Error(`unknown command ${cmd}`))),
      transformCallback: () => 0,
    };
  });
  await page.goto("/#/settings");
  await page.getByRole("button", { name: "About iskillo" }).click();
  await expect(page.getByRole("dialog", { name: "About iskillo" })).toContainText("Version 9.8.7");
});

test("outside the desktop app, About says where the version shows", async ({ page }) => {
  await page.goto("/#/settings");
  await page.getByRole("button", { name: "About iskillo" }).click();
  await expect(page.getByRole("dialog", { name: "About iskillo" })).toContainText("The version shows when iskillo runs as the desktop app.");
});
