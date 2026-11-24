// VARIANT B "Modal walkthrough": a dialog over Home walks through detection, a summary,
// then one Finding per screen. Closing it leaves whatever is left on Home.
import { useEffect, useState } from "react";
import { Shell } from "../../Shell";
import { PROJECTS, UNSUPPORTED_HARNESSES, counts, harnessName } from "../../fixtures";
import { HarnessShape, Modal, SEV_LABEL, Severity, type SevLevel } from "../../ui";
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
    if (p === "closed") {
      onClosed?.();
      // The dialog opened on its own, so there's no trigger to return to: land on the results.
      setTimeout(() => document.querySelector<HTMLElement>("#frb-left-h, #frb-status-h")?.focus(), 30);
    }
  };
  const [idx, setIdx] = useState(0);

  useEffect(() => {
    if (det.done && phase === "detect") setPhaseRaw("summary");
  }, [det.done, phase]);
  // Each step replaces the dialog's content, so move focus back to the dialog for screen readers.
  useEffect(() => {
    document.querySelector<HTMLElement>(".frb-dialog")?.focus();
  }, [phase, idx]);
  const bySev = (["high", "medium", "low", "info"] as SevLevel[]).map((l) => ({ l, n: sortedFindings.filter((x) => x.severity === l).length })).filter((x) => x.n);

  const f = sortedFindings[idx];
  const next = () => (idx + 1 < sortedFindings.length ? setIdx(idx + 1) : setPhase("done"));
  const fixed = sortedFindings.filter((x) => fx.get(x) === "fixed").length;
  const skipped = sortedFindings.filter((x) => fx.get(x) === "skipped").length;
  const left = sortedFindings.filter((x) => fx.get(x) !== "fixed");

  return (
    <>
      <Shell active="home" dimmed={phase !== "closed"}>
        <HomeBase
          compact={!!fixes}
          setupSlot={
            phase === "closed" ? (
              <>
              {left.length > 0 ? (
              <section className="frb-left" aria-labelledby="frb-left-h">
                <h2 id="frb-left-h" tabIndex={-1}>Your setup check: {left.length} left</h2>
                <ul>
                  {left.map((x) => (<li key={x.id}><Severity level={x.severity} /><span>{x.title}</span></li>))}
                </ul>
                <button type="button" className="btn btn-sm" onClick={() => { setIdx(sortedFindings.indexOf(left[0])); setPhase("walk"); }}>Go through them</button>
              </section>
              ) : (
                <p className="frb-alldone">Your setup check is done. Nothing left to look at.</p>
              )}
              <section className="frb-status" aria-labelledby="frb-status-h">
                <div className="frb-status-head">
                  <h2 id="frb-status-h" tabIndex={-1}>What each AI tool loads</h2>
                  <span className="muted">Everywhere settings. Also {counts.bundles} bundles and {PROJECTS.length} projects. {UNSUPPORTED_HARNESSES.join(" and ")} are installed but not supported yet.</span>
                </div>
                <ToolStatusTable compact withVersions dupesFixed={fx.get(sortedFindings.find((x) => x.id === "dupes")!) === "fixed"} />
              </section>
              </>
            ) : null
          }
        />
      </Shell>

      {phase !== "closed" && (
        <Modal labelledBy="frb-title" onClose={() => setPhase("closed")} className="frb-dialog">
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
                  Also {counts.bundles} bundles (headroom, RTK, graphify) and {PROJECTS.length} projects, with worktrees grouped and 1 missing folder hidden. {UNSUPPORTED_HARNESSES.join(" and ")} are installed but not supported yet.
                </p>
                <div className="frb-callout">
                  <p className="frb-sevs">
                    <b>{sortedFindings.length} findings</b>
                    {bySev.map((x) => (<Severity key={x.l} level={x.l}>{x.n} {SEV_LABEL[x.l].toLowerCase()}</Severity>))}
                  </p>
                  <p>{sortedFindings.filter((x) => x.fix).length} can be fixed here, one at a time. Each fix shows what it changes, saves a backup, and can be undone in Activity.</p>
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
                {f.path && <p className="frb-path mono">{f.path}</p>}
                <p className="frb-tools">{f.harnesses.map((h) => (<span key={h} className="hlabel"><HarnessShape id={h} />{harnessName(h)}</span>))}</p>
                {f.fix && (
                  <div className="frb-change">
                    <p><b>If you fix it:</b> {f.fix.outcome}</p>
                    {f.fix.outcome ? (
                      <details>
                        <summary>Show steps</summary>
                        <ul>{f.fix.preview.map((p) => (<li key={p}>{p}</li>))}</ul>
                      </details>
                    ) : (
                      <ul>{f.fix.preview.map((p) => (<li key={p}>{p}</li>))}</ul>
                    )}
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
        </Modal>
      )}
    </>
  );
}
