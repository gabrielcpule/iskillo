// VARIANT B "Modal walkthrough": a dialog over Home walks through detection, a summary,
// then one Finding per screen. Closing it leaves whatever is left on Home.
import { useEffect, useRef, useState } from "react";
import { Shell } from "../../Shell";
import { PROJECTS, UNSUPPORTED_HARNESSES, counts, harnessName } from "../../fixtures";
import { HarnessShape, Severity } from "../../ui";
import { DETECT_STEPS, HomeBase, ToolStatusTable, sortedFindings, useDetection, useFixes } from "./common";
import "./firstrun.css";
import "./firstrunB.css";

type Phase = "detect" | "summary" | "walk" | "done" | "closed";

// In the Final flow the parent owns the fix state (so it survives navigation) and remembers
// that the first-launch dialog was already seen.
export function FirstRunB({ fixes, startClosed, onClosed }: { fixes?: ReturnType<typeof useFixes>; startClosed?: boolean; onClosed?: () => void } = {}) {
  const det = useDetection(320);
  const ownFixes = useFixes();
  const fx = fixes ?? ownFixes;
  const [phase, setPhaseRaw] = useState<Phase>(startClosed ? "closed" : "detect");
  const setPhase = (p: Phase) => {
    setPhaseRaw(p);
    if (p === "closed") onClosed?.();
  };
  const [idx, setIdx] = useState(0);
  const dialogRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (det.done && phase === "detect") setPhaseRaw("summary");
  }, [det.done, phase]);
  useEffect(() => {
    dialogRef.current?.focus();
  }, [phase, idx]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setPhaseRaw((p) => { if (p !== "closed") onClosed?.(); return "closed"; });
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const f = sortedFindings[idx];
  const next = () => (idx + 1 < sortedFindings.length ? setIdx(idx + 1) : setPhase("done"));
  const fixed = sortedFindings.filter((x) => fx.get(x) === "fixed").length;
  const skipped = sortedFindings.filter((x) => fx.get(x) === "skipped").length;
  const left = sortedFindings.filter((x) => fx.get(x) !== "fixed");

  return (
    <>
      <Shell active="home" dimmed={phase !== "closed"}>
        <HomeBase
          setupSlot={
            phase === "closed" ? (
              <>
              <section className="frb-status" aria-labelledby="frb-status-h">
                <div className="frb-status-head">
                  <h2 id="frb-status-h">What each AI tool loads</h2>
                  <span className="muted">Everywhere settings. Also {counts.bundles} Bundles and {PROJECTS.length} Projects.</span>
                </div>
                <ToolStatusTable compact dupesFixed={fx.get(sortedFindings.find((x) => x.id === "dupes")!) === "fixed"} />
              </section>
              {left.length > 0 && (
              <section className="frb-left" aria-labelledby="frb-left-h">
                <h2 id="frb-left-h">{left.length} things from your setup check</h2>
                <ul>
                  {left.map((x) => (<li key={x.id}><Severity level={x.severity}>{x.title}</Severity></li>))}
                </ul>
                <button type="button" className="btn btn-sm" onClick={() => { setIdx(sortedFindings.indexOf(left[0])); setPhase("walk"); }}>Go through them</button>
              </section>
              )}
              </>
            ) : null
          }
        />
      </Shell>

      {phase !== "closed" && (
        <div className="frb-backdrop">
          <div className="frb-dialog" role="dialog" aria-modal="true" aria-labelledby="frb-title" tabIndex={-1} ref={dialogRef}>
            <button type="button" className="frb-x" aria-label="Close" onClick={() => setPhase("closed")}>×</button>

            {phase === "detect" && (
              <>
                <h2 id="frb-title">Looking at your AI tools</h2>
                <p className="muted">Reading settings only. Nothing will change.</p>
                <ul className="frb-detect">
                  {DETECT_STEPS.map((s, i) => (
                    <li key={s} className={i < det.n ? "is-done" : ""}>{s}</li>
                  ))}
                </ul>
              </>
            )}

            {phase === "summary" && (
              <>
                <h2 id="frb-title">Here's your setup</h2>
                <p className="muted frb-sub">What each AI tool loads everywhere, side by side.</p>
                <ToolStatusTable />
                <p className="frb-also">
                  Also {counts.bundles} Bundles (headroom, RTK, graphify) and {PROJECTS.length} Projects, with worktrees grouped and 1 missing folder hidden. {UNSUPPORTED_HARNESSES.join(" and ")} are installed but not supported yet.
                </p>
                <div className="frb-callout">
                  <p><b>{sortedFindings.length} things are worth a look.</b> {sortedFindings.filter((x) => x.fix).length} of them can be fixed here, one at a time. Each fix shows what it changes and saves a backup.</p>
                </div>
                <div className="frb-actions">
                  <button type="button" className="btn btn-quiet" onClick={() => setPhase("closed")}>Later</button>
                  <button type="button" className="btn btn-primary" onClick={() => { setIdx(0); setPhase("walk"); }}>Show me</button>
                </div>
              </>
            )}

            {phase === "walk" && f && (
              <>
                <div className="frb-progress" aria-label={`${idx + 1} of ${sortedFindings.length}`}>
                  {sortedFindings.map((x, i) => (
                    <span key={x.id} className={`frb-dot ${i === idx ? "is-now" : ""} is-${fx.get(x)}`} />
                  ))}
                  <span className="muted">{idx + 1} of {sortedFindings.length}</span>
                </div>
                <Severity level={f.severity} />
                <h2 id="frb-title" className="frb-ftitle">{f.title}</h2>
                <p className="frb-detail">{f.detail}</p>
                <p className="frb-tools">{f.harnesses.map((h) => (<span key={h} className="hlabel"><HarnessShape id={h} />{harnessName(h)}</span>))}</p>
                {f.fix && (
                  <div className="frb-change">
                    <p><b>If you fix it:</b></p>
                    <ul>{f.fix.preview.map((p) => (<li key={p}>{p}</li>))}</ul>
                  </div>
                )}
                <div className="frb-actions">
                  {idx > 0 && <button type="button" className="btn btn-quiet frb-back" onClick={() => setIdx(idx - 1)}>Back</button>}
                  <button type="button" className="btn" onClick={() => { fx.skip(f); next(); }}>{f.fix ? "Skip" : "Got it"}</button>
                  {f.fix && <button type="button" className="btn btn-primary" onClick={() => { fx.apply(f); next(); }}>{f.fix.label}</button>}
                </div>
              </>
            )}

            {phase === "done" && (
              <>
                <h2 id="frb-title">All set for now</h2>
                <p className="frb-detail">{fixed} fixed, {skipped} skipped. Anything you skipped stays on Home, and you can run Check my setup again from there.</p>
                <div className="frb-actions">
                  <button type="button" className="btn btn-primary" onClick={() => setPhase("closed")}>Go to Home</button>
                </div>
              </>
            )}
          </div>
        </div>
      )}
    </>
  );
}
