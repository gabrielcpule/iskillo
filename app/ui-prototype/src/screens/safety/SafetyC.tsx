// VARIANT C "Guided steps": one question per step, decision last.
// Steps really are a sequence here, so they're numbered.
import { useState } from "react";
import { Shell } from "../../Shell";
import type { SafetyFixture } from "../../fixtures";
import { Severity } from "../../ui";
import { ExplainBody, canDoLevel, useDecision, useExplain } from "./common";
import "./safety.css";
import "./safetyC.css";

const STEPS = ["What's inside", "What it can do", "Findings", "Who made it", "Your choice"];

export function SafetyC({ fixture: fx }: { fixture: SafetyFixture }) {
  const [step, setStep] = useState(0);
  const [choice, setChoice] = useState<"off" | "on">(fx.findings.some((f) => f.severity === "high") ? "off" : "on");
  const d = useDecision(fx);
  const ex = useExplain();
  const highs = fx.findings.filter((f) => f.severity === "high").length;
  const stepFlag = [
    fx.inventory.some((i) => i.kind !== "Skill" && i.kind !== "File"),
    fx.canDo.some((c) => canDoLevel(fx, c) === "high"),
    fx.findings.length > 0,
    fx.signals.some((s) => s.tone === "warn"),
    false,
  ];

  return (
    <Shell active="add">
      <div className="sfc">
        <header className="sfc-head">
          <p className="muted">Safety Check before installing</p>
          <h1>{fx.name}</h1>
          <p className="muted mono">{fx.sourceUrl}</p>
        </header>

        <ol className="sfc-steps" aria-label="Steps">
          {STEPS.map((s, i) => (
            <li key={s}>
              <button type="button" className={`sfc-step ${i === step ? "is-current" : ""} ${i < step ? "is-done" : ""}`} aria-current={i === step ? "step" : undefined} onClick={() => setStep(i)}>
                <span className="sfc-step-n">{i + 1}</span>
                <span>{s}</span>
                {stepFlag[i] && <span className="sfc-step-flag" aria-label="Has warnings" />}
              </button>
            </li>
          ))}
        </ol>

        <section className="sfc-card" aria-live="polite">
          {step === 0 && (
            <>
              <h2>Installing this adds {fx.inventory.length} things to your computer</h2>
              <p className="sfc-lede">{fx.summary}</p>
              <ul className="sfc-inv">
                {fx.inventory.map((i) => (
                  <li key={i.kind + i.name} className={i.kind !== "Skill" && i.kind !== "File" ? "is-runs" : ""}>
                    <span className="sfc-inv-kind">{i.kind}</span>
                    <span><b>{i.name}</b><br /><span className="muted">{i.detail}</span></span>
                    {(i.kind !== "Skill" && i.kind !== "File") && <span className="sfc-runs">Runs code</span>}
                  </li>
                ))}
              </ul>
            </>
          )}
          {step === 1 && (
            <>
              <h2>Once it's turned on, it can</h2>
              <ul className="sfc-cando">
                {fx.canDo.map((c) => (
                  <li key={c.text} className={`is-${canDoLevel(fx, c) === "high" ? "risky" : canDoLevel(fx, c) ? "notable" : "normal"}`}>
                    <span className="sfc-cando-mark" aria-hidden="true" />
                    <span>{c.text}</span>
                    <span className="sr-only">({canDoLevel(fx, c) ?? "expected"})</span>
                  </li>
                ))}
              </ul>
            </>
          )}
          {step === 2 && (
            <>
              <h2>{fx.findings.length ? `We found ${fx.findings.length} warning signs` : "We found no warning signs"}</h2>
              {fx.findings.length === 0 && <p className="sfc-lede">No download-and-run commands, hidden instructions, hooks or data being sent out.</p>}
              <ul className="sfc-findings">
                {fx.findings.map((f) => (
                  <li key={f.id} className={`is-${f.severity}`}>
                    <Severity level={f.severity} />
                    <h3>{f.title}</h3>
                    <p>{f.plain}</p>
                    {f.line > 0 && <p className="sfc-where">In <span className="mono">{f.file}</span>, line {f.line}</p>}
                  </li>
                ))}
              </ul>
              <div className="sfc-explain">
                {ex.state === "idle" ? (
                  <>
                    <p><b>Want a second opinion?</b> Claude Code on this computer can read the files and explain them. It can't run anything.</p>
                    <button type="button" className="btn btn-ai" onClick={ex.run}>Explain this</button>
                  </>
                ) : (
                  <ExplainBody fx={fx} state={ex.state} />
                )}
              </div>
            </>
          )}
          {step === 3 && (
            <>
              <h2>Who made it</h2>
              <p className="sfc-lede">{fx.signals.some((s) => s.tone === "warn") ? "This is new, has few users and no license. That doesn't make it bad, but nobody else has vouched for it yet." : "An established project with many users and a clear license."}</p>
              <dl className="sfc-signals">
                {fx.signals.map((s) => (
                  <div key={s.label} className={`is-${s.tone}`}><dt>{s.label}</dt><dd>{s.value}</dd></div>
                ))}
              </dl>
            </>
          )}
          {step === 4 && (
            <>
              <h2>How do you want to install it?</h2>
              {d.done ? (
                <p className="sfc-done">Installed{d.done === "off" ? ", turned off" : " and turned on"}. You can change this in My setup at any time.</p>
              ) : (
                <>
                  <div className="sfc-choices" role="radiogroup" aria-label="Install choice">
                    <label className={`sfc-choice ${choice === "off" ? "is-on" : ""}`}>
                      <input type="radio" name="sfc-choice" checked={choice === "off"} onChange={() => setChoice("off")} />
                      <span>
                        <b>Install, keep it off</b>{highs > 0 && <span className="sfc-rec">Recommended</span>}
                        <span className="muted">It's on your computer but your AI tools won't load it. Turn it on later from My setup.</span>
                      </span>
                    </label>
                    <label className={`sfc-choice ${choice === "on" ? "is-on" : ""}`}>
                      <input type="radio" name="sfc-choice" checked={choice === "on"} onChange={() => setChoice("on")} />
                      <span>
                        <b>Install and turn on</b>
                        <span className="muted">Claude Code loads it in new sessions{highs ? ", including the hook that runs before every command" : ""}.</span>
                      </span>
                    </label>
                  </div>
                  {choice === "on" && highs > 0 && (
                    <label className="sfc-gate">
                      <input type="checkbox" className="check" checked={d.understood} onChange={(e) => d.setUnderstood(e.target.checked)} />
                      <span>I understand this has {highs} high-risk Findings and can run commands and send data without asking.</span>
                    </label>
                  )}
                </>
              )}
            </>
          )}

          <div className="sfc-nav">
            {step > 0 && <button type="button" className="btn btn-quiet" onClick={() => setStep(step - 1)}>Back</button>}
            <button type="button" className="btn btn-quiet sfc-cancel">Cancel</button>
            {step < 4 ? (
              <button type="button" className="btn btn-primary" onClick={() => setStep(step + 1)}>Next: {STEPS[step + 1]}</button>
            ) : !d.done ? (
              <button type="button" className={`btn ${choice === "on" && highs ? "btn-danger" : "btn-primary"}`} disabled={choice === "on" && !d.canTurnOn} onClick={() => d.install(choice === "on")}>
                {choice === "on" ? "Install and turn on" : "Install, keep it off"}
              </button>
            ) : null}
          </div>
        </section>
      </div>
    </Shell>
  );
}
