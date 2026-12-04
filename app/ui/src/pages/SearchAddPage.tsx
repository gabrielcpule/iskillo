import { useId, useRef, useState, type FormEvent } from "react";
import type { PageProps } from "../App";
import { search } from "../bridge/core";
import type { Catalog, CatalogResult, ResultKind, SearchCompatibility, SearchResults } from "../bridge/search";
import { HarnessShape } from "../components/HarnessShape";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { hrefForCheck } from "../routes";
import { PageFrame } from "../shell/PageFrame";
import { readAddress } from "./searchAddress";

const words = copy.searchAdd;

type Kind = ResultKind | "all";
const KINDS: readonly Kind[] = ["all", "skill", "mcpServer", "plugin"];

type Status =
  | { kind: "idle" }
  | { kind: "searching" }
  | { kind: "done"; results: SearchResults }
  | { kind: "desktopOnly" }
  | { kind: "notCheckable" }
  | { kind: "error"; message: string };

/**
 * Search and add: one search box across skills.sh, the MCP Registry and the
 * plugin marketplaces, or a pasted GitHub link. Every result leads into its
 * Safety Check; nothing is installed from here.
 */
export function SearchAddPage({ params }: PageProps) {
  const [query, setQuery] = useState(() => params.get("link") ?? "");
  const [empty, setEmpty] = useState(false);
  const [status, setStatus] = useState<Status>({ kind: "idle" });
  const [kind, setKind] = useState<Kind>("all");
  const latest = useRef(0);
  const ids = { input: useId(), error: useId() };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) {
      setEmpty(true);
      return;
    }
    // An address is never searched for: a GitHub one opens its check.
    const address = readAddress(trimmed);
    if (address) {
      latest.current++;
      if (address.kind === "github") window.location.hash = hrefForCheck(address.link);
      else setStatus({ kind: "notCheckable" });
      return;
    }
    const request = ++latest.current;
    setStatus({ kind: "searching" });
    try {
      const results = await search(trimmed);
      if (request !== latest.current) return;
      if (results === null) setStatus({ kind: "desktopOnly" });
      else if (results.link) window.location.hash = hrefForCheck(results.link);
      else if (results.notCheckable) setStatus({ kind: "notCheckable" });
      else setStatus({ kind: "done", results });
    } catch (error) {
      if (request !== latest.current) return;
      setStatus({ kind: "error", message: String(error) });
    }
  };

  return (
    <PageFrame title={copy.nav.add} lede={copy.pages.add.lede}>
      <form className="search-bar" onSubmit={submit} noValidate role="search">
        <label className="sr-only" htmlFor={ids.input}>
          {words.searchLabel}
        </label>
        <div className="search-row">
          <input
            id={ids.input}
            className="text-input search-input"
            type="search"
            autoComplete="off"
            spellCheck={false}
            placeholder={words.searchPlaceholder}
            value={query}
            aria-invalid={empty || undefined}
            aria-describedby={empty ? ids.error : undefined}
            onChange={(e) => {
              setQuery(e.target.value);
              if (empty) setEmpty(false);
            }}
          />
          <button type="submit" className="btn btn-primary">
            {words.search}
          </button>
        </div>
        {empty && (
          <p id={ids.error} className="field-error">
            {words.searchEmpty}
          </p>
        )}
      </form>
      <div className="search-kinds" role="group" aria-label={words.kindsLabel}>
        {KINDS.map((k) => (
          <button key={k} type="button" className="chip" aria-pressed={kind === k} onClick={() => setKind(k)}>
            {words.kinds[k]}
          </button>
        ))}
      </div>
      <Body status={status} kind={kind} />
      <p className="muted search-note">{words.note}</p>
    </PageFrame>
  );
}

function Body({ status, kind }: { status: Status; kind: Kind }) {
  switch (status.kind) {
    case "idle":
      return null;
    case "searching":
      return (
        <p role="status" className="search-status">
          {words.searching}
        </p>
      );
    case "desktopOnly":
      return (
        <p role="status" className="search-status">
          {words.desktopOnly}
        </p>
      );
    case "notCheckable":
      return (
        <p role="status" className="search-status">
          {words.notCheckable}
        </p>
      );
    case "error":
      return (
        <p role="alert" className="field-error">
          {words.failedToStart(status.message)}
        </p>
      );
    case "done":
      return <Results results={status.results} kind={kind} />;
  }
}

