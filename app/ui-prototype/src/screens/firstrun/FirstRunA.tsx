// VARIANT A "Full-page report": first launch lands on a dedicated report page.
// Detection runs as a checklist, then a per-AI-tool inventory table, then the Findings with inline fixes.
import { useState } from "react";
import { Shell } from "../../Shell";
import { HARNESSES, ITEMS, harnessName } from "../../fixtures";
import { HarnessShape, Severity } from "../../ui";
import { DETECT_STEPS, sortedFindings, useDetection, useFixes } from "./common";
import "./firstrun.css";
import "./firstrunA.css";

export function FirstRunA() {
  const det = useDetection();
  const fx = useFixes();
  const [openFix, setOpenFix] = useState<string | null>(null);
  const fixable = sortedFindings.filter((f) => f.fix);

  const kinds = [
    { k: "skill", label: "Skills" },
    { k: "mcp", label: "MCP Servers" },
    { k: "plugin", label: "Plugins" },
  ] as const;

  return (
    <Shell active="home">
      <div className="fra">
        <header className="fra-head">
          <h1>Your setup, checked</h1>
          <p className="fra-lede">iskillo looked at your AI tools and read their settings. <b>Nothing has been changed.</b> Each fix below asks first and saves a backup.</p>
        </header>

        <ol className="fra-detect" aria-label="What iskillo checked">
          {DETECT_STEPS.map((s, i) => (
            <li key={s} className={i < det.n ? "is-done" : i === det.n ? "is-now" : ""}>
              <span className="fra-tick" aria-hidden="true" />
              {s}
            </li>
          ))}
        </ol>

        {det.done && (
          <div className="fra-report">
            <section aria-labelledby="fra-inv">
              <h2 id="fra-inv">What each AI tool loads</h2>
              <table className="fra-table">
                <thead>
                  <tr>
                    <th>AI tool</th>
                    {kinds.map((k) => (<th key={k.k}>{k.label}</th>))}
                  </tr>
                </thead>
                <tbody>
                  {HARNESSES.map((h) => (
                    <tr key={h.id}>
                      <th scope="row"><span className="hlabel"><HarnessShape id={h.id} size={13} />{h.name}</span></th>
                      {kinds.map((k) => {
                        const avail = ITEMS.filter((i) => i.kind === k.k && i.global[h.id] !== null);
                        const on = avail.filter((i) => i.global[h.id]).length;
                        return (
                          <td key={k.k}>
                            {avail.length ? (
                              <>
                                <b>{on} on</b>
                                {avail.length - on > 0 && <span className="muted">, {avail.length - on} off</span>}
                                {h.id === "opencode" && k.k === "skill" && <span className="fra-dupe">57 seen twice</span>}
                              </>
                            ) : (
                              <span className="muted">None</span>
                            )}
                          </td>
                        );
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="muted fra-note">Also: 3 Bundles (headroom, RTK, graphify), 4 Projects. Continue and Kiro are installed but not supported yet.</p>
            </section>

            <section aria-labelledby="fra-look">
              <div className="fra-look-head">
                <h2 id="fra-look">Worth a look</h2>
                <span className="muted">{fx.remaining.length} of {sortedFindings.length} left, {fixable.filter((f) => fx.get(f) === "open").length} can be fixed here</span>
              </div>
              <ul className="fra-findings">
                {sortedFindings.map((f) => {
                  const st = fx.get(f);
                  const isOpen = openFix === f.id && st === "open";
                  return (
                    <li key={f.id} className={`fra-f is-${f.severity} is-${st}`}>
                      <div className="fra-f-main">
                        <Severity level={f.severity} />
                        <div>
                          <h3>{f.title}</h3>
                          {st === "open" && <p>{f.detail}</p>}
                          <p className="fra-f-tools">{f.harnesses.map((h) => (<span key={h} className="hlabel"><HarnessShape id={h} />{harnessName(h)}</span>))}</p>
                        </div>
                        <div className="fra-f-act">
                          {st === "fixed" && <span className="fra-state is-fixed">Fixed</span>}
                          {st === "skipped" && <><span className="fra-state">Skipped</span><button type="button" className="btn btn-sm btn-quiet" onClick={() => fx.reopen(f)}>Show again</button></>}
                          {st === "open" && f.fix && !isOpen && <button type="button" className="btn btn-sm" onClick={() => setOpenFix(f.id)}>Fix this</button>}
                          {st === "open" && !f.fix && f.link && <button type="button" className="btn btn-sm btn-quiet">{f.link}</button>}
                          {st === "open" && !isOpen && <button type="button" className="btn btn-sm btn-quiet" onClick={() => fx.skip(f)}>Skip</button>}
                        </div>
                      </div>
                      {isOpen && f.fix && (
                        <div className="fra-preview">
                          <p><b>{f.fix.label}.</b> This will:</p>
                          <ul>{f.fix.preview.map((p) => (<li key={p}>{p}</li>))}</ul>
                          <p className="muted">File: <span className="mono">{f.fix.file}</span></p>
                          <div className="fra-preview-act">
                            <button type="button" className="btn btn-primary btn-sm" onClick={() => { fx.apply(f); setOpenFix(null); }}>Make this change</button>
                            <button type="button" className="btn btn-sm btn-quiet" onClick={() => setOpenFix(null)}>Not now</button>
                          </div>
                        </div>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>

            <footer className="fra-foot">
              <button type="button" className="btn btn-primary">Go to Home</button>
              <span className="muted">Skipped items stay on Home. Run Check my setup again from Home at any time.</span>
            </footer>
          </div>
        )}
      </div>
    </Shell>
  );
}
