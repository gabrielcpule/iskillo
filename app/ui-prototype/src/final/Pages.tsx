// FINAL flow: small host pages that connect the chosen screens (Search and add, Activity, placeholders).
import { useState } from "react";
import { Shell, type NavKey } from "../Shell";
import { HARNESSES, SAFETY, type ItemKind } from "../fixtures";
import { useNav } from "../nav";
import { useStore } from "../store";
import { HarnessShape, Kind } from "../ui";
import { entryFor } from "./installModel";
import "./final.css";

const RESULTS = [
  { repo: "clean" as const, fx: SAFETY.clean, kind: "skill" as ItemKind, blurb: "Reviews UI code against web interface guidelines.", meta: "skills.sh, 18,400 stars, MIT license" },
  { repo: "risky" as const, fx: SAFETY.risky, kind: "plugin" as ItemKind, blurb: "Deploy any web app to quickship.invalid in one step.", meta: "GitHub link, 4 stars, no license" },
];
const KINDS: { k: ItemKind | "all"; label: string }[] = [
  { k: "all", label: "All" },
  { k: "skill", label: "Skills" },
  { k: "mcp", label: "MCP servers" },
  { k: "plugin", label: "Plugins" },
];

export function SearchAdd() {
  const nav = useNav();
  const store = useStore();
  const [q, setQ] = useState("");
  const [kind, setKind] = useState<ItemKind | "all">("all");
  const shown = RESULTS.filter((r) => (kind === "all" || r.kind === kind) && (!q || `${r.fx.name} ${r.blurb}`.toLowerCase().includes(q.toLowerCase())));
  return (
    <Shell active="add">
      <div className="fp">
        <header className="fp-head">
          <h1>Search and add</h1>
          <p className="muted">One search across skills.sh, the MCP Registry and plugin marketplaces. Or paste a GitHub link.</p>
        </header>
        <div className="fp-bar">
          <label className="search fp-search">
            <span className="sr-only">Search or paste a GitHub link</span>
            <input placeholder="Search, or paste a GitHub link" value={q} onChange={(e) => setQ(e.target.value)} />
          </label>
          <div className="fp-kinds" role="group" aria-label="Type">
            {KINDS.map((k) => (
              <button key={k.k} type="button" className="chip" aria-pressed={kind === k.k} onClick={() => setKind(k.k)}>{k.label}</button>
            ))}
          </div>
        </div>
        {shown.length === 0 ? (
          <div className="fp-empty-state">
            <p><b>{q ? `No results for “${q}”.` : `No ${kind === "mcp" ? "MCP servers" : KINDS.find((k) => k.k === kind)!.label.toLowerCase()} found.`}</b></p>
            <p className="muted">If you know where it lives, paste its GitHub link in the search box. iskillo checks it the same way before anything is installed.</p>
          </div>
        ) : (
          <ul className="fp-results">
            {shown.map((r) => {
              const installed = store.items.some((i) => i.name === r.fx.name);
              const compat = entryFor(r.fx).compat;
              return (
                <li key={r.repo} className="fp-result">
                  <div className="fp-result-main">
                    <div className="fp-result-top">
                      <h2>{r.fx.name}</h2>
                      <Kind kind={r.kind} />
                    </div>
                    <p>{r.blurb}</p>
                    <ul className="fp-compat" aria-label="Works with">
                      {HARNESSES.map((h) => {
                        const c = compat[h.id];
                        return (
                          <li key={h.id} className={`compat compat-${c.level}`}>
                            <HarnessShape id={h.id} size={10} /> {h.short}: {{ works: "Works", partial: "Partly works", unsupported: "Doesn't work" }[c.level]}
                          </li>
                        );
                      })}
                    </ul>
                    <p className="fp-meta">{r.meta}. <span className="mono">{r.fx.sourceUrl}</span></p>
                  </div>
                  {installed ? (
                    <span className="fp-installed">Installed</span>
                  ) : (
                    <button type="button" className="btn" onClick={() => nav?.go("safety", { repo: r.repo })}>Check and install</button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
        <p className="muted fp-note">Every result goes through a safety check before anything is installed. Installing never runs code.</p>
      </div>
    </Shell>
  );
}

export function ActivityPage() {
  const store = useStore();
  return (
    <Shell active="activity">
      <div className="fp">
        <header className="fp-head">
          <h1>Activity</h1>
          <p className="muted">Every change iskillo made in this session. Each file is backed up first, and each change can be undone on its own.</p>
        </header>
        {store.activity.length === 0 ? (
          <p className="fp-empty">Nothing changed yet. Turn something on or off in My setup and it shows up here.</p>
        ) : (
          <ol className="fp-activity">
            {store.activity.map((a) => (
              <li key={a.id} className={a.undoneAt ? "is-undone" : ""}>
                <span className="fp-when">{a.when}</span>
                <div className="fp-act-main">
                  <p>{a.text}</p>
                  {a.files.length > 0 && (
                    <details className="fp-files">
                      <summary>Show files ({a.files.length})</summary>
                      <ul>{a.files.map((f) => (<li key={f}><code>{f}</code></li>))}</ul>
                    </details>
                  )}
                </div>
                {a.undoneAt ? (
                  <span className="fp-undone">Undone at {a.undoneAt}</span>
                ) : (
                  <button type="button" className="btn btn-sm" onClick={() => store.undo(a.id)} aria-label={`Undo: ${a.text}`}>Undo</button>
                )}
              </li>
            ))}
          </ol>
        )}
      </div>
    </Shell>
  );
}

export function Placeholder({ active, title }: { active: NavKey; title: string }) {
  return (
    <Shell active={active}>
      <div className="fp">
        <header className="fp-head">
          <h1>{title}</h1>
          <p className="muted">Not part of this prototype.</p>
        </header>
      </div>
    </Shell>
  );
}
