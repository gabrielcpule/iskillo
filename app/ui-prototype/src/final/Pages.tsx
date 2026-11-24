// FINAL flow: small host pages that connect the chosen screens (Search and add, Activity, placeholders).
import { useState } from "react";
import { Shell, type NavKey } from "../Shell";
import { SAFETY } from "../fixtures";
import { useNav } from "../nav";
import { useStore } from "../store";
import { Kind } from "../ui";
import "./final.css";

const RESULTS = [
  { repo: "clean" as const, fx: SAFETY.clean, kind: "skill" as const, blurb: "Reviews UI code against web interface guidelines.", meta: "skills.sh, 18,400 stars, MIT" },
  { repo: "risky" as const, fx: SAFETY.risky, kind: "plugin" as const, blurb: "Deploy any web app to fastship.dev in one step.", meta: "GitHub link, 4 stars, no license" },
];

export function SearchAdd() {
  const nav = useNav();
  const store = useStore();
  const [q, setQ] = useState("");
  const shown = RESULTS.filter((r) => !q || `${r.fx.name} ${r.blurb}`.toLowerCase().includes(q.toLowerCase()));
  return (
    <Shell active="add">
      <div className="fp">
        <header className="fp-head">
          <h1>Search and add</h1>
          <p className="muted">One search across skills.sh, the MCP Registry and plugin marketplaces. Or paste a GitHub link.</p>
        </header>
        <label className="search fp-search">
          <span className="sr-only">Search or paste a GitHub link</span>
          <input placeholder="Search, or paste a GitHub link" value={q} onChange={(e) => setQ(e.target.value)} />
        </label>
        <ul className="fp-results">
          {shown.map((r) => {
            const installed = store.items.some((i) => i.name === r.fx.name);
            return (
              <li key={r.repo} className="fp-result">
                <div>
                  <div className="fp-result-top">
                    <h2>{r.fx.name}</h2>
                    <Kind kind={r.kind} />
                  </div>
                  <p>{r.blurb}</p>
                  <p className="muted fp-meta"><span className="mono">{r.fx.sourceUrl}</span>. {r.meta}.</p>
                </div>
                {installed ? (
                  <span className="fp-installed">Installed</span>
                ) : (
                  <button type="button" className="btn btn-primary" onClick={() => nav?.go("safety", { repo: r.repo })}>Check and install</button>
                )}
              </li>
            );
          })}
        </ul>
        <p className="muted fp-note">Every result goes through a Safety Check before anything is installed.</p>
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
          <p className="muted">Every change iskillo made in this session, with the files it would write. Each file is backed up first.</p>
        </header>
        {store.activity.length === 0 ? (
          <p className="fp-empty">Nothing changed yet. Turn something on or off in My setup and it shows up here.</p>
        ) : (
          <ol className="fp-activity">
            {store.activity.map((a) => (
              <li key={a.id}>
                <span className="fp-when">{a.when}</span>
                <div>
                  <p>{a.text}</p>
                  {a.files.length > 0 && <p className="fp-files">{a.files.map((f) => (<code key={f}>{f}</code>))}</p>}
                </div>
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
