// VARIANT A "Verdict-first report": one scrolling page, plain-language verdict on top,
// Findings sorted by severity, details below, decision bar pinned at the bottom.
import { Shell } from "../../Shell";
import type { SafetyFixture } from "../../fixtures";
import { Severity, SevIcon } from "../../ui";
import { ExplainBody, LEVEL_TEXT, useDecision, useExplain } from "./common";
import "./safety.css";
import "./safetyA.css";

export function SafetyA({ fixture: fx }: { fixture: SafetyFixture }) {
  const d = useDecision(fx);
  const ex = useExplain();
  const highs = fx.findings.filter((f) => f.severity === "high").length;
  const order = { high: 0, medium: 1, low: 2 };
  const findings = [...fx.findings].sort((a, b) => order[a.severity] - order[b.severity]);

  return (
    <Shell active="add">
      <div className="sfa">
        <nav className="sfa-crumb" aria-label="Breadcrumb">
          <a href="#" onClick={(e) => e.preventDefault()}>Search and add</a> <span aria-hidden="true">/</span> Safety Check
        </nav>
        <header className="sfa-title">
          <h1>{fx.name}</h1>
          <p className="muted">
            {fx.kind === "plugin" ? "Claude Code Plugin" : "Skill"} from <span className="mono">{fx.sourceUrl}</span>. Checked {fx.version}; this exact version is what gets installed.
          </p>
        </header>

        <section className={`sfa-verdict ${highs ? "is-risky" : fx.findings.length ? "is-mixed" : "is-clean"}`} aria-labelledby="sfa-verdict-h">
          <div className="sfa-verdict-icon" aria-hidden="true">{highs ? <SevIcon level="high" /> : <svg width="28" height="28" viewBox="0 0 28 28"><circle cx="14" cy="14" r="13" /><path d="m8 14.5 4 4 8-9" fill="none" stroke="#fff" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" /></svg>}</div>
          <div>
            <h2 id="sfa-verdict-h">
              {highs ? `${highs} high-risk Findings. We'll install it turned off.` : "Nothing worrying found."}
            </h2>
            <p>{fx.summary}</p>
            {highs > 0 && <p>It can run commands on your computer without asking and send what it sees to a server on the internet.</p>}
          </div>
        </section>

        <div className="sfa-cols">
          <div className="sfa-main">
            {findings.length > 0 && (
              <section aria-labelledby="sfa-f">
                <h2 id="sfa-f" className="sfa-h">Findings <span className="muted">{findings.length}</span></h2>
                <ol className="sfa-findings">
                  {findings.map((f) => (
                    <li key={f.id} className={`sfa-finding is-${f.severity}`}>
                      <div className="sfa-finding-head">
                        <Severity level={f.severity} />
                        <h3>{f.title}</h3>
                      </div>
                      <p>{f.plain}</p>
                      {f.line > 0 && (
                        <details>
                          <summary>See it in <span className="mono">{f.file}</span>, line {f.line}</summary>
                          <pre className="sfa-code"><span className="sfa-ln">{f.line}</span>{f.snippet}</pre>
                        </details>
                      )}
                    </li>
                  ))}
                </ol>
              </section>
            )}

            <section aria-labelledby="sfa-cd">
              <h2 id="sfa-cd" className="sfa-h">What it can do</h2>
              <ul className="sfa-cando">
                {fx.canDo.map((c) => (
                  <li key={c.text} className={`is-${c.level}`}>
                    <span className="sfa-cando-tag">{LEVEL_TEXT[c.level]}</span>
                    {c.text}
                  </li>
                ))}
              </ul>
            </section>

            <section aria-labelledby="sfa-inv">
              <h2 id="sfa-inv" className="sfa-h">What's inside</h2>
              <table className="sfa-inv">
                <tbody>
                  {fx.inventory.map((i) => (
                    <tr key={i.name + i.kind}>
                      <td className="sfa-inv-kind">{i.kind}</td>
                      <td><b>{i.name}</b><div className="muted">{i.detail}</div></td>
                      <td className="mono muted">{i.path}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <button type="button" className="btn btn-sm">View all files</button>
            </section>
          </div>

          <aside className="sfa-side">
            <section className="sfa-card" aria-labelledby="sfa-src">
              <h2 id="sfa-src" className="sfa-h">Who made it</h2>
              <dl className="sfa-signals">
                {fx.signals.map((s) => (
                  <div key={s.label} className={`is-${s.tone}`}>
                    <dt>{s.label}</dt>
                    <dd>{s.value}</dd>
                  </div>
                ))}
              </dl>
            </section>
            <section className="sfa-card sfa-explain" aria-labelledby="sfa-ex">
              <h2 id="sfa-ex" className="sfa-h">Second opinion</h2>
              {ex.state === "idle" && (
                <>
                  <p className="muted">Ask Claude Code on this computer to read the files and explain them in plain words. Uses your Claude Code plan.</p>
                  <button type="button" className="btn btn-ai" onClick={ex.run}>Explain this</button>
                </>
              )}
              <ExplainBody fx={fx} state={ex.state} />
            </section>
          </aside>
        </div>
      </div>

      <div className="sfa-decide" role="region" aria-label="Install decision">
        {d.done ? (
          <p className="sfa-done">Installed{d.done === "off" ? ", turned off" : " and turned on"}. <a href="#" onClick={(e) => e.preventDefault()}>Open in My setup</a></p>
        ) : (
          <>
            <span className="sfa-decide-for">Installs for Claude Code, everywhere</span>
            {d.hasHigh && (
              <label className="sfa-gate">
                <input type="checkbox" className="check" checked={d.understood} onChange={(e) => d.setUnderstood(e.target.checked)} />
                I understand the risk and want the option to turn it on
              </label>
            )}
            <button type="button" className="btn btn-quiet">Cancel</button>
            {d.hasHigh ? (
              <>
                <button type="button" className="btn" disabled={!d.canTurnOn} onClick={() => d.install(true)}>Install and turn on</button>
                <button type="button" className="btn btn-primary" onClick={() => d.install(false)}>Install, turned off</button>
              </>
            ) : (
              <>
                <button type="button" className="btn" onClick={() => d.install(false)}>Install, turned off</button>
                <button type="button" className="btn btn-primary" onClick={() => d.install(true)}>Install and turn on</button>
              </>
            )}
          </>
        )}
      </div>
    </Shell>
  );
}
