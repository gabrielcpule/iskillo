// Search and add: one search across every catalog. The `search` command
// answers from tests/fixtures/search-pdf.json, exactly what the core returns
// for the testkit's canned catalog answers (app/src-tauri/tests/ui_search_fixtures.rs).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { callsTo, CLEAN_LINK, fakeBridge, knownClean } from "./support/fakeBridge";

type Results = { query: string; results: { name: string; kind: string }[]; catalogs: { catalog: { kind: string }; outcome: unknown }[] };

const pdf: Results = JSON.parse(readFileSync(fileURLToPath(new URL("./fixtures/search-pdf.json", import.meta.url)), "utf8"));

async function searchFor(page: Page, query: string) {
  await page.getByLabel("Search or paste a GitHub link").fill(query);
  await page.getByRole("button", { name: "Search", exact: true }).click();
}

function result(page: Page, name: string) {
  return page.getByRole("listitem").filter({ has: page.getByRole("heading", { name, exact: true }) });
}

test("a search lists every catalog's results with type, Source and Compatibility chips", async ({ page }) => {
  await fakeBridge(page, {}, {}, { search: { pdf: { value: pdf } } });
  await page.goto("/#/add");

  await searchFor(page, "pdf");

  await expect(page.getByRole("status")).toHaveText(`${pdf.results.length} results for “pdf”`);
  expect((await callsTo(page, "search")).map((c) => c.args.query)).toEqual(["pdf"]);

  const skill = result(page, "pdf-tools");
  await expect(skill).toContainText("Skill");
  await expect(skill).toContainText("skills.sh · brightline-labs/agent-skills · 18,400 installs");
  const chips = skill.getByRole("list", { name: "Works with" }).getByRole("listitem");
  await expect(chips).toHaveText(["Claude Code: works", "Codex: works", "OpenCode: works"]);

  const cloud = result(page, "pdf-cloud");
  await expect(cloud).toContainText("MCP server");
  await expect(cloud.getByRole("list", { name: "Works with" }).getByRole("listitem").nth(1)).toHaveText(
    "Codex: doesn't work (Codex can't connect to it the ways it's offered.)",
  );
  await expect(cloud).toContainText("Not on GitHub, so it can't be checked yet");

  const studio = result(page, "pdf-studio");
  await expect(studio).toContainText("Plugin");
  await expect(studio).toContainText("Claude Code marketplace claude-plugins-official");
  await expect(studio.getByRole("list", { name: "Works with" }).getByRole("listitem").nth(1)).toContainText("Codex: not checked");

  // Row buttons are secondary, never the primary style.
  const button = skill.getByRole("link", { name: "Check and install pdf-tools" });
  await expect(button).toHaveClass(/\bbtn\b/);
  await expect(button).not.toHaveClass(/btn-primary/);
});

test("type chips filter the results", async ({ page }) => {
  await fakeBridge(page, {}, {}, { search: { pdf: { value: pdf } } });
  await page.goto("/#/add");
  await searchFor(page, "pdf");

  const types = page.getByRole("group", { name: "Type" });
  await types.getByRole("button", { name: "MCP servers" }).click();

  await expect(types.getByRole("button", { name: "MCP servers" })).toHaveAttribute("aria-pressed", "true");
  const servers = pdf.results.filter((r) => r.kind === "mcpServer").map((r) => r.name);
  await expect(page.locator(".search-result h3")).toHaveText(servers);

  await types.getByRole("button", { name: "Plugins" }).click();
  const plugins = pdf.results.filter((r) => r.kind === "plugin").map((r) => r.name);
  await expect(page.locator(".search-result h3")).toHaveText(plugins);

  await types.getByRole("button", { name: "All" }).click();
  await expect(page.locator(".search-result")).toHaveCount(pdf.results.length);
});

test("choosing a result opens its Safety Check", async ({ page }) => {
  await fakeBridge(page, { [CLEAN_LINK]: { fixture: knownClean } }, {}, { search: { pdf: { value: pdf } } });
  await page.goto("/#/add");
  await searchFor(page, "pdf");

  await result(page, "pdf-tools").getByRole("link", { name: "Check and install pdf-tools" }).click();

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("web-design-guidelines");
  expect((await callsTo(page, "check_source")).map((c) => c.args.link)).toEqual([CLEAN_LINK]);
});

test("nothing found suggests pasting a GitHub link", async ({ page }) => {
  await fakeBridge(page, {}, {}, {});
  await page.goto("/#/add");

  await searchFor(page, "zzzz-nothing");

  await expect(page.getByText("No results for “zzzz-nothing”.")).toBeVisible();
  await expect(page.getByText("If you know where it lives, paste its GitHub link in the search box.")).toBeVisible();
});

