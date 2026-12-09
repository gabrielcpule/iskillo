// Stands in for Tauri's IPC in the browser, answering the Safety Check
// commands from fixture files. The fixtures are exactly what the real
// commands return for the testkit's reference repositories (a Rust test,
// app/src-tauri/tests/ui_fixtures.rs, keeps them in step).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import type { Page } from "@playwright/test";

export type Fixture = { result: { id: string; report: Record<string, unknown>; files: string[] }; contents: Record<string, unknown> };

function load(name: string): Fixture {
  return JSON.parse(readFileSync(fileURLToPath(new URL(`../fixtures/${name}.json`, import.meta.url)), "utf8"));
}

export const knownRisky = load("known-risky");
export const knownClean = load("known-clean");

export const RISKY_LINK = "https://github.com/quickship--invalid/deploy-helper";
export const CLEAN_LINK = "https://github.com/brightline-labs/agent-skills";

/** How the fake answers check_source for one link. */
export type FakeAnswer = { fixture: Fixture } | { failure: Record<string, unknown> } | { pending: true };

/** How the fake answers one Explain this command. */
export type ExplainAnswer = { value: unknown } | { failure: Record<string, unknown> } | { pending: true };

/** How the fake answers explain_harness and explain_check. By default Claude Code is found and explaining never finishes. */
export type ExplainFake = { harness?: ExplainAnswer; check?: ExplainAnswer };

/** How the fake answers the Settings commands and the update check. Defaults: nothing saved, newest version. */
export type AppFake = {
  /** What get_settings answers; a failure rejects. */
  settings?: { value: unknown } | { failure: unknown };
  /** How save_settings fails; it succeeds (and get_settings then answers the saved settings) by default. */
  saveFailure?: Record<string, unknown>;
  /** What update_status answers. */
  updateStatus?: unknown;
  /** What search answers, per query; any other query finds nothing anywhere. */
  search?: Record<string, { value: unknown } | { pending: true } | { failure: unknown }>;
  /** What plan_clear_history answers: the first until clear_history is called, then the next, and so on (the last one again after that); nothing to clear by default. */
  clearPreviews?: unknown[];
  /** How clear_history fails, once; otherwise it answers the preview it got back, with nothing left on disk. */
  clearFailure?: Record<string, unknown>;
  /** What clear_history says it couldn't delete; nothing by default. */
  clearNotRemoved?: string[];
};

export const DEFAULT_SETTINGS = { settings: { explainHarness: null, checkForUpdates: true }, problem: null };

/** Every command the page sent, in order. */
export type Call = { cmd: string; args: Record<string, unknown> };

/**
 * Installs a fake Tauri IPC that answers check_source per link,
 * read_checked_file from the last check's fixture, the Explain this
 * commands as `explain` says, and the Settings and update commands as `app`
 * says.
 */
export async function fakeBridge(page: Page, answers: Record<string, FakeAnswer>, explain: ExplainFake = {}, app: AppFake = {}) {
  const fake = {
    answers,
    explain: { harness: { value: "claude" }, check: { pending: true }, ...explain } as Required<ExplainFake>,
    app: { settings: { value: DEFAULT_SETTINGS }, updateStatus: { state: "up-to-date" }, ...app },
  };
  await page.addInitScript(({ answers, explain, app }: { answers: Record<string, FakeAnswer>; explain: Required<ExplainFake>; app: AppFake }) => {
    const w = window as unknown as Record<string, unknown>;
    const calls: Call[] = [];
    let last: Fixture | null = null;
    let settings = app.settings!;
    w.__calls = calls;
    w.isTauri = true;
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => 0,
      invoke: (cmd: string, args: Record<string, unknown>) => {
        calls.push({ cmd, args });
        if (cmd === "check_source") {
          const answer = answers[String(args.link)];
          if (!answer) return Promise.reject({ kind: "network", message: `no fake answer for ${String(args.link)}` });
          if ("pending" in answer) return new Promise(() => {});
          if ("failure" in answer) return Promise.reject(answer.failure);
          last = answer.fixture;
          return Promise.resolve(structuredClone(answer.fixture.result));
        }
        if (cmd === "read_checked_file") {
          if (!last || args.id !== last.result.id) return Promise.reject({ kind: "unknown-check" });
          const file = last.contents[String(args.path)];
          return file ? Promise.resolve(file) : Promise.reject({ kind: "not-found" });
        }
        if (cmd === "explain_harness" || cmd === "explain_check") {
          const answer = cmd === "explain_harness" ? explain.harness : explain.check;
          if ("pending" in answer) return new Promise(() => {});
          if ("failure" in answer) return Promise.reject(answer.failure);
          return Promise.resolve(structuredClone(answer.value));
        }
        if (cmd === "get_settings") {
          if ("failure" in settings) return Promise.reject(settings.failure);
          return Promise.resolve(structuredClone(settings.value));
        }
        if (cmd === "save_settings") {
          if (app.saveFailure) return Promise.reject(app.saveFailure);
          settings = { value: { settings: structuredClone(args.settings), problem: null } };
          return Promise.resolve(null);
        }
        if (cmd === "update_status") return Promise.resolve(structuredClone(app.updateStatus));
        if (cmd === "search") {
          const query = String(args.query);
          const answer = app.search?.[query] ?? { value: { query, link: null, notCheckable: false, results: [], catalogs: [] } };
          if ("pending" in answer) return new Promise(() => {});
          if ("failure" in answer) return Promise.reject(answer.failure);
          return Promise.resolve(structuredClone(answer.value));
        }
        if (cmd === "plan_clear_history") {
          const previews = app.clearPreviews ?? [{ entries: [], bytes: 0, left: [] }];
          // The next preview after each clear_history (a dev build asks twice on open).
          const tried = calls.filter((c) => c.cmd === "clear_history").length;
          return Promise.resolve(structuredClone(previews[Math.min(tried, previews.length - 1)]));
        }
        if (cmd === "clear_history") {
          if (app.clearFailure && calls.filter((c) => c.cmd === cmd).length === 1) return Promise.reject(app.clearFailure);
          return Promise.resolve({ ...structuredClone(args.shown as object), notRemoved: app.clearNotRemoved ?? [] });
        }
        if (cmd === "core_version") return Promise.resolve("0.1.0");
        return Promise.reject(new Error(`unknown command ${cmd}`));
      },
    };
  }, fake);
}

export async function callsTo(page: Page, cmd: string): Promise<Call[]> {
  const calls = (await page.evaluate(() => (window as unknown as { __calls: Call[] }).__calls)) ?? [];
  return calls.filter((c) => c.cmd === cmd);
}

/** The address of the Safety Check page for `link`. */
export function checkPath(link: string): string {
  return `/#/check?link=${encodeURIComponent(link)}`;
}
