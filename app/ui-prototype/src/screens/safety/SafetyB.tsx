// VARIANT B "Evidence explorer": the files are the centre of the screen.
// Left: what's inside, with Finding counts. Middle: the file, with Findings pinned to their lines.
// Right: Findings list, Source signals, Explain this, and the decision.
import { useState } from "react";
import { Shell } from "../../Shell";
import type { SafetyFixture } from "../../fixtures";
import { Severity } from "../../ui";
import { ExplainBody, useDecision, useExplain } from "./common";
import "./safety.css";
import "./safetyB.css";

export function SafetyB({ fixture: fx }: { fixture: SafetyFixture }) {
  const d = useDecision(fx);
  const ex = useExplain();
  const firstFlagged = fx.findings.find((f) => fx.files.some((x) => x.path === f.file))?.file ?? fx.files[0].path;
  const [file, setFile] = useState(firstFlagged);
  const [focus, setFocus] = useState<string | null>(null);
  const cur = fx.files.find((f) => f.path === file)!;
  const fileFindings = fx.findings.filter((f) => f.file === file);
  const repoFindings = fx.findings.filter((f) => f.line === 0);

  const jump = (id: string) => {
    const f = fx.findings.find((x) => x.id === id)!;
    if (fx.files.some((x) => x.path === f.file)) setFile(f.file);
    setFocus(id);
    setTimeout(() => document.getElementById(`line-${f.line}`)?.scrollIntoView({ block: "center", behavior: "smooth" }), 30);
  };

  return (
    <Shell active="add">
      <div className="sfb">
        <header className="sfb-head">
          <div>
            <h1>Safety Check: {fx.name}</h1>
            <p className="muted"><span className="mono">{fx.sourceUrl}</span>, {fx.version}</p>
          </div>
          <div className="sfb-score" aria-label="Findings by severity">
            {(["high", "medium", "low"] as const).map((s) => {
              const n = fx.findings.filter((f) => f.severity === s).length;
              return (
                <span key={s} className={`sfb-score-n is-${s} ${n ? "" : "is-zero"}`}>
                  <b>{n}</b> {s === "high" ? "high risk" : s === "medium" ? "worth a look" : "minor"}
                </span>
              );
            })}
          </div>
        </header>

        <div className="sfb-panes">
          <nav className="sfb-tree" aria-label="What's inside">
            <h2 className="sfb-pane-h">What's inside</h2>
            <ul>
              {fx.inventory.map((i) => {
                const n = fx.findings.filter((f) => f.file === i.path).length;
                const hasFile = fx.files.some((x) => x.path === i.path);
                return (
                  <li key={i.kind + i.name}>
                    <button type="button" className={`sfb-node ${i.path === file ? "is-active" : ""}`} disabled={!hasFile} aria-current={i.path === file ? "true" : undefined} onClick={() => i.path && setFile(i.path)}>
                      <span className="sfb-node-kind">{i.kind}</span>
                      <span className="sfb-node-name">{i.name}</span>
                      <span className="sfb-node-detail">{i.detail}</span>
                      {n > 0 && <span className="sfb-node-n" aria-label={`${n} Findings`}>{n}</span>}
                    </button>
                  </li>
                );
              })}
            </ul>
            {repoFindings.length > 0 && (
              <div className="sfb-repo">
                {repoFindings.map((f) => (<p key={f.id}><Severity level={f.severity}>{f.title}</Severity></p>))}
              </div>
            )}
          </nav>

          <section className="sfb-file" aria-label={`File ${cur.path}`}>
            <div className="sfb-file-bar">
              <span className="mono">{cur.path}</span>
              <span className="muted">{fileFindings.length ? `${fileFindings.length} Finding${fileFindings.length > 1 ? "s" : ""} in this file` : "No Findings in this file"}</span>
            </div>
            <ol className="sfb-code">
              {cur.lines.map((ln, idx) => {
                const n = idx + 1;
                const hits = fileFindings.filter((f) => f.line === n);
                return (
                  <li key={n} id={`line-${n}`} className={hits.length ? `is-hit is-${hits[0].severity} ${hits.some((h) => h.id === focus) ? "is-focus" : ""}` : ""}>
                    <span className="sfb-ln" aria-hidden="true">{n}</span>
                    <code>{ln || " "}</code>
                    {hits.map((h) => (
                      <div key={h.id} className={`sfb-note is-${h.severity}`}>
                        <Severity level={h.severity}>{h.title}</Severity>
                        <p>{h.plain}</p>
                      </div>
                    ))}
                  </li>
                );
              })}
            </ol>
          </section>

          <aside className="sfb-rail">
            <section>
              <h2 className="sfb-pane-h">Findings</h2>
              {fx.findings.length === 0 && <p className="sfb-clean">No warning signs in any file.</p>}
              <ul className="sfb-flist">
                {fx.findings.map((f) => (
                  <li key={f.id}>
                    <button type="button" className={`sfb-fitem ${focus === f.id ? "is-focus" : ""}`} onClick={() => jump(f.id)}>
                      <Severity level={f.severity}>{f.title}</Severity>
                      <span className="mono muted">{f.file}{f.line ? `:${f.line}` : ""}</span>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
            <section>
              <h2 className="sfb-pane-h">Source</h2>
              <ul className="sfb-signals">
                {fx.signals.map((s) => (
                  <li key={s.label} className={`is-${s.tone}`}><span>{s.label}</span><b>{s.value}</b></li>
                ))}
              </ul>
            </section>
            <section>
              {ex.state === "idle" ? (
                <button type="button" className="btn btn-ai sfb-wide" onClick={ex.run}>Explain this in plain words</button>
              ) : (
                <ExplainBody fx={fx} state={ex.state} />
              )}
            </section>
            <section className="sfb-decide" aria-label="Install decision">
              {d.done ? (
                <p className="sfb-done">Installed{d.done === "off" ? ", turned off" : " and turned on"}.</p>
              ) : (
                <>
                  <button type="button" className="btn btn-primary sfb-wide" onClick={() => d.install(!d.hasHigh)}>
                    {d.hasHigh ? "Install, turned off" : "Install and turn on"}
                  </button>
                  {d.hasHigh ? (
                    <details className="sfb-more">
                      <summary>Other options</summary>
                      <label className="sfb-gate">
                        <input type="checkbox" className="check" checked={d.understood} onChange={(e) => d.setUnderstood(e.target.checked)} />
                        I understand the risk
                      </label>
                      <button type="button" className="btn btn-danger sfb-wide" disabled={!d.canTurnOn} onClick={() => d.install(true)}>Install and turn on</button>
                    </details>
                  ) : (
                    <button type="button" className="btn sfb-wide" onClick={() => d.install(false)}>Install, turned off</button>
                  )}
                  <button type="button" className="btn btn-quiet sfb-wide">Cancel</button>
                </>
              )}
            </section>
          </aside>
        </div>
      </div>
    </Shell>
  );
}