function Results({ results, kind }: { results: SearchResults; kind: Kind }) {
  const headingId = useId();
  const shown = results.results.filter((r) => kind === "all" || r.kind === kind);
  const unsearched = results.catalogs.filter((c) => c.outcome.kind !== "searched");
  return (
    <section aria-labelledby={headingId}>
      <h2 id={headingId} className="sr-only">
        {words.resultsHeading}
      </h2>
      <p role="status" className="search-status">
        {words.found(shown.length, results.query)}
      </p>
      {unsearched.length > 0 && (
        <div className="search-catalogs">
          <h3>{words.catalogsHeading}</h3>
          <ul>
            {unsearched.map(({ catalog, outcome }) => (
              <li key={catalogKey(catalog)}>
                {outcome.kind === "failed"
                  ? words.failed(catalogName(catalog), outcome.reason)
                  : outcome.kind === "tooShort"
                    ? words.tooShort(catalogName(catalog), outcome.least)
                    : null}
              </li>
            ))}
          </ul>
        </div>
      )}
      {shown.length === 0 ? (
        <div className="search-empty">
          <p className="search-empty-title">{kind === "all" ? words.noResults(results.query) : words.noneOfKind(words.kinds[kind].toLowerCase())}</p>
          <p className="muted">{words.pasteHint}</p>
        </div>
      ) : (
        <ul className="search-results">
          {shown.map((result, index) => (
            // A marketplace can list one name twice, so the place counts too.
            <Result key={`${catalogKey(result.catalog)}:${result.kind}:${result.name}:${index}`} result={result} />
          ))}
        </ul>
      )}
    </section>
  );
}

function Result({ result }: { result: CatalogResult }) {
  const meta = [catalogName(result.catalog), result.from, result.installs !== null ? words.installs(result.installs) : null].filter(Boolean).join(" · ");
  return (
    <li className="search-result">
      <div className="search-result-main">
        <div className="search-result-top">
          <h3>{result.name}</h3>
          <span className="kind-badge">{words.kind[result.kind]}</span>
        </div>
        {result.description && <p className="search-result-desc">{result.description}</p>}
        <ul className="search-compat" aria-label={words.compatLabel}>
          {result.compatibility.map(({ harness, compatibility }) => (
            <Chip key={harness} harness={harness} compatibility={compatibility} />
          ))}
        </ul>
        <p className="search-meta">
          {meta}
          {result.check.kind === "link" && (
            <>
              {" · "}
              <span className="mono">{result.check.link.replace(/^https:\/\//, "")}</span>
            </>
          )}
        </p>
      </div>
      {result.check.kind === "link" ? (
        <a className="btn" href={hrefForCheck(result.check.link)} aria-label={words.checkAndInstallLabel(result.name)}>
          {words.checkAndInstall}
        </a>
      ) : (
        <span className="search-uncheckable">{words.notOnGitHub}</span>
      )}
    </li>
  );
}

function Chip({ harness, compatibility }: { harness: HarnessId; compatibility: SearchCompatibility }) {
  const why = whyWords(compatibility, harness);
  return (
    <li className={`compat compat-${compatibility.level === "notChecked" ? "unknown" : compatibility.level}`} title={why ?? undefined}>
      <HarnessShape id={harness} size={10} />
      {words.compatChip(copy.harness[harness], words.compat[compatibility.level])}
      {why && <span className="sr-only"> ({why})</span>}
    </li>
  );
}

function whyWords(compatibility: SearchCompatibility, harness: HarnessId): string | null {
  if (compatibility.level === "notChecked") return words.why[compatibility.reason];
  if (compatibility.level !== "unsupported") return null;
  const tool = copy.harness[harness];
  const reason = compatibility.reason;
  return reason.kind === "cannotConnect" ? words.why.cannotConnect(tool) : words.why.otherFormat(tool, copy.harness[reason.madeFor]);
}

function catalogName(catalog: Catalog): string {
  switch (catalog.kind) {
    case "skillsSh":
      return words.catalog.skillsSh;
    case "mcpRegistry":
      return words.catalog.mcpRegistry;
    case "marketplace":
      return words.catalog.marketplace(copy.harness[catalog.harness], catalog.name);
  }
}

function catalogKey(catalog: Catalog): string {
  return catalog.kind === "marketplace" ? `${catalog.harness}:${catalog.name}` : catalog.kind;
}
