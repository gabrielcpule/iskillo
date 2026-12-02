// UI tests run against the Vite dev server in a browser, not the native
// window. Tauri commands are mocked per test where a test needs them.
import { createHash } from "node:crypto";
import { defineConfig, devices } from "@playwright/test";

// Each checkout gets its own port, and a server that is already running is
// never reused: whatever else answers on a shared port (another worktree, another
// project) would be tested instead of this UI. A taken port fails the run.
const folder = createHash("sha256").update(import.meta.dirname).digest().readUInt16BE(0);
const port = Number(process.env.ISKILLO_UI_TEST_PORT ?? 20_000 + (folder % 10_000));

export default defineConfig({
  testDir: "tests",
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: `http://localhost:${port}`,
    viewport: { width: 1200, height: 800 },
    trace: "retain-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 1200, height: 800 } } }],
  webServer: {
    command: `pnpm exec vite --port ${port} --strictPort`,
    url: `http://localhost:${port}`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