test("a catalog that failed is named, and the others' results still show", async ({ page }) => {
  const partly: Results = structuredClone(pdf);
  partly.results = partly.results.filter((r) => r.kind !== "skill");
  partly.catalogs = partly.catalogs.map((c) =>
    c.catalog.kind === "skillsSh" ? { ...c, outcome: { kind: "failed", reason: "couldn't reach https://skills.sh/api/search?q=pdf: timed out" } } : c,
  );
  await fakeBridge(page, {}, {}, { search: { pdf: { value: partly } } });
  await page.goto("/#/add");

  await searchFor(page, "pdf");

  await expect(page.getByText("Couldn't search skills.sh: couldn't reach https://skills.sh/api/search?q=pdf: timed out")).toBeVisible();
  await expect(result(page, "PDF Reader")).toBeVisible();
});

test("pasting a GitHub link opens its Safety Check without searching", async ({ page }) => {
  await fakeBridge(page, { [CLEAN_LINK]: { fixture: knownClean } });
  await page.goto("/#/add");

  await searchFor(page, CLEAN_LINK);

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("web-design-guidelines");
  expect(await callsTo(page, "search")).toEqual([]);
});

test("a pasted git remote or page of a GitHub repository opens that repository's Safety Check, asking no catalog", async ({ page }) => {
  for (const pasted of ["git@github.com:brightline-labs/agent-skills.git", `${CLEAN_LINK}/pull/3`, `${CLEAN_LINK}/blob/main/README.md`]) {
    await fakeBridge(page, { [CLEAN_LINK]: { fixture: knownClean } });
    await page.goto("/#/add");

    await searchFor(page, pasted);

    await expect(page.getByRole("heading", { level: 1 })).toHaveText("web-design-guidelines");
    expect(await callsTo(page, "search")).toEqual([]);
  }
});

test("a pasted address off GitHub or a path on this computer says it can't be checked yet and asks no catalog", async ({ page }) => {
  for (const pasted of [
    "git@gitlab.example.com:team/secret-repo.git",
    "/home/alice/projects/secret-repo",
    "~/projects/secret-repo",
    "C:\\Users\\alice\\secret-repo",
    "\\\\server\\share\\secret-repo",
    "./secret-repo/skills",
    "github.com/secret-org",
    "github.com:org/secret-repo",
  ]) {
    await fakeBridge(page, {}, {}, { search: {} });
    await page.goto("/#/add");

    await searchFor(page, pasted);

    await expect(page.getByRole("status"), pasted).toHaveText("That address can't be checked yet: paste a github.com/owner/repo link.");
    expect(await callsTo(page, "search"), pasted).toEqual([]);
  }
});

test("a marketplace listing the same name twice shows both", async ({ page }) => {
  const twice: Results = structuredClone(pdf);
  const plugin = twice.results.find((r) => r.kind === "plugin")!;
  twice.results = [plugin, structuredClone(plugin)];
  const warnings: string[] = [];
  page.on("console", (m) => {
    if (m.text().includes("same key")) warnings.push(m.text());
  });
  await fakeBridge(page, {}, {}, { search: { pdf: { value: twice } } });
  await page.goto("/#/add");

  await searchFor(page, "pdf");

  await expect(result(page, plugin.name)).toHaveCount(2);
  expect(warnings).toEqual([]);
});

test("while searching, it says which catalogs it's asking", async ({ page }) => {
  await fakeBridge(page, {}, {}, { search: { pdf: { pending: true } } });
  await page.goto("/#/add");

  await searchFor(page, "pdf");

  await expect(page.getByRole("status")).toHaveText("Searching skills.sh, the MCP Registry and plugin marketplaces…");
});

test("outside the desktop app, it says search runs there", async ({ page }) => {
  await page.goto("/#/add");

  await searchFor(page, "pdf");

  await expect(page.getByRole("status")).toContainText("Search runs in the desktop app");
});

test("search results are accessible", async ({ page }) => {
  await fakeBridge(page, {}, {}, { search: { pdf: { value: pdf } } });
  await page.goto("/#/add");
  await searchFor(page, "pdf");
  await expect(page.locator(".search-result").first()).toBeVisible();

  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);

  await searchFor(page, "zzzz-nothing");
  await expect(page.locator(".search-empty")).toBeVisible();
  await expectNoAxeViolations(page);
});
