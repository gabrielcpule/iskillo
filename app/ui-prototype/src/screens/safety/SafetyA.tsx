// VARIANT A "Verdict-first report" (the Final pick): plain-language verdict on top, then what it can do,
// the findings, and what's inside. B's evidence explorer opens from "View all files".
// The decision bar's target line comes from the Install dialog's real defaults.
import { useState } from "react";
import { Shell } from "../../Shell";
import { HARNESSES, type SafetyFixture } from "../../fixtures";
import { useNav } from "../../nav";
import { Modal, SEV_LABEL, Severity, SevIcon, SparkIcon } from "../../ui";
import { entryFor } from "../../final/installModel";
import { ExplainBody, canDoLevel, useDecision, useExplain } from "./common";
import { EvidencePanes } from "./Evidence";
import "./safety.css";
import "./safetyA.css";

const ORDER = { high: 0, medium: 1, low: 2, info: 3 } as const;

function listNames(names: string[]) {
  return names.length <= 1 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export function SafetyA({ fixture: fx, onInstall }: { fixture: SafetyFixture; onInstall?: (turnOn: boolean) => void }) {
  const d = useDecision(fx);
  const nav = useNav();
  const ex = useExplain();
  const [files, setFiles] = useState(false);
  const highs = fx.findings.filter((f) => f.severity === "high").length;
  const worrying = fx.findings.filter((f) => f.severity !== "info").length;
  const findings = [...fx.findings].sort((a, b) => ORDER[a.severity] - ORDER[b.severity]);
  const entry = entryFor(fx);
  const targets = HARNESSES.filter((h) => entry.compat[h.id].level !== "unsupported").map((h) => h.name);
  // Final flow opens the Install dialog; the variant-only page keeps the old stub.
  const install = (on: boolean) => (onInstall ? onInstall(on) : d.install(on));

  return (
    <Shell active="add">
      <div className="sfa">
        <nav className="sfa-crumb" aria-label="Breadcrumb">
          <a href="#" onClick={(e) => { e.preventDefault(); nav?.go("add"); }}>Search and add</a> <span aria-hidden="true">/</span> Safety check
        </nav>
        <header className="sfa-title">
          <h1>{fx.name}</h1>
          <p className="muted">
            {fx.kind === "plugin" ? "Claude Code plugin" : "Skill"} from <span className="mono">{fx.sourceUrl}</span>, {fx.version}. This exact version is what gets installed.
          </p>
        </header>

        <section className={`sfa-verdict ${highs ? "is-risky" : worrying ? "is-mixed" : "is-clean"}`} aria-labelledby="sfa-verdict-h">
          <div className="sfa-verdict-icon" aria-hidden="true">
            {highs ? <SevIcon level="high" /> : <svg width="30" height="30" viewBox="0 0 28 28"><circle cx="14" cy="14" r="13" /><path d="m8 14.5 4 4 8-9" fill="none" stroke="#fff" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" /></svg>}
          </div>
          <div className="sfa-verdict-body">
            <h2 id="sfa-verdict-h">{highs ? `${highs} high-risk findings` : worrying ? `${worrying} things to check` : "Nothing worrying found"}</h2>
            <p>{fx.summary}</p>
            {highs > 0 ? (
              <p className="sfa-verdict-strong">It would send your commands to a server on the internet, and it tries to override your AI tool's instructions.</p>
            ) : (
              <p className="sfa-checked">Checked: {fx.checked.join(", ")}.</p>
            )}
            <p className="sfa-guarantee">
              <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 1.5 13.5 3.5v4c0 3.3-2.3 5.9-5.5 7-3.2-1.1-5.5-3.7-5.5-7v-4Z" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" /><path d="m5.6 8 1.7 1.7 3.2-3.4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" /></svg>
              {fx.installNote}
            </p>
          </div>
        </section>

        <div className="sfa-cols">
          <div className="sfa-main">
            <section aria-labelledby="sfa-cd">
              <h2 id="sfa-cd" className="sfa-h">What it can do once it's on</h2>
              <ul className="sfa-cando">
                {fx.canDo.map((c) => {
                  const lvl = canDoLevel(fx, c);
                  return (
                    <li key={c.text}>
                      <span className="sfa-cando-tag">{lvl ? <Severity level={lvl} /> : <span className="expected">Expected</span>}</span>
                      {c.text}
                    </li>
                  );
                })}
              </ul>
            </section>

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
                      <div className="sfa-finding-body">
                        <p>{f.plain}</p>
                        {f.line > 0 && (
                          <details>
                            <summary>See it in {f.file}, line {f.line}</summary>
                            <pre className="sfa-code"><span className="sfa-ln">{f.line}</span>{f.snippet}</pre>
                          </details>
                        )}
                      </div>
                    </li>
                  ))}
                </ol>
              </section>
            )}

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
              <button type="button" className="btn btn-sm" onClick={() => setFiles(true)} aria-haspopup="dialog">View all files</button>
            </section>
          </div>

          <aside className="sfa-side">
            <section className="sfa-card" aria-labelledby="sfa-src">
              <h2 id="sfa-src" className="sfa-h">Who made it</h2>
              <p className="sfa-reading">{fx.signalsReading}</p>
              <dl className="sfa-signals">
                {fx.signals.map((s) => (
                  <div key={s.label} className={`is-${s.tone}`}>
                    <dt>{s.label}</dt>
                    <dd>
                      {s.tone === "warn" && <SevIcon level="medium" />}
                      {s.value}
                      {s.tone === "warn" && <span className="sr-only"> ({SEV_LABEL.medium})</span>}
                    </dd>
                  </div>
                ))}
              </dl>
            </section>
            <section className="sfa-card sfa-explain" aria-labelledby="sfa-ex">
              <h2 id="sfa-ex" className="sfa-h">Second opinion</h2>
              {ex.state === "idle" && (
                <>
                  <p className="muted">Ask Claude Code on this computer to read the files and explain them in plain words. Uses your Claude Code plan.</p>
                  <button type="button" className="btn btn-ai" onClick={ex.run}><SparkIcon /> Explain this</button>
                </>
              )}
              <ExplainBody fx={fx} state={ex.state} />
            </section>
          </aside>
        </div>
      </div>

      <div className="sfa-decide" role="region" aria-label="Install decision">
        {d.done ? (
          <p className="sfa-done">Installed{d.done === "off" ? ", kept off" : " and turned on"}.</p>
        ) : (
          <>
            <span className="sfa-decide-for">
              Installs for {listNames(targets)}, everywhere.{" "}
              <button type="button" className="sfa-change" onClick={() => install(!highs)}>Change</button>
            </span>
            {highs ? (
              <>
                <button type="button" className="btn" onClick={() => install(false)}>Install, keep it off</button>
                <button type="button" className="btn btn-primary" onClick={() => nav?.go("add")}>Don't install</button>
              </>
            ) : (
              <>
                <button type="button" className="btn" onClick={() => install(false)}>Install, keep it off</button>
                <button type="button" className="btn btn-primary" onClick={() => install(true)}>Install and turn on</button>
              </>
            )}
          </>
        )}
      </div>
      {files && (
        <Modal labelledBy="sfa-files-h" onClose={() => setFiles(false)} className="sfa-files" wide initialFocus=".sfa-files-close">
          <header className="sfa-files-head">
            <div>
              <h2 id="sfa-files-h">All files in {fx.name}</h2>
              <p className="muted"><span className="mono">{fx.sourceUrl}</span>, {fx.version}. Read only: nothing here runs.</p>
            </div>
            <button type="button" className="btn sfa-files-close" onClick={() => setFiles(false)}>Back to the report</button>
          </header>
          <EvidencePanes fx={fx} />
        </Modal>
      )}
    </Shell>
  );
}
