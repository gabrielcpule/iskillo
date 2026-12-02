// Claude Code switches iskillo won't make (#55): a skill Claude Code lists
// "name only" or "only when you ask" (a value iskillo never overwrites), one
// the organization's settings decide, and one whose folder name another
// skill shares. Each is said plainly: beside the switch before anything is
// pressed, or in the toast when the core refuses, with focus kept.
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, fakeCore } from "./support/fakeCore";
import { INVENTORY } from "./support/inventory";
import { DETAIL_CORE } from "./support/itemDetail";

type Entry = { harness: string; listing?: string; noSwitch?: string };
type Inv = { skills: { items: { name: string; harnesses: Entry[] }[] }[] };

/** INVENTORY with Claude Code's entry for `name` changed by `change`. */
function withClaudeEntry(changes: Record<string, Partial<Entry>>): unknown {
  const inventory = structuredClone(INVENTORY) as unknown as Inv;
  for (const group of inventory.skills)
    for (const item of group.items) {
      const change = changes[item.name];
      const claude = item.harnesses.find((e) => e.harness === "claude");
      if (change && claude) Object.assign(claude, change);
    }
  return inventory;
}

const VALUES = withClaudeEntry({
  "csv-wrangler": { listing: "nameOnly", noSwitch: "claudeCodeListing" },
  "release-notes": { noSwitch: "organization" },
  "meeting-notes": { listing: "userInvocableOnly" },
});

const sw = (page: Page, name: string) => page.getByRole("switch", { name: `${name} in Claude Code` });

test("a skill listed by name only says so and has no switch, with the reason", async ({ page }) => {
  await fakeCore(page, { inventory: VALUES });
  await page.goto("/#/setup");

  const csv = sw(page, "csv-wrangler");
  await expect(csv).toHaveAttribute("aria-disabled", "true");
  await expect(csv).toHaveAttribute("aria-checked", "true");
  await expect(csv).toHaveAccessibleDescription(/Name only: Claude Code shows Claude its name but not its description/);
  await expect(csv).toHaveAccessibleDescription(/Change it with \/skills in Claude Code/);
  await expect(page.getByRole("row", { name: /csv-wrangler/ })).toContainText("Name only");

  await csv.click({ force: true });
  expect(await callsTo(page, "set_skill_state")).toEqual([]);
});

test("a skill the organization decides has no switch, and says why", async ({ page }) => {
  await fakeCore(page, { inventory: VALUES });
  await page.goto("/#/setup");

  const release = sw(page, "release-notes");
  await expect(release).toHaveAttribute("aria-disabled", "true");
  await expect(release).toHaveAccessibleDescription("Your organization's settings decide this");
});

test("a skill listed only when you ask can still be switched, and says how it's listed", async ({ page }) => {
  await fakeCore(page, { inventory: VALUES });
  await page.goto("/#/setup");

  const meeting = sw(page, "meeting-notes");
  await expect(meeting).not.toHaveAttribute("aria-disabled");
  await expect(meeting).toHaveAccessibleDescription(/Only when you ask: Hidden from Claude; you can still run it from Claude Code's \/ menu/);
});

test("these notes have no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeCore(page, { inventory: VALUES });
  await page.goto("/#/setup");
  await expect(page.getByRole("row", { name: /csv-wrangler/ })).toContainText("Name only");

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("a change that removed a key other skills could share says so in its toast", async ({ page }) => {
  await fakeCore(page, { turnNotes: [{ kind: "mayReachUnseen", harness: "claude", key: "chart" }] });
  await page.goto("/#/setup");
  const chart = sw(page, "chart-maker");

  await chart.click();

  await expect(page.locator(".toast")).toContainText(
    "Claude Code also reads \u201cchart\u201d for skills in folders iskillo doesn't look in (a project it doesn't know, or a subfolder's .claude/skills); removing it reaches those too.",
  );
  await expect(chart).toBeFocused();
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("an item's page says the same in its Everywhere cell", async ({ page }) => {
  const inventory = structuredClone(DETAIL_CORE.inventory) as unknown as Inv;
  for (const group of inventory.skills)
    for (const item of group.items)
      if (item.name === "release-notes") Object.assign(item.harnesses.find((e) => e.harness === "claude")!, { listing: "nameOnly", noSwitch: "claudeCodeListing" });
  await fakeCore(page, { ...DETAIL_CORE, inventory });
  await page.goto(`/#/item?id=${encodeURIComponent("npx-skills:acme-labs/agent-skills/release-notes")}`);

  const cell = page.getByRole("grid").getByRole("switch", { name: "Claude Code, everywhere", exact: true });
  await expect(cell).toHaveAttribute("aria-disabled", "true");
  await expect(cell).toHaveAccessibleDescription(/Change it with \/skills in Claude Code.*Name only: Claude Code shows Claude its name/);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

for (const [kind, failure, words] of [
  [
    "a shared folder name",
    { kind: "same-name", harness: "claude", skill: "csv-wrangler", others: ["csv-helper"], on: false },
    "Couldn't change that. Claude Code knows csv-helper by the same name as csv-wrangler, so turning csv-wrangler off would turn it off too. Nothing was written. Rename one of the skill folders first.",
  ],
  [
    "a value iskillo never overwrites",
    { kind: "set-in-claude-code", skill: "csv-wrangler", listing: "nameOnly", file: "~/.claude/settings.json" },
    "Couldn't change that. csv-wrangler is set to “name only” in ~/.claude/settings.json, a Claude Code setting iskillo leaves as it is. Change it with /skills in Claude Code.",
  ],
  [
    "the organization's setting",
    { kind: "set-by-organization", harness: "claude", skill: "csv-wrangler" },
    "Couldn't change that. Your organization's settings decide whether csv-wrangler is on in Claude Code, so it can't be changed here.",
  ],
] as const) {
  test(`a switch refused for ${kind} says so plainly and keeps focus`, async ({ page }) => {
    await fakeCore(page, { refuseTurn: failure });
    await page.goto("/#/setup");
    const csv = sw(page, "csv-wrangler");

    await csv.click();

    await expect(page.getByRole("alert")).toContainText(words);
    await expect(csv).toHaveAttribute("aria-checked", "true");
    await expect(csv).toBeFocused();
    await expectNoAxeViolations(page);
  });
}
