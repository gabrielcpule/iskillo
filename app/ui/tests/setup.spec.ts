// My setup's Skills tab, filled from the list_inventory command. There is no
// Tauri in the browser, so a fake `invoke` answers with an inventory shaped
// like the core's (see the_inventory_reaches_the_ui_in_the_shape_bridge_core_ts_expects
// in app/src-tauri/src/commands.rs).
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

const home = "/home/sam";
const shown = (rel: string) => ({ path: `${home}/${rel}`, shown: `~/${rel}` });

function skill(group: string, folder: string, name: string, state: "on" | "off", opts: { category?: string; description?: string; managed?: boolean; at?: string } = {}) {
  return {
    id: `${group}/${folder}`,
    kind: "skill",
    name,
    description: opts.description ?? null,
    category: opts.category ?? null,
    folder: shown(opts.at ?? `.claude/skills/${folder}`),
    harnesses: [
      {
        harness: "claude",
        state,
        placement: opts.managed ? "managedElsewhere" : "linked",
        seenAt: [shown(`.claude/skills/${folder}`)],
      },
    ],
  };
}

function count(on: number, of: number, managedElsewhere = 0) {
  return [{ harness: "claude", on, of, managedElsewhere }];
}

/** Shaped like the machine fixture (FakeHome::machine) in the core's tests. */
const INVENTORY = {
  scope: "global",
  harnesses: ["claude"],
  skills: [
    {
      id: "orchestra",
      source: { kind: "orchestra" },
      place: shown(".orchestra/skills"),
      items: [
        skill("orchestra", "chart-maker", "chart-maker", "off", { category: "01-data-tools", description: "Turn a table into a chart." }),
        skill("orchestra", "csv-wrangler", "csv-wrangler", "on", { category: "01-data-tools", description: "Clean and reshape CSV files." }),
        skill("orchestra", "flaky-test-hunter", "flaky-test-hunter", "on", { category: "02-testing" }),
      ],
      counts: count(2, 3),
    },
    {
      id: "npx-skills:acme-labs/agent-skills",
      source: { kind: "npxSkills", repository: "acme-labs/agent-skills", url: "https://github.com/acme-labs/agent-skills.git" },
      place: shown(".agents/skills"),
      items: [
        skill("npx-skills:acme-labs/agent-skills", "release-notes", "release-notes", "on", { description: "Draft release notes from merged changes." }),
        skill("npx-skills:acme-labs/agent-skills", "sql-formatter", "sql-formatter", "on"),
      ],
      counts: count(2, 2),
    },
    {
      id: "npx-skills:jordan-example/deploy-skills",
      source: { kind: "npxSkills", repository: "jordan-example/deploy-skills", url: null },
      place: shown(".agents/skills"),
      items: [skill("npx-skills:jordan-example/deploy-skills", "legacy-deploy", "legacy-deploy", "off")],
      counts: count(0, 1),
    },
    {
      id: "folder",
      source: { kind: "folder" },
      place: shown(".claude/skills"),
      items: [skill("folder", "meeting-notes", "meeting-notes", "on", { description: "Summarise a meeting transcript." })],
      counts: count(1, 1),
    },
    {
      id: "plugin:commit-helper@acme-tools",
      source: { kind: "plugin", plugin: "commit-helper", marketplace: "acme-tools" },
      place: shown(".claude/plugins/cache/acme-tools/commit-helper/1.2.0"),
      items: [skill("plugin:commit-helper@acme-tools", "write-commit", "write-commit", "on", { managed: true })],
      counts: count(0, 0, 1),
    },
  ],
  problems: [
    { kind: "danglingLink", harness: "claude", link: shown(".claude/skills/vanished"), target: `${home}/.orchestra/skills/09-gone/vanished` },
  ],
};

