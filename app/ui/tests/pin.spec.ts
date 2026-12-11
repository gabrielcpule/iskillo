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
import { ACME, ACME_LIBRARY_GONE_INVENTORY, ACME_PINNED_INVENTORY } from "./support/projects";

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

  await expect(advanced(page, "Claude Code")).toContainText("Pin a frozen copy for Claude Code, so it keeps this version when your library's copy changes.");
  // Said before pinning: npx skills replaces a Claude Code pin, not a Codex one.
  await expect(advanced(page, "Claude Code")).toContainText("Careful: npx skills update and npx skills remove replace a copy pinned for Claude Code with its link to your library again.");
  await expect(advanced(page, "Codex")).toContainText("Library updates, npx skills update included, leave a copy pinned for Codex as it is.");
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
  await expect(toast).toContainText("Pinned a copy of release-notes for Claude Code.");
  await expect(toast).toContainText("npx skills update and npx skills remove replace a copy pinned for Claude Code with its link to your library again.");
  expect(await callsTo(page, "pin_skill")).toEqual([{ cmd: "pin_skill", args: { itemId: RELEASE_NOTES, harness: "claude" } }]);
  await expect(claude).toContainText("Pinned: frozen copy since Dec 1, 2026, at ~/.claude/skills/release-notes.");
  const unpin = claude.getByRole("button", { name: "Unpin release-notes for Claude Code" });
  await expect(unpin).toBeVisible();
  await expectNoAxeViolations(page);

  await toast.getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: Claude Code follows your library's release-notes again");
  await expect(page.locator(".toast")).not.toContainText("pinned for Claude Code again");
  await expect(claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" })).toBeVisible();

  await claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" }).click();
  await claude.getByRole("button", { name: "Unpin release-notes for Claude Code" }).click();

  await expect(page.locator(".toast")).toContainText("Unpinned release-notes. Claude Code follows your library again.");
  expect(await callsTo(page, "unpin_skill")).toEqual([{ cmd: "unpin_skill", args: { itemId: RELEASE_NOTES, harness: "claude" } }]);
  await expect(claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" })).toBeVisible();

  // Undoing the Unpin pins it again, and the toast says so (not the reverse).
  await page.locator(".toast").getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: release-notes is pinned for Claude Code again");
  await expect(page.locator(".toast")).not.toContainText("follows your library");
  await expect(claude.getByRole("button", { name: "Unpin release-notes for Claude Code" })).toBeVisible();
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

  await expect(notes(page)).toContainText("Codex uses a pinned copy instead, at ~/.codex/skills/release-notes.");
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

  await expect(page.getByText("Pinned for Claude Code and Codex")).toBeVisible();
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

test("a Claude Code pin npx skills replaced says so, in My setup and on its page, with Pin again and Forget this pin", async ({ page }) => {
  const facts = ITEM_FACTS[RELEASE_NOTES] as Record<string, unknown>;
  const replaced = { harness: "claude", pin: { state: "replaced", since: "2026-11-30T09:00:00Z", copy: shown(".claude/skills/release-notes"), replacedByLink: true, pinAgain: null } };
  const pins = [replaced, ...(facts.pins as { harness: string }[]).filter((p) => p.harness !== "claude")];
  const inventory = { ...DETAIL_CORE.inventory, problems: [{ kind: "pinnedCopyReplaced", harness: "claude", skill: "release-notes", copy: shown(".claude/skills/release-notes"), replacedByLink: true }] };
  await fakeCore(page, { ...DETAIL_CORE, inventory, itemFacts: { ...ITEM_FACTS, [RELEASE_NOTES]: { ...facts, pins } } });
  await page.goto("/#/setup");
  await expect(page.getByText("npx skills replaced the copy of release-notes pinned for Claude Code (~/.claude/skills/release-notes) with its link to your library again.")).toBeVisible();

  await page.goto(`/#/item?id=${encodeURIComponent(RELEASE_NOTES)}`);
  const claude = advanced(page, "Claude Code");
  await claude.getByText("Advanced").click();
  await expect(claude).toContainText("npx skills replaced the copy pinned for Claude Code (~/.claude/skills/release-notes) with its link to your library again, so Claude Code uses your library's copy now.");
  await expect(claude).toContainText("It was pinned on Nov 30, 2026.");
  await expect(claude.getByRole("button", { name: "Pin again, release-notes for Claude Code" })).toBeVisible();
  await expectNoAxeViolations(page);

  await claude.getByRole("button", { name: "Forget this pin, release-notes for Claude Code" }).click();

  await expect(page.locator(".toast")).toContainText("Forgot the pin of release-notes for Claude Code.");
  expect(await callsTo(page, "forget_pin")).toEqual([{ cmd: "forget_pin", args: { itemId: RELEASE_NOTES, harness: "claude" } }]);

  await page.locator(".toast").getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: the pin of release-notes for Claude Code is remembered again.");
});

// --- #82: the gaps after #26 -------------------------------------------------

/** The item's facts with `pin` for one AI tool. */
function withPin(harness: string, pin: Record<string, unknown>): FakeCoreOptions {
  const facts = ITEM_FACTS[RELEASE_NOTES] as Record<string, unknown>;
  const pins = (facts.pins as { harness: string }[]).map((p) => (p.harness === harness ? { harness, pin } : p));
  return { itemFacts: { ...ITEM_FACTS, [RELEASE_NOTES]: { ...facts, pins } } };
}

test("what a pin's copy leaves out is said before pinning", async ({ page }) => {
  await openItem(page, withPin("codex", { state: "available", notes: [{ kind: "copyLeavesOut", harness: "codex", skill: "release-notes", links: ["latest.txt"], emptyFolders: ["drafts"] }] }));
  const codex = advanced(page, "Codex");
  await codex.getByText("Advanced").click();

  await expect(codex).toContainText("The copy for Codex has only the skill's plain files. It leaves out a link (latest.txt) and an empty folder (drafts), so check the copy still works as you expect.");
  await expect(codex.getByRole("button", { name: "Pin a copy of release-notes for Codex" })).toBeVisible();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("a pinned copy whose library skill was uninstalled can be removed, and the removal undone", async ({ page }) => {
  await openItem(page, withPin("claude", { state: "libraryGone", since: "2026-11-30T09:00:00Z", copy: shown(".claude/skills/release-notes"), library: shown(".agents/skills/release-notes"), remove: null }));
  const claude = advanced(page, "Claude Code");
  await claude.getByText("Advanced").click();
  await expect(claude).toContainText("Pinned on Nov 30, 2026, and it's gone from your library (~/.agents/skills/release-notes) since, so there's nothing to unpin to. Claude Code keeps using the copy at ~/.claude/skills/release-notes.");
  await expect(claude).toContainText("Remove the copy so Claude Code stops using it.");
  await expectNoAxeViolations(page);

  await claude.getByRole("button", { name: "Remove the copy of release-notes pinned for Claude Code" }).click();

  await expect(page.locator(".toast")).toContainText("Removed the copy of release-notes pinned for Claude Code.");
  expect(await callsTo(page, "remove_pinned_copy")).toEqual([{ cmd: "remove_pinned_copy", args: { itemId: RELEASE_NOTES, harness: "claude" } }]);

  await page.locator(".toast").getByRole("button", { name: "Undo" }).click();

  await expect(page.locator(".toast")).toContainText("Undone: the copy of release-notes pinned for Claude Code is back");
  await expect(claude.getByRole("button", { name: "Remove the copy of release-notes pinned for Claude Code" })).toBeVisible();
});

test("Unpin says before the click that iskillo's data folder is on another drive", async ({ page }) => {
  await openItem(page, withPin("claude", { state: "pinned", since: "2026-11-30T09:00:00Z", copy: shown(".claude/skills/release-notes"), library: shown(".agents/skills/release-notes"), unpin: { kind: "dataFolderOnAnotherDrive", dataFolder: { path: "/mnt/data/iskillo", shown: "/mnt/data/iskillo" } } }));
  const claude = advanced(page, "Claude Code");
  await claude.getByText("Advanced").click();

  await expect(claude).toContainText("Unpin isn't available. iskillo keeps the copy in its data folder (/mnt/data/iskillo) so you can undo this, and that folder is on another drive");
  const unpin = claude.getByRole("button", { name: "Unpin release-notes for Claude Code" });
  await expect(unpin).toHaveAttribute("aria-disabled", "true");
  await unpin.click({ force: true });
  expect(await callsTo(page, "unpin_skill")).toEqual([]);
  await expectNoAxeViolations(page);
});

test("a library that changed while pinning says so in plain words", async ({ page }) => {
  await openItem(page, { refusePin: { kind: "library-changed", folder: "~/.agents/skills/release-notes" } });
  const claude = advanced(page, "Claude Code");
  await claude.getByText("Advanced").click();

  await claude.getByRole("button", { name: "Pin a copy of release-notes for Claude Code" }).click();

  await expect(page.locator(".toast")).toContainText("Your library's copy of this skill (~/.agents/skills/release-notes) changed while iskillo was pinning it, so nothing was pinned.");
});

test("a pinned copy says so in My setup", async ({ page }) => {
  const inventory = structuredClone(DETAIL_CORE.inventory) as { skills: { items: { id: string; harnesses: { harness: string; placement: string }[] }[] }[] };
  for (const item of inventory.skills.flatMap((g) => g.items)) {
    if (item.id === RELEASE_NOTES) for (const e of item.harnesses) if (e.harness === "claude") e.placement = "pinned";
  }
  await fakeCore(page, { ...DETAIL_CORE, inventory });
  await page.goto("/#/setup");

  await expect(page.getByText("Pinned copy for Claude Code")).toBeVisible();
  await expectNoAxeViolations(page);
});

// --- #82: Pin is everywhere only, and a project's view says so -----------------

const PINNED_FOR_CLAUDE = { state: "pinned", since: "2026-11-30T09:00:00Z", copy: shown(".claude/skills/release-notes"), library: shown(".agents/skills/release-notes"), unpin: null };

async function openPinnedAcme(page: Page) {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, { ...DETAIL_CORE, projectInventories: { ...DETAIL_CORE.projectInventories, [ACME]: ACME_PINNED_INVENTORY }, ...withPin("claude", PINNED_FOR_CLAUDE) });
  await page.goto("/#/setup");
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();
}

test("a project's view says a skill is pinned everywhere beside its switch, linking to its page", async ({ page }) => {
  await openPinnedAcme(page);
  const copyWhy = "This frozen copy is used in every project. You can still turn it on or off here; unpin it on the skill's page.";
  const libraryWhy = "A pin is the same in every project, so it can't be set or changed for one. Unpin it on the skill's page.";

  // Each copy keeps the switch and state it has in this project, with the label beside it.
  const claudeCopy = page.getByRole("link", { name: "Pinned Everywhere: release-notes in Claude Code. Open its page to unpin it." });
  await expect(claudeCopy).toHaveText("Pinned Everywhere");
  await expect(claudeCopy).toHaveAttribute("href", `#/item?id=${encodeURIComponent("folder/release-notes")}&project=${encodeURIComponent(ACME)}`);
  await expect(claudeCopy).toHaveAttribute("title", copyWhy);
  const claudeCell = page.locator("td").filter({ has: claudeCopy });
  await expect(claudeCell.getByRole("switch", { name: "release-notes in Claude Code", exact: true })).toHaveAttribute("aria-checked", "false");
  await expect(claudeCell).toContainText("Just me");
  await expect(claudeCell.getByRole("button", { name: "Use Everywhere setting for release-notes in Claude Code" })).toBeVisible();

  const codexCopy = page.getByRole("link", { name: "Pinned Everywhere: release-notes in Codex. Open its page to unpin it." });
  await expect(codexCopy).toHaveText("Pinned Everywhere");
  await expect(codexCopy).toHaveAttribute("href", `#/item?id=${encodeURIComponent("folder:codex/release-notes")}&project=${encodeURIComponent(ACME)}`);
  const codexCell = page.locator("td").filter({ has: codexCopy });
  await expect(codexCell.getByRole("switch", { name: "release-notes in Codex, from Everywhere" })).toHaveAttribute("aria-checked", "true");

  // The library's release-notes says the same where each AI tool uses the copy instead; nothing is hidden.
  const library = page.getByRole("link", { name: "Pinned Everywhere: Claude Code uses a copy of release-notes. Open its page to unpin it." });
  await expect(library).toHaveText("Pinned Everywhere");
  await expect(library).toHaveAttribute("title", libraryWhy);
  await expect(page.getByRole("link", { name: "Pinned Everywhere: Codex uses a copy of release-notes. Open its page to unpin it." })).toBeVisible();
  await expect(page.getByText("Claude Code uses a pinned copy instead, at ~/.claude/skills/release-notes").first()).toBeAttached();
  await expect(page.getByText("Pinned copy for Claude Code")).toBeVisible();
  // Skills that aren't pinned say nothing of the kind.
  await expect(page.getByRole("row", { name: /csv-wrangler/ })).not.toContainText("Pinned Everywhere");

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/82-pinned-everywhere.png`, fullPage: true });

  // The link opens the skill's page, where Unpin is.
  await library.click();
  await expect(page).toHaveURL(new RegExp(`#/item\\?id=${encodeURIComponent(RELEASE_NOTES)}&project=`));
  const claude = advanced(page, "Claude Code");
  await claude.getByText("Advanced").click();
  await expect(claude.getByRole("button", { name: "Unpin release-notes for Claude Code" })).toBeVisible();
});

test("the switch beside Pinned Everywhere keeps focus when it's turned", async ({ page }) => {
  await openPinnedAcme(page);
  const label = page.getByRole("link", { name: "Pinned Everywhere: release-notes in Claude Code. Open its page to unpin it." });
  const cell = page.locator("td").filter({ has: label });

  await cell.getByRole("switch", { name: "release-notes in Claude Code", exact: true }).click();

  // On again, as it is everywhere: it follows Everywhere now, still beside the label.
  const turned = cell.getByRole("switch", { name: "release-notes in Claude Code, from Everywhere" });
  await expect(turned).toHaveAttribute("aria-checked", "true");
  await expect(turned).toBeFocused();
  await expect(label).toBeVisible();
});

test("Everywhere, a pinned copy keeps its note and has no Pinned Everywhere label", async ({ page }) => {
  const inventory = structuredClone(DETAIL_CORE.inventory) as { skills: { items: { id: string; harnesses: { harness: string; placement: string }[] }[] }[] };
  for (const item of inventory.skills.flatMap((g) => g.items)) {
    if (item.id === RELEASE_NOTES) for (const e of item.harnesses) if (e.harness === "claude") e.placement = "pinned";
  }
  await fakeCore(page, { ...DETAIL_CORE, inventory });
  await page.goto("/#/setup");

  await expect(page.getByText("Pinned copy for Claude Code")).toBeVisible();
  await expect(page.getByText("Pinned Everywhere")).toHaveCount(0);
});

test("a copy whose library skill is gone says to remove it, not unpin it", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await fakeCore(page, { ...DETAIL_CORE, projectInventories: { ...DETAIL_CORE.projectInventories, [ACME]: ACME_LIBRARY_GONE_INVENTORY } });
  await page.goto("/#/setup");
  await page.getByRole("complementary", { name: "Where settings apply" }).getByRole("button", { name: /^acme-web/ }).click();
  await expect(page.getByRole("heading", { level: 2, name: "acme-web" })).toBeVisible();

  const gone = page.getByRole("link", { name: "Pinned Everywhere: release-notes in Claude Code. Open its page to remove the copy." });
  await expect(gone).toHaveText("Pinned Everywhere");
  await expect(gone).toHaveAttribute("title", "Its library skill is gone. Remove the copy on the skill's page.");
  await expect(gone).toHaveAttribute("href", `#/item?id=${encodeURIComponent("folder/release-notes")}&project=${encodeURIComponent(ACME)}`);
  await expect(page.getByRole("link", { name: "Pinned Everywhere: release-notes in Codex. Open its page to remove the copy." })).toBeVisible();
  await expect(page.getByRole("link", { name: /to unpin it/ })).toHaveCount(0);
  await expectNoAxeViolations(page);
});

