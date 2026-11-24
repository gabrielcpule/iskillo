// FINAL Install dialog (install-detail variant A, "Single sheet"): AI tool checkboxes, Where, Turn on now,
// and a live "What will happen" list. "Show files" expands variant B's review table
// (AI tool / what changes / file / who gets it).
import { useEffect, useId, useRef, useState } from "react";
import { HARNESSES, HARNESS_META, PROJECTS, harnessName, type HarnessId, type SafetyFixture } from "../fixtures";
import { useNav } from "../nav";
import { useStore } from "../store";
import { HarnessLabel, StorageTag, Switch } from "../ui";
import { entryFor, itemFromInstall, tickedHarnesses, useInstall, type PlanStep } from "./installModel";
import type { Compat } from "./itemFacts";
import "./final.css";

function CompatBadge({ c }: { c: Compat }) {
  return <span className={`compat compat-${c.level}`}>{{ works: "Works", partial: "Partly works", unsupported: "Doesn't work" }[c.level]}</span>;
}

const ICON: Record<PlanStep["tone"], string> = { add: "+", on: "●", off: "○", note: "–", warn: "!" };

export function InstallDialog({ fx, wantOn, riskAck, onClose }: { fx: SafetyFixture; wantOn: boolean; riskAck: boolean; onClose: () => void }) {
  const [entry] = useState(() => entryFor(fx));
  const api = useInstall(entry, wantOn, riskAck);
  const store = useStore();
  const nav = useNav();
  const scopeId = useId();
  const ackId = useId();
  const ref = useRef<HTMLDivElement>(null);
  const [done, setDone] = useState<null | { id: string; undo: () => void; where: string; on: boolean; harnesses: HarnessId[] }>(null);
  const c = api.c;
  const isProject = c.scope !== "global";
  const highs = fx.findings.filter((f) => f.severity === "high");

  useEffect(() => {
    ref.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const install = () => {
    const { item, projectOn } = itemFromInstall(entry, c);
    const ids = tickedHarnesses(entry, c);
    const where = isProject ? `in ${PROJECTS.find((p) => p.id === c.scope)!.name}` : "everywhere";
    const files = api.plan.steps.filter((s) => s.file).map((s) => s.file!);
    const undo = store.install(item, projectOn, `Installed ${item.name} ${where}${c.turnOnNow ? " and turned it on" : ", turned off"}.`, files, ids.map((h) => HARNESS_META[h].effectNote).join(" "));
    setDone({ id: item.id, undo, where, on: c.turnOnNow, harnesses: ids });
  };

  const general = api.plan.steps.filter((s) => !s.harness);
  const byHarness = HARNESSES.map((h) => ({ h, rows: api.plan.steps.filter((s) => s.harness === h.id) })).filter((g) => g.rows.length);
  const fileCount = new Set(api.plan.steps.filter((s) => s.file).map((s) => s.file)).size;

  return (
    <div className="frb-backdrop">
      <div className="fi" role="dialog" aria-modal="true" aria-labelledby="fi-title" tabIndex={-1} ref={ref}>
        <button type="button" className="frb-x" aria-label="Close" onClick={onClose}>×</button>
        {done ? (
          <div role="status">
            <h2 id="fi-title">{fx.name} is installed</h2>
            <p className="fi-lede">Installed {done.where}{done.on ? " and turned on." : ", turned off."}</p>
            <ul className="fi-effects">
              {done.harnesses.map((h) => (
                <li key={h}><HarnessLabel id={h} /> <span>{HARNESS_META[h].effectNote}</span></li>
              ))}
            </ul>
            <div className="frb-actions">
              <button type="button" className="btn btn-quiet fi-left" onClick={() => { done.undo(); setDone(null); }}>Undo install</button>
              <button type="button" className="btn" onClick={() => { onClose(); nav?.go("detail", { item: done.id }); }}>Open {fx.name}</button>
              <button type="button" className="btn btn-primary" onClick={() => { onClose(); nav?.go("setup", { highlight: done.id }); }}>See it in My setup</button>
            </div>
          </div>
        ) : (
          <>
            <h2 id="fi-title">Install {fx.name}</h2>
            <p className="fi-lede">{fx.kind === "plugin" ? "Claude Code Plugin" : "Skill"} from <span className="mono">{fx.sourceUrl}</span>, exactly as checked ({fx.version}).</p>

            <section className="fi-sec" aria-labelledby="fi-tools">
              <h3 id="fi-tools" className="fi-h">Which AI tools get it</h3>
              <ul className="fi-targets">
                {HARNESSES.map((h) => {
                  const compat = entry.compat[h.id];
                  const unsupported = compat.level === "unsupported";
                  const id = `fi-t-${h.id}`;
                  const m = HARNESS_META[h.id];
                  return (
                    <li key={h.id} className={`fi-target ${unsupported ? "is-unsupported" : ""}`}>
                      <div className="fi-target-row">
                        <input id={id} type="checkbox" className="check" checked={c.targets[h.id] && !unsupported} disabled={unsupported} onChange={(e) => api.setTarget(h.id, e.target.checked)} />
                        <label htmlFor={id} className="fi-target-name"><HarnessLabel id={h.id} /></label>
                        <CompatBadge c={compat} />
                      </div>
                      {compat.level !== "works" && <p className="fi-why">{compat.why}</p>}
                      {!unsupported && m.reads === "native" && !c.targets[h.id] && fx.kind === "skill" && (
                        <p className="fi-why">{h.name} reads your Library, so iskillo will turn it off there for you.</p>
                      )}
                      {isProject && c.targets[h.id] && !unsupported && (
                        <fieldset className="fi-share">
                          <legend className="sr-only">Who gets this setting in {h.name}</legend>
                          {(["just-me", "shared"] as const).map((v) => {
                            const disabled = v === "just-me" && !m.justMe;
                            return (
                              <label key={v} className={`fi-seg ${c.storage[h.id] === v ? "is-on" : ""} ${disabled ? "is-disabled" : ""}`}>
                                <input type="radio" name={`fi-share-${h.id}`} checked={c.storage[h.id] === v} disabled={disabled} onChange={() => api.setStorage(h.id, v)} />
                                {v === "just-me" ? "Just me" : "Shared via git"}
                              </label>
                            );
                          })}
                          {!m.justMe && <p className="fi-why fi-warn">Just me isn't possible here. {m.justMeWhy}</p>}
                          {m.justMe && c.storage[h.id] === "shared" && <p className="fi-why fi-warn">Teammates get this setting when they pull the Project.</p>}
                          {h.id === "codex" && c.storage[h.id] === "just-me" && <p className="fi-why">Saved in your own Codex settings, keyed to this Project, so nothing goes into git.</p>}
                        </fieldset>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>

            <section className="fi-sec fi-where">
              <label className="fi-h" htmlFor={scopeId}>Where</label>
              <select id={scopeId} className="select" value={c.scope} onChange={(e) => api.setScope(e.target.value)}>
                <option value="global">Everywhere</option>
                <optgroup label="Only in one Project">
                  {PROJECTS.map((p) => (<option key={p.id} value={p.id}>{p.name}</option>))}
                </optgroup>
              </select>
            </section>

            <section className={`fi-sec fi-turnon ${entry.high ? "is-risky" : ""}`}>
              <div className="fi-turnon-row">
                <div>
                  <b>Turn on right after installing</b>
                  <p className="fi-why">{entry.high ? "Off by default because the Safety Check found high risks. You can turn it on later from its page." : "Turn this off to install it and try it later."}</p>
                </div>
                <Switch on={c.turnOnNow} onChange={api.setTurnOnNow} label="Turn on right after installing" disabled={entry.high && !c.riskAck} />
              </div>
              {entry.high && (
                <label className="sfa-gate fi-ack" htmlFor={ackId}>
                  <input id={ackId} type="checkbox" className="check" checked={c.riskAck} onChange={(e) => api.setRiskAck(e.target.checked)} />
                  <span>I understand the risk. It {highs.map((f) => f.title.charAt(0).toLowerCase() + f.title.slice(1)).join(", and ")}.</span>
                </label>
              )}
            </section>

            <section className="fi-sec fi-what" aria-live="polite" aria-labelledby="fi-what-h">
              <h3 id="fi-what-h" className="fi-h">What will happen</h3>
              <ul className="fi-plan">
                {api.plan.steps.map((s, i) => (
                  <li key={i} className={`fi-step tone-${s.tone}`}>
                    <span className="fi-icon" aria-hidden="true">{ICON[s.tone]}</span>
                    <span>{s.harness && <b>{harnessName(s.harness)}: </b>}{s.text}{s.storage && <> <StorageTag storage={s.storage} /></>}</span>
                  </li>
                ))}
              </ul>
              <details className="fi-files">
                <summary>Show files ({fileCount}). Each one is backed up first, and you can undo.</summary>
                <table className="fi-review">
                  <caption className="sr-only">Planned changes per AI tool</caption>
                  <thead>
                    <tr><th scope="col">AI tool</th><th scope="col">What changes</th><th scope="col">File</th><th scope="col">Who gets it</th></tr>
                  </thead>
                  <tbody>
                    {general.map((s, i) => (
                      <tr key={`g${i}`}><th scope="row">Library</th><td>{s.text}</td><td>{s.file && <code>{s.file}</code>}</td><td>Just me</td></tr>
                    ))}
                    {byHarness.map(({ h, rows }) =>
                      rows.map((s, i) => (
                        <tr key={h.id + i} className={i === 0 ? "is-first" : ""}>
                          {i === 0 && <th scope="rowgroup" rowSpan={rows.length}><HarnessLabel id={h.id} /></th>}
                          <td>{s.text}</td>
                          <td>{s.file ? <code>{s.file}</code> : <span className="muted">No file</span>}</td>
                          <td>{s.file ? (s.storage ? <StorageTag storage={s.storage} /> : "Just me") : ""}</td>
                        </tr>
                      )),
                    )}
                  </tbody>
                </table>
              </details>
            </section>

            <div className="fi-blockers" aria-live="polite">
              {api.plan.blockers.map((b) => (<p key={b} className="fi-blocker">{b}</p>))}
            </div>
            <div className="frb-actions">
              <button type="button" className="btn btn-quiet" onClick={onClose}>Cancel</button>
              <button type="button" className={`btn ${c.turnOnNow && entry.high ? "btn-danger" : "btn-primary"}`} disabled={api.plan.blockers.length > 0} onClick={install}>
                {c.turnOnNow ? "Install and turn on" : "Install, turned off"}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
