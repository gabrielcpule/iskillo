// The Safety Report and the check commands' results, as the core serialises
// them (crates/iskillo-core/src/safety/report.rs, app/src-tauri/src/checks.rs).
// Field names stay snake_case, exactly as they cross the bridge.
import type { HarnessId } from "../harness";

/** One severity scale everywhere, least to most severe is info → high-risk. */
export type Severity = "high-risk" | "check-this" | "minor" | "info";
/** A capability is rated on the severity scale, or "expected" when no Finding is linked. */
export type Rating = Severity | "expected";

export type Location = { file: string; line: number | null; snippet: string | null };

export type Finding = {
  id: string;
  behaviour: string;
  severity: Severity;
  title: string;
  explanation: string;
  location: Location | null;
  also_in: Location[];
};

export type Capability = { text: string; rating: Rating; findings: string[] };

export type SignalRow = { label: string; value: string; flagged: boolean };

export type SafetyReport = {
  source: { link: string; repository: string; reference: string; commit: string; subfolder: string | null };
  verdict: { headline: string; install_note: string };
  can_do: Capability[];
  findings: Finding[];
  checked: string[];
  /** What was read and what wasn't, so the page never claims more. */
  coverage: {
    read: number;
    /** Images, fonts and media: only searched for commands hidden in them. */
    searched: number;
    not_checked: { file: string; reason: string }[];
    /** Files past the limit on how many are listed, besides those. */
    unlisted: number;
    /** In the download, but not installed (links, mostly). */
    left_out: string[];
  };
  inventory: {
    plugins: { name: string; version: string | null; description: string | null; manifest: string }[];
    skills: { name: string; description: string | null; path: string }[];
    mcp_servers: { name: string; transport: "stdio" | "http" | "sse"; command: string | null; url: string | null; file: string }[];
    hooks: { event: string; matcher: string | null; command: string; file: string; line: number }[];
    scripts: string[];
    binaries: string[];
    files: number;
  };
  signals: { rows: SignalRow[]; reading: string };
};

/** What check_source returns: the report, and the id its checked copy is kept under. */
export type CheckResult = { id: string; report: SafetyReport; files: string[] };

/** Why a check couldn't run. "desktop-only" comes from the bridge itself, outside the app. */
export type CheckFailure =
  | { kind: "not-a-github-link"; link: string }
  | { kind: "repository-not-found"; repository: string }
  | { kind: "reference-not-found"; repository: string; reference: string }
  | { kind: "folder-not-found"; folder: string }
  | { kind: "network"; message: string }
  | { kind: "other"; message: string }
  | { kind: "desktop-only" };

/** One file from a checked copy. */
export type FileContents = { kind: "text"; text: string } | { kind: "binary"; bytes: number } | { kind: "too-large"; bytes: number };

export type ReadFailure = { kind: "unknown-check" | "outside-copy" | "not-found" } | { kind: "other"; message: string };

/**
 * What Explain this said (app/src-tauri/src/explain.rs). Display-only text
 * from the user's own AI tool: it never changes the report.
 */
export type Explanation = { harness: HarnessId; text: string };

/** Why Explain this couldn't answer. "desktop-only" comes from the bridge itself. */
export type ExplainFailure =
  | { kind: "unknown-check" }
  | { kind: "no-harness" }
  | { kind: "unavailable" | "not-offered" | "timed-out"; harness: HarnessId }
  | { kind: "failed"; harness: HarnessId; message: string }
  | { kind: "other"; message: string }
  | { kind: "desktop-only" };

const SEVERITY_ORDER: readonly Severity[] =["high-risk", "check-this", "minor", "info"];

/** The most severe level among `levels`, or null if there are none. */
export function worstSeverity(levels: Iterable<Severity>): Severity | null {
  let worst: Severity | null = null;
  for (const level of levels) if (worst === null || SEVERITY_ORDER.indexOf(level) < SEVERITY_ORDER.indexOf(worst)) worst = level;
  return worst;
}
