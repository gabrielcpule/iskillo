// VARIANT C "Home section": no separate report. Home opens with a "Your setup check" checklist
// at the top; detection runs inline and each item expands in place to show its fix.
import { useState } from "react";
import { Shell } from "../../Shell";
import { PROJECTS, counts, harnessName } from "../../fixtures";
import { HarnessShape, SevIcon } from "../../ui";
import { DETECT_STEPS, HomeBase, sortedFindings, useDetection, useFixes } from "./common";
import "./firstrun.css";
import "./firstrunC.css";

export function FirstRunC() {
  const det = useDetection(300);
  const fx = useFixes();
  const [open, setOpen] = useState<string | null>(null);
  const [hidden, setHidden] = useState(false);
  const done = sortedFindings.filter((f) => fx.get(f) !== "open").length;

  const section = hidden ? (
    <p className="frc-hidden">Setup check hidden. <button type="button" className="frc-link" onClick={() => setHidden(false)}>Show it</button></p>
  ) : (
    <section className="frc" aria-labelledby="frc-title">
      <div className="frc-head">
        <div>
          <h2 id="frc-title">Your setup check</h2>
          {det.done ? (
            <p className="muted">
              Read {counts.skills} Skills, {counts.mcp} MCP Servers and {counts.plugins} Plugins across 3 AI tools and {PROJECTS.length} Projects. Nothing was changed.
            </p>
          ) : (
            <p className="frc-running" role="status"><span className="frc-spin" aria-hidden="true" />{DETECT_STEPS[Math.min(det.n, DETECT_STEPS.length - 1)]}</p>
          )}
        </div>
        {det.done && (
          <div className="frc-meter" aria-label={`${done} of ${sortedFindings.length} handled`}>
            <svg width="44" height="44" viewBox="0 0 44 44" aria-hidden="true">
              <circle cx="22" cy="22" r="18" fill="none" stroke="var(--line)" strokeWidth="5" />
              <circle cx="22" cy="22" r="18" fill="none" stroke="var(--on)" strokeWidth="5" strokeDasharray={`${(done / sortedFindings.length) * 113} 113`} transform="rotate(-90 22 22)" strokeLinecap="round" />
            </svg>
            <span><b>{done} of {sortedFindings.length}</b> handled</span>
          </div>
        )}
      </div>

      {det.done && (
        <ul className="frc-list">
          {sortedFindings.map((f) => {
            const st = fx.get(f);
            const isOpen = open === f.id && st === "open";
            return (
              <li key={f.id} className={`frc-item is-${st} is-${f.severity}`}>
                <button type="button" className="frc-row" aria-expanded={isOpen} onClick={() => setOpen(isOpen ? null : f.id)} disabled={st !== "open"}>
                  <span className="frc-box" aria-hidden="true">{st === "fixed" ? "✓" : st === "skipped" ? "–" : <SevIcon level={f.severity} />}</span>
                  <span className="frc-title">{f.title}</span>
                  <span className="frc-tools">{f.harnesses.map((h) => (<HarnessShape key={h} id={h} />))}<span className="sr-only">{f.harnesses.map(harnessName).join(", ")}</span></span>
                  <span className="frc-status">{st === "fixed" ? "Fixed" : st === "skipped" ? "Skipped" : f.fix ? "Can fix" : "Info"}</span>
                </button>
                {st === "skipped" && <button type="button" className="frc-link frc-undo" onClick={() => fx.reopen(f)}>Undo skip</button>}
                {isOpen && (
                  <div className="frc-body">
                    <p>{f.detail}</p>
                    {f.fix && (
                      <>
                        <p className="frc-will"><b>{f.fix.label}</b> will:</p>
                        <ul>{f.fix.preview.map((p) => (<li key={p}>{p}</li>))}</ul>
                      </>
                    )}
                    <div className="frc-act">
                      {f.fix ? <button type="button" className="btn btn-primary btn-sm" onClick={() => { fx.apply(f); setOpen(null); }}>Make this change</button> : f.link ? <button type="button" className="btn btn-sm">{f.link}</button> : null}
                      <button type="button" className="btn btn-sm btn-quiet" onClick={() => { fx.skip(f); setOpen(null); }}>{f.fix ? "Skip" : "Mark as seen"}</button>
                    </div>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {det.done && (
        <div className="frc-foot">
          <button type="button" className="frc-link" onClick={det.replay}>Check again</button>
          <button type="button" className="frc-link" onClick={() => setHidden(true)}>Hide until something new comes up</button>
        </div>
      )}
    </section>
  );

  return (
    <Shell active="home">
      <HomeBase setupSlot={section} />
    </Shell>
  );
}
