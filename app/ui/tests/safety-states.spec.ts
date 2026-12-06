// Reaching the Safety Check page from Search and add, and every state it can
// be in before there's a report: checking, each kind of failure, no link.
import { expect, test } from "@playwright/test";
import { callsTo, checkPath, fakeBridge, knownRisky, RISKY_LINK } from "./support/fakeBridge";

test("pasting a GitHub link on Search and add opens its Safety Check", async ({ page }) => {
  await fakeBridge(page, { [RISKY_LINK]: { fixture: knownRisky } });
  await page.goto("/#/add");

  await page.getByLabel("Search or paste a GitHub link").fill(`  ${RISKY_LINK}  `);
  await page.getByRole("button", { name: "Search" }).click();

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("deploy-helper");
  expect((await callsTo(page, "check_source")).map((c) => c.args.link)).toEqual([RISKY_LINK]);
  // It's still part of Search and add.
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Search and add" })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("navigation", { name: "Breadcrumb" }).getByRole("link", { name: "Search and add" })).toBeVisible();
});

test("searching for nothing asks for a search or a link instead", async ({ page }) => {
  await page.goto("/#/add");

  await page.getByRole("button", { name: "Search" }).click();

  const field = page.getByLabel("Search or paste a GitHub link");
  await expect(field).toHaveAttribute("aria-invalid", "true");
  await expect(field).toHaveAccessibleDescription(/Type what you're looking for, or paste a GitHub link/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Search and add");
});

test("while checking, it says what it's doing and that nothing runs", async ({ page }) => {
  await fakeBridge(page, { [RISKY_LINK]: { pending: true } });
  await page.goto(checkPath(RISKY_LINK));

  const status = page.getByRole("status");
  await expect(status).toContainText("Checking github.com/quickship--example/deploy-helper");
  await expect(status).toContainText("Nothing in it runs");
  await expect(page.getByRole("region", { name: "Install decision" })).toHaveCount(0);
});

const FAILURES = [
  {
    name: "not a GitHub link",
    link: "https://gitlab.com/acme/tools",
    failure: { kind: "not-a-github-link", link: "https://gitlab.com/acme/tools" },
    title: "That isn't a GitHub link",
    action: "Try another link",
  },
  {
    name: "repository not found",
    link: "https://github.com/acme/secret-stuff",
    failure: { kind: "repository-not-found", repository: "acme/secret-stuff" },
    title: "There's no public repository acme/secret-stuff",
    action: "Try another link",
  },
  {
    name: "branch not found",
    link: "https://github.com/acme/tools/tree/nope",
    failure: { kind: "reference-not-found", repository: "acme/tools", reference: "nope" },
    title: "acme/tools has no branch, tag or commit “nope”",
    action: "Check the default branch",
  },
  {
    name: "network error",
    link: "https://github.com/acme/tools",
    failure: { kind: "network", message: "couldn't reach https://api.github.com/repos/acme/tools: offline" },
    title: "Couldn't reach GitHub",
    action: "Try again",
  },
];

for (const { name, link, failure, title, action } of FAILURES) {
  test(`a ${name} gets its own plain message and a way on`, async ({ page }) => {
    await fakeBridge(page, { [link]: { failure } });
    await page.goto(checkPath(link));

    const alert = page.getByRole("alert");
    await expect(alert.getByRole("heading", { name: title })).toBeVisible();
    await expect(alert.getByRole(action === "Try again" || action === "Check the default branch" ? "button" : "link", { name: action })).toBeVisible();
    await expect(page.getByRole("region", { name: "Install decision" })).toHaveCount(0);
  });
}

test("try again runs the check again", async ({ page }) => {
  const link = "https://github.com/acme/tools";
  await fakeBridge(page, { [link]: { failure: { kind: "network", message: "offline" } } });
  await page.goto(checkPath(link));

  await page.getByRole("button", { name: "Try again" }).click();

  await expect.poll(async () => (await callsTo(page, "check_source")).length).toBe(2);
});

test("a missing branch offers to check the default branch", async ({ page }) => {
  const link = "https://github.com/quickship--example/deploy-helper/tree/nope";
  await fakeBridge(page, {
    [link]: { failure: { kind: "reference-not-found", repository: "quickship--example/deploy-helper", reference: "nope" } },
    [RISKY_LINK]: { fixture: knownRisky },
  });
  await page.goto(checkPath(link));

  await page.getByRole("button", { name: "Check the default branch" }).click();

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("deploy-helper");
});

test("try another link goes back to Search and add with the link filled in", async ({ page }) => {
  const link = "https://gitlab.com/acme/tools";
  await fakeBridge(page, { [link]: { failure: { kind: "not-a-github-link", link } } });
  await page.goto(checkPath(link));

  await page.getByRole("link", { name: "Try another link" }).click();

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Search and add");
  await expect(page.getByLabel("Search or paste a GitHub link")).toHaveValue(link);
});

test("without a link, it points to Search and add", async ({ page }) => {
  await page.goto("/#/check");

  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Safety check");
  await expect(page.getByRole("link", { name: "Paste a link on Search and add" })).toBeVisible();
});

test("outside the desktop app, it says checks run there", async ({ page }) => {
  await page.goto(checkPath(RISKY_LINK));

  await expect(page.getByRole("alert").getByRole("heading", { name: "Safety checks run in the desktop app" })).toBeVisible();
});
