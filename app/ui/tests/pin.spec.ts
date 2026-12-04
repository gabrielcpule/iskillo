// Pin a copy (#26), under Advanced on an item's page: Pin a copy for one AI
// tool, the toast's Undo, Unpin, why Pin isn't available in OpenCode, a
// refusal, and pinned copies on Updates and in the Uninstall preview.
// Against a stateful fake of the core's commands.
import { expect, test, type Page } from "@playwright/test";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore, type FakeCoreOptions } from "./support/fakeCore";
import { DETAIL_CORE, ITEM_FACTS } from "./support/itemDetail";
import { shown } from "./support/inventory";

const SHOTS = process.env.SHOTS_DIR;
const RELEASE_NOTES = "npx-skills:acme-labs/agent-skills/release-notes";

async function openItem(page: Page, options: FakeCoreOptions = {}) {
  await fakeCore(page, { ...DETAIL_CORE, ...options });
  await page.goto(`/#/item?id=${encodeURIComponent(RELEASE_NOTES)}`);
  await expect(page.getByRole("grid")).toBeVisible();
}

const notes = (page: Page) => page.getByRole("region", { name: "How it gets to each AI tool" });
const advanced = (page: Page, tool: string) => notes(page).getByRole("group", { name: `Advanced, ${tool}` });

