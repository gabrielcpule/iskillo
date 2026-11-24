// VARIANT B "Evidence explorer": the files are the centre of the screen.
// Left: what's inside, with Finding counts. Middle: the file, with Findings pinned to their lines.
// Right: Findings list, Source signals, Explain this, and the decision.
import { Shell } from "../../Shell";
import type { SafetyFixture } from "../../fixtures";
import { ExplainBody, useDecision, useExplain } from "./common";
import { EvidencePanes } from "./Evidence";
import "./safety.css";
import "./safetyB.css";

export function SafetyB({ fixture: fx }: { fixture: SafetyFixture }) {
  const d = useDecision(fx);
  const ex = useExplain();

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
                  <b>{n}</b> {s === "high" ? "high risk" : s === "medium" ? "check this" : "minor"}
                </span>
              );
            })}
          </div>
        </header>

        <EvidencePanes
          fx={fx}
          railExtra={
            <>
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
                      {d.hasHigh ? "Install, keep it off" : "Install and turn on"}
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
                      <button type="button" className="btn sfb-wide" onClick={() => d.install(false)}>Install, keep it off</button>
                    )}
                    <button type="button" className="btn btn-quiet sfb-wide">Cancel</button>
                  </>
                )}
              </section>
            </>
          }
        />
      </div>
    </Shell>
  );
}