/** About the author's machine: 95 Orchestra skills, a dozen repositories, plugins. */
function bigInventory() {
  const orchestra = Array.from({ length: 95 }, (_, i) => skill("orchestra", `skill-${i}`, `orchestra-skill-${String(i).padStart(2, "0")}`, i % 7 === 0 ? "on" : "off", { category: `${String(i % 20).padStart(2, "0")}-category` }));
  const repos = Array.from({ length: 10 }, (_, r) => {
    const id = `npx-skills:owner-${r}/skills`;
    const items = Array.from({ length: 5 }, (_, i) => skill(id, `repo${r}-${i}`, `repo-${r}-skill-${i}`, i % 2 ? "on" : "off", { description: "A skill from a repository, with a description long enough to be cut off at the end of the column." }));
    return { id, source: { kind: "npxSkills", repository: `owner-${r}/skills`, url: null }, place: shown(".agents/skills"), items, counts: count(2, 5) };
  });
  const folders = Array.from({ length: 5 }, (_, i) => skill("folder", `mine-${i}`, `my-skill-${i}`, "on"));
  return {
    scope: "global",
    harnesses: ["claude"],
    skills: [
      { id: "orchestra", source: { kind: "orchestra" }, place: shown(".orchestra/skills"), items: orchestra, counts: count(14, 95) },
      ...repos,
      { id: "folder", source: { kind: "folder" }, place: shown(".claude/skills"), items: folders, counts: count(5, 5) },
    ],
    problems: [],
  };
}

async function fakeDesktopApp(page: Page, answer: unknown) {
  await page.addInitScript((inventory) => {
    const w = window as unknown as Record<string, unknown>;
    w.isTauri = true;
    w.__TAURI_INTERNALS__ = {
      invoke: (cmd: string) => {
        if (cmd === "list_inventory") return inventory === "fail" ? Promise.reject("couldn't read ~/.claude/skills") : Promise.resolve(inventory);
        return Promise.reject(new Error(`unknown command ${cmd}`));
      },
      transformCallback: () => 0,
    };
  }, answer);
}

const WCAG_A_AA = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22a", "wcag22aa"];

