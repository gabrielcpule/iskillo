// The shapes the `search` command returns (iskillo-core's `search` module,
// serialized in camelCase). Kept apart from core.ts to keep that file short.
import type { HarnessId } from "../harness";

/** A catalog Search and add asks. */
export type Catalog = { kind: "skillsSh" } | { kind: "mcpRegistry" } | { kind: "marketplace"; harness: HarnessId; name: string };

/** How searching one catalog went. */
export type CatalogOutcome = { kind: "searched"; found: number } | { kind: "tooShort"; least: number } | { kind: "failed"; reason: string };

export type ResultKind = "skill" | "mcpServer" | "plugin";

/** Why a result can't work in an AI tool. */
export type UnsupportedReason = { kind: "cannotConnect" } | { kind: "otherFormat"; madeFor: HarnessId };

export type SearchCompatibility =
  | { level: "works" }
  | { level: "unsupported"; reason: UnsupportedReason }
  | { level: "notChecked"; reason: NotCheckedReason };

/** Why iskillo doesn't say whether a result works in an AI tool. */
export type NotCheckedReason = "claudeCodePluginInCodex" | "claudeCodePluginInCodexMarketplace" | "unknownTransport" | "sourceCodexSkips";

/** What choosing a result checks: a GitHub link, or nothing yet. */
export type CheckTarget = { kind: "link"; link: string } | { kind: "notOnGitHub" };

export interface CatalogResult {
  kind: ResultKind;
  name: string;
  description: string | null;
  catalog: Catalog;
  /** Where it comes from inside the catalog: `owner/repo`, a registry name. */
  from: string | null;
  installs: number | null;
  /** Claude Code, Codex, OpenCode, in that order. */
  compatibility: { harness: HarnessId; compatibility: SearchCompatibility }[];
  check: CheckTarget;
}

export interface SearchResults {
  query: string;
  /** Set when the query was a GitHub link: check that link as it is. */
  link: string | null;
  /** Set when the query was an address iskillo can't check; nothing was searched. */
  notCheckable: boolean;
  results: CatalogResult[];
  catalogs: { catalog: Catalog; outcome: CatalogOutcome }[];
}
