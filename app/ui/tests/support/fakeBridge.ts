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

export const RISKY_LINK = "https://github.com/fastship-dev/deploy-helper";
export const CLEAN_LINK = "https://github.com/brightline-labs/agent-skills";

/** How the fake answers check_source for one link. */
export type FakeAnswer = { fixture: Fixture } | { failure: Record<string, unknown> } | { pending: true };

/** How the fake answers one Explain this command. */
export type ExplainAnswer = { value: unknown } | { failure: Record<string, unknown> } | { pending: true };

/** How the fake answers explain_harness and explain_check. By default Claude Code is found and explaining never finishes. */
export type ExplainFake = { harness?: ExplainAnswer; check?: ExplainAnswer };

/** Every command the page sent, in order. */
export type Call = { cmd: string; args: Record<string, unknown> };

/**
 * Installs a fake Tauri IPC that answers check_source per link,
 * read_checked_file from the last check's fixture, and the Explain this
 * commands as `explain` says.
 */
export async function fakeBridge(page: Page, answers: Record<string, FakeAnswer>, explain: ExplainFake = {}) {
  const fake = { answers, explain: { harness: { value: "claude" }, check: { pending: true }, ...explain } as Required<ExplainFake> };
  await page.addInitScript(({ answers, explain }: { answers: Record<string, FakeAnswer>; explain: Required<ExplainFake> }) => {
    const w = window as unknown as Record<string, unknown>;
    const calls: Call[] = [];
    let last: Fixture | null = null;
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
