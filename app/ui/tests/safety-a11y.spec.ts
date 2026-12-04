// Every state of the Safety Check page, and its dialogs, has no WCAG A/AA
// violations and no text under 12px.
import { fakeInstall } from "./support/fakeInstall";
import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, textUnder12px } from "./support/a11y";
import { checkPath, CLEAN_LINK, fakeBridge, knownClean, knownRisky, RISKY_LINK, type FakeAnswer } from "./support/fakeBridge";

async function expectAccessible(page: Page) {
  // Let any opening animation finish so contrast is measured at full opacity.
  await page.waitForTimeout(300);
  await expectNoAxeViolations(page);
  expect(await textUnder12px(page)).toEqual([]);
}

const STATES: { name: string; link: string; answer: FakeAnswer; ready: (page: Page) => Promise<void> }[] = [
  { name: "checking", link: RISKY_LINK, answer: { pending: true }, ready: (p) => expect(p.getByRole("status")).toBeVisible() },
  { name: "the risky report", link: RISKY_LINK, answer: { fixture: knownRisky }, ready: (p) => expect(p.locator(".verdict")).toBeVisible() },
  { name: "the clean report", link: CLEAN_LINK, answer: { fixture: knownClean }, ready: (p) => expect(p.locator(".verdict")).toBeVisible() },
  ...[
    { kind: "not-a-github-link", link: "https://gitlab.com/a/b" },
    { kind: "repository-not-found", repository: "a/b" },
    { kind: "reference-not-found", repository: "a/b", reference: "nope" },
    { kind: "network", message: "couldn't reach https://api.github.com/repos/a/b: offline" },
    { kind: "other", message: "unexpected answer" },
  ].map((failure) => ({
    name: `the ${failure.kind} failure`,
    link: "https://github.com/a/b",
    answer: { failure },
    ready: (p: Page) => expect(p.getByRole("alert")).toBeVisible(),
  })),
];

for (const { name, link, answer, ready } of STATES) {
  test(`Safety Check: ${name} is accessible`, async ({ page }) => {
    await fakeBridge(page, { [link]: answer });
    await page.goto(checkPath(link));
    await ready(page);
    await expectAccessible(page);
  });
}

test("Safety Check: no link is accessible", async ({ page }) => {
  await page.goto("/#/check");
  await expect(page.locator(".empty-state")).toBeVisible();
  await expectAccessible(page);
});

test("Safety Check: View all files is accessible", async ({ page }) => {
  await fakeBridge(page, { [RISKY_LINK]: { fixture: knownRisky } });
  await page.goto(checkPath(RISKY_LINK));
  await page.locator(".finding").first().getByRole("button", { name: "Open in all files" }).click();
  await expect(page.getByRole("dialog").locator('[data-line="6"]')).toBeVisible();
  await expectAccessible(page);
});

test("Safety Check: the Install dialog is accessible", async ({ page }) => {
  await fakeInstall(page);
  await page.goto(checkPath(CLEAN_LINK));
  await page.getByRole("button", { name: "Install and turn on" }).click();
  await expect(page.getByRole("dialog").locator(".install-outcome")).toBeVisible();
  await expectAccessible(page);
});

test("Search and add with an empty search error is accessible", async ({ page }) => {
  await page.goto("/#/add");
  await page.getByRole("button", { name: "Search" }).click();
  await expect(page.locator(".field-error")).toBeVisible();
  await expectAccessible(page);
});