async function expectNoAxeViolations(page: Page) {
  const { violations } = await new AxeBuilder({ page }).withTags(WCAG_A_AA).analyze();
  expect(violations.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(" ")).join(", ")})`)).toEqual([]);
}

/** Visible text under 12px (the floor for UI text). */
async function textUnder12px(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const small: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const el = node.parentElement;
      if (!el || !node.textContent?.trim() || el.getClientRects().length === 0) continue;
      if (el.closest(".sr-only, .skip")) continue;
      const size = parseFloat(getComputedStyle(el).fontSize);
      if (size < 12) small.push(`${size}px: "${node.textContent.trim().slice(0, 40)}"`);
    }
    return small;
  });
}

const groupRow = (page: Page, name: string | RegExp) => page.getByRole("rowheader", { name }).locator("xpath=ancestor::tr");

test("the Skills tab shows how many skills there are, with the Claude Code column", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  await expect(page.getByRole("tab", { name: /Skills/ })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("tab", { name: /Skills/ })).toContainText("8");
  await expect(page.getByRole("columnheader")).toHaveText(["Name", "Claude Code", "Notes"]);
  await expect(page.getByRole("heading", { name: "Everywhere", level: 2 })).toBeVisible();
});

test("skills are grouped by source in plain words, with 'x of y on' per group", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  const groups = page.locator("tr.setup-group .setup-group-label");
  await expect(groups).toHaveText(["Orchestra", "acme-labs/agent-skills", "jordan-example/deploy-skills", "Folders you added", "commit-helper plugin"]);

  await expect(groupRow(page, /Orchestra/)).toContainText("2 of 3 on");
  await expect(groupRow(page, /acme-labs/)).toContainText("2 of 2 on");
  await expect(groupRow(page, /jordan-example/)).toContainText("0 of 1 on");
  await expect(groupRow(page, /Folders you added/)).toContainText("1 of 1 on");
  await expect(groupRow(page, /commit-helper plugin/)).toContainText("Managed elsewhere");

  // Paths are secondary text under the plain-words label.
  await expect(groupRow(page, /Orchestra/)).toContainText("Added by Orchestra · ~/.orchestra/skills");
  await expect(groupRow(page, /acme-labs/)).toContainText("Added with npx skills · ~/.agents/skills");
});

test("each skill shows its Claude Code state as a read-only switch", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  const chart = page.getByRole("switch", { name: "chart-maker in Claude Code" });
  await expect(chart).toHaveAttribute("aria-checked", "false");
  await expect(chart).toHaveAttribute("aria-disabled", "true");
  await expect(page.getByRole("switch", { name: "csv-wrangler in Claude Code" })).toHaveAttribute("aria-checked", "true");

  // Clicking changes nothing yet (Playwright won't click an aria-disabled control unforced).
  await chart.click({ force: true });
  await expect(chart).toHaveAttribute("aria-checked", "false");

  await expect(page.getByRole("row", { name: /chart-maker/ })).toContainText("data tools · Turn a table into a chart.");
  await expect(page.getByRole("row", { name: /write-commit/ })).toContainText("Comes with the commit-helper plugin");
});

test("groups fold open and closed", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  const orchestra = page.getByRole("button", { name: /^Orchestra/ });
  await expect(orchestra).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("switch", { name: "csv-wrangler in Claude Code" })).toBeVisible();

  await orchestra.click();
  await expect(orchestra).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByRole("switch", { name: "csv-wrangler in Claude Code" })).toHaveCount(0);
  // The group row keeps its count while folded.
  await expect(groupRow(page, /Orchestra/)).toContainText("2 of 3 on");

  await orchestra.press("Enter");
  await expect(page.getByRole("switch", { name: "csv-wrangler in Claude Code" })).toBeVisible();
});

test("a link to a folder that's gone is reported under the table", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  const problems = page.getByRole("region", { name: "Couldn't read everything" });
  await expect(problems).toContainText("~/.claude/skills/vanished points to a folder that's gone.");
});

test("the other tabs aren't built yet, and arrow keys move between tabs", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  await page.getByRole("tab", { name: /Skills/ }).focus();
  await page.keyboard.press("ArrowRight");
  const mcp = page.getByRole("tab", { name: "MCP servers" });
  await expect(mcp).toBeFocused();
  await expect(mcp).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("tabpanel")).toContainText("Nothing here yet");
});

test("if reading fails, My setup says so", async ({ page }) => {
  await fakeDesktopApp(page, "fail");
  await page.goto("/#/setup");

  await expect(page.getByRole("alert")).toContainText("Couldn't read your skills: couldn't read ~/.claude/skills");
});

test("outside the desktop app, My setup says where the skills show", async ({ page }) => {
  await page.goto("/#/setup");

  await expect(page.getByText("Your skills show when iskillo runs as the desktop app.")).toBeVisible();
});

test("the filled Skills tab has no WCAG A/AA violations and no text under 12px", async ({ page }) => {
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");
  await expect(page.getByRole("switch").first()).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
});

test("about 150 skills render quickly, big groups start folded, and the page never scrolls sideways", async ({ page }) => {
  await fakeDesktopApp(page, bigInventory());
  const started = Date.now();
  await page.goto("/#/setup");
  await expect(page.getByRole("tab", { name: /Skills/ })).toContainText("150");
  expect(Date.now() - started).toBeLessThan(5000);

  // The 95 Orchestra skills start folded; the small groups are open.
  await expect(page.getByRole("button", { name: /^Orchestra/ })).toHaveAttribute("aria-expanded", "false");
  await expect(groupRow(page, /Orchestra/)).toContainText("14 of 95 on");
  await expect(page.getByRole("switch")).toHaveCount(55);

  await page.getByRole("button", { name: /^Orchestra/ }).click();
  await expect(page.getByRole("switch")).toHaveCount(150);

  for (const width of [1200, 1024]) {
    await page.setViewportSize({ width, height: 800 });
    const sideways = await page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
    expect(sideways, `page scrolls sideways at ${width}px`).toBe(false);
  }
  await expectNoAxeViolations(page);
});

test("at 1024px the Where column becomes a picker", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 768 });
  await fakeDesktopApp(page, INVENTORY);
  await page.goto("/#/setup");

  await expect(page.getByRole("complementary", { name: "Where settings apply" })).toBeHidden();
  await expect(page.getByRole("combobox", { name: "Where" })).toHaveValue("global");
});