test("Pin a copy sits under Advanced for each AI tool, with why it isn't available in OpenCode", async ({ page }) => {
  await openItem(page);

  for (const tool of ["Claude Code", "Codex", "OpenCode"]) await advanced(page, tool).getByText("Advanced").click();

  await expect(advanced(page, "Claude Code")).toContainText("Pin a frozen copy so library updates no longer reach Claude Code.");
  await expect(advanced(page, "Codex").getByRole("button", { name: "Pin a copy of release-notes for Codex" })).toBeVisible();
  await expect(advanced(page, "OpenCode")).toContainText("Pin isn't available here. OpenCode turns skills on and off by name and keeps one skill per name");
  await expect(advanced(page, "OpenCode").getByRole("button")).toHaveCount(0);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/26-pin-advanced.png`, fullPage: true });
});

test("pinning shows the copy and a toast whose Undo follows the library again; Unpin does the same", async ({ page }) => {
  await openItem(page);
  const claude = advanced(page, "Claude Code");
  await claude.getByText("Advanced").click();

  await claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" }).click();

  const toast = page.locator(".toast");
  await expect(toast).toContainText("Pinned a copy of release-notes for Claude Code. Library updates no longer reach it there.");
  expect(await callsTo(page, "pin_skill")).toEqual([{ cmd: "pin_skill", args: { itemId: RELEASE_NOTES, harness: "claude" } }]);
  await expect(claude).toContainText("Pinned: frozen copy since Dec 1, 2026, at ~/.claude/skills/release-notes.");
  const unpin = claude.getByRole("button", { name: "Unpin release-notes for Claude Code" });
  await expect(unpin).toBeVisible();
  await expectNoAxeViolations(page);

  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: Claude Code follows your library's release-notes again");
  await expect(claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" })).toBeVisible();

  await claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" }).click();
  await claude.getByRole("button", { name: "Unpin release-notes for Claude Code" }).click();

  await expect(page.locator(".toast")).toContainText("Unpinned release-notes. Claude Code follows your library again.");
  expect(await callsTo(page, "unpin_skill")).toEqual([{ cmd: "unpin_skill", args: { itemId: RELEASE_NOTES, harness: "claude" } }]);
  await expect(claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" })).toBeVisible();
});

test("a pin the core refuses says why in the toast, and nothing changes", async ({ page }) => {
  await openItem(page, { refusePin: { kind: "refused", reason: { kind: "inTheWay", place: shown(".codex/skills/release-notes") } } });
  const codex = advanced(page, "Codex");
  await codex.getByText("Advanced").click();

  await codex.getByRole("button", { name: "Pin a copy of release-notes for Codex" }).click();

  await expect(page.locator(".toast")).toContainText("Couldn't change that. Something is already at ~/.codex/skills/release-notes, where the copy would go.");
  await expect(codex.getByRole("button", { name: "Pin a copy of release-notes for Codex" })).toBeVisible();
});

test("a pinned AI tool says so, and Unpin waits with why when it isn't possible", async ({ page }) => {
  const facts = ITEM_FACTS[RELEASE_NOTES] as Record<string, unknown>;
  await openItem(page, {
    itemFacts: {
      ...ITEM_FACTS,
      [RELEASE_NOTES]: {
        ...facts,
        compatibility: [
          { harness: "claude", compatibility: { level: "works" } },
          { harness: "codex", compatibility: { level: "works" } },
          { harness: "opencode", compatibility: { level: "works" } },
        ],
        reach: [
          { harness: "claude", reach: { kind: "linked", through: [shown(".claude/skills/release-notes")], folder: shown(".agents/skills/release-notes") } },
          { harness: "codex", reach: { kind: "unseen", reason: { kind: "pinned", copy: shown(".codex/skills/release-notes") } } },
          { harness: "opencode", reach: { kind: "native", through: [shown(".agents/skills/release-notes")] } },
        ],
        pins: [
          { harness: "claude", pin: { state: "available" } },
          {
            harness: "codex",
            pin: { state: "pinned", since: "2026-11-30T09:00:00Z", copy: shown(".codex/skills/release-notes"), library: shown(".agents/skills/release-notes"), unpin: { kind: "inTheWay", place: shown(".agents/skills/release-notes") } },
          },
          { harness: "opencode", pin: { state: "unavailable", reason: { kind: "openCodeKeysByName", item: "release-notes" } } },
        ],
      },
    },
  });

  await expect(notes(page)).toContainText("Codex uses a pinned copy instead, at ~/.codex/skills/release-notes. Library updates don't reach that copy.");
  const codex = advanced(page, "Codex");
  await codex.getByText("Advanced").click();
  await expect(codex).toContainText("Pinned: frozen copy since Nov 30, 2026, at ~/.codex/skills/release-notes.");
  await expect(codex).toContainText("Unpin isn't available. Something is already at ~/.agents/skills/release-notes");
  const unpin = codex.getByRole("button", { name: "Unpin release-notes for Codex" });
  await expect(unpin).toHaveAttribute("aria-disabled", "true");
  await unpin.click({ force: true });
  expect(await callsTo(page, "unpin_skill")).toEqual([]);
  await expectNoAxeViolations(page);
});

test("Updates names the AI tools a pinned copy keeps the frozen version for", async ({ page }) => {
  await fakeCore(page, {
    ...DETAIL_CORE,
    itemUpdates: {
      checkedAt: "2026-12-01T10:00:00Z",
      items: [
        {
          item: { kind: "skill", name: "release-notes", repository: "acme-labs/agent-skills" },
          installed: "a".repeat(40),
          state: { state: "available", latest: "9".repeat(40) },
          link: "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/release-notes",
          itemIds: [RELEASE_NOTES],
          pinned: ["claude", "codex"],
        },
      ],
    },
  });
  await page.goto("/#/updates");

  await expect(page.getByText("Pinned for Claude Code and Codex, which keep the frozen copy")).toBeVisible();
  await expectNoAxeViolations(page);
});

test("the Uninstall preview names a pinned copy, which stays", async ({ page }) => {
  const plans = JSON.parse(readFileSync(fileURLToPath(new URL("./fixtures/uninstall-plans.json", import.meta.url)), "utf8")) as Record<string, Record<string, unknown>>;
  const base = plans[RELEASE_NOTES] as { kept: unknown[] };
  const plan = { ...base, kept: [...base.kept, { harness: "codex", file: shown(".codex/config.toml"), project: null, reason: { kind: "pinnedThere" } }], pinned: [{ harness: "codex", copy: shown(".codex/skills/release-notes") }] };
  await fakeCore(page, { ...DETAIL_CORE, uninstallPlans: { [RELEASE_NOTES]: plan } });
  await page.goto(`/#/item?id=${encodeURIComponent(RELEASE_NOTES)}`);

  await page.getByRole("region", { name: "Remove from everywhere" }).getByRole("button", { name: "Uninstall…" }).click();

  const impact = page.getByRole("dialog").getByRole("list", { name: /What changes/ });
  const row = impact.getByRole("listitem").filter({ hasText: "Stays: the copy pinned for Codex" });
  await expect(row).toContainText("It keeps working at the version you pinned.");
  await expect(row).toContainText("~/.codex/skills/release-notes");
  const kept = impact.getByRole("listitem").filter({ hasText: "keeps the library's copy off" });
  await expect(kept).toContainText("~/.codex/config.toml");
  await expectNoAxeViolations(page);
});
