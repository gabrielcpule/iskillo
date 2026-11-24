// FINAL Install dialog (install-detail variant A, "Single sheet"): Where, then which AI tools (with each
// tool's sharing choice), then Turn on now with the one risk gate, then a live "What will happen" that
// leads with the outcome. "Show steps and files" expands variant B's review table.
import { useId, useState } from "react";
import { HARNESSES, HARNESS_META, PROJECTS, type HarnessId, type SafetyFixture } from "../fixtures";
import { useNav } from "../nav";
import { useStore } from "../store";
import { HarnessLabel, Modal, StorageTag, Switch } from "../ui";
import { entryFor, itemFromInstall, outcome, tickedHarnesses, useInstall } from "./installModel";
import type { Compat } from "./itemFacts";
import "./final.css";

function CompatBadge({ c }: { c: Compat }) {
  return <span className={`compat compat-${c.level}`}>{{ works: "Works", partial: "Partly works", unsupported: "Doesn't work" }[c.level]}</span>;
}

export function InstallDialog({ fx, wantOn, onClose }: { fx: SafetyFixture; wantOn: boolean; onClose: () => void }) {
  const [entry] = useState(() => entryFor(fx));
  const api = useInstall(entry, wantOn);
  const store = useStore();
  const nav = useNav();
  const scopeId = useId();
  const ackId = useId();
  const [done, setDone] = useState<null | { id: string; entryId: number; where: string; on: boolean; harnesses: HarnessId[] }>(null);
  const c = api.c;
  const isProject = c.scope !== "global";
  const highs = fx.findings.filter((f) => f.severity === "high");

  const install = () => {
    const { item, projectOn } = itemFromInstall(entry, c);
    const ids = tickedHarnesses(entry, c);
    const where = isProject ? `in ${PROJECTS.find((p) => p.id === c.scope)!.name}` : "everywhere";
    const files = api.plan.steps.filter((s) => s.file).map((s) => s.file!);
    const entryId = store.install(item, projectOn, `Installed ${item.name} ${where}${c.turnOnNow ? " and turned it on" : ", kept off"}.`, files, ids.map((h) => HARNESS_META[h].effectNote).join(" "));
    setDone({ id: item.id, entryId, where, on: c.turnOnNow, harnesses: ids });
  };

  const general = api.plan.steps.filter((s) => !s.harness);
  const byHarness = HARNESSES.map((h) => ({ h, rows: api.plan.steps.filter((s) => s.harness === h.id) })).filter((g) => g.rows.length);
  const fileCount = new Set(api.plan.steps.filter((s) => s.file).map((s) => s.file)).size;

  return (
    <Modal labelledBy="fi-title" onClose={onClose} className="fi">
      <button type="button" className="frb-x" aria-label="Close" onClick={onClose}>×</button>
      {done ? (
        <div role="status">
          <h2 id="fi-title">{fx.name} is installed</h2>
          <p className="fi-lede">Installed {done.where}{done.on ? " and turned on." : ", kept off."} Nothing ran while installing.</p>
          <ul className="fi-effects">
            {done.harnesses.map((h) => (
              <li key={h}><HarnessLabel id={h} /> <span>{HARNESS_META[h].effectNote}</span></li>
            ))}
          </ul>
          <div className="frb-actions">
            <button type="button" className="btn btn-quiet fi-left" onClick={() => { store.undo(done.entryId); setDone(null); }}>Undo install</button>
            <button type="button" className="btn" onClick={() => { onClose(); nav?.go("detail", { item: done.id }); }}>Open {fx.name}</button>
            <button type="button" className="btn btn-primary" onClick={() => { onClose(); nav?.go("setup", { highlight: done.id }); }}>See it in My setup</button>
          </div>
        </div>
      ) : (
        <>
          <h2 id="fi-title">Install {fx.name}</h2>
          <p className="fi-lede">{fx.kind === "plugin" ? "Claude Code plugin" : "Skill"} from <span className="mono">{fx.sourceUrl}</span>, exactly as checked.</p>

          <section className="fi-sec fi-where">
            <label className="fi-h" htmlFor={scopeId}>Where</label>
            <select id={scopeId} className="select" value={c.scope} onChange={(e) => api.setScope(e.target.value)}>
              <option value="global">Everywhere</option>
              <optgroup label="Only in one project">
                {PROJECTS.map((p) => (<option key={p.id} value={p.id}>{p.name}</option>))}
              </optgroup>
            </select>
          </section>

          <section className="fi-sec" aria-labelledby="fi-tools">
            <h3 id="fi-tools" className="fi-h">Which AI tools get it</h3>
            <ul className="fi-targets">
              {HARNESSES.map((h) => {
                const compat = entry.compat[h.id];
                const unsupported = compat.level === "unsupported";
                const id = `fi-t-${h.id}`;
                const m = HARNESS_META[h.id];
                const ticked = c.targets[h.id] && !unsupported;
                return (
                  <li key={h.id} className={`fi-target ${unsupported ? "is-unsupported" : ""}`}>
                    <div className="fi-target-row">
                      <input id={id} type="checkbox" className="check" checked={ticked} disabled={unsupported} onChange={(e) => api.setTarget(h.id, e.target.checked)} aria-describedby={`${id}-why`} />
                      <label htmlFor={id} className="fi-target-name"><HarnessLabel id={h.id} /></label>
                      <CompatBadge c={compat} />
                    </div>
                    <div id={`${id}-why`}>
                      {compat.level !== "works" && <p className="fi-why">{compat.why}</p>}
                      {!unsupported && m.reads === "native" && !c.targets[h.id] && fx.kind === "skill" && !(isProject && !m.justMe) && (
                        <p className="fi-why">{h.name} reads your library, so iskillo will turn it off there for you.</p>
                      )}
                      {isProject && !unsupported && !m.justMe && (
                        <p className="fi-why">
                          {h.name} can't keep a project setting to just you: it only reads settings from the project folder, which your team gets through git.{" "}
                          {ticked ? "This setting will be shared via git." : `Tick ${h.name} to share it with your team.`}
                        </p>
                      )}
                    </div>
                    {isProject && ticked && m.justMe && (
                      <fieldset className="fi-share">
                        <legend className="sr-only">Who gets this setting in {h.name}</legend>
                        {(["just-me", "shared"] as const).map((v) => (
                          <label key={v} className={`fi-seg ${c.storage[h.id] === v ? "is-on" : ""}`}>
                            <input type="radio" name={`fi-share-${h.id}`} checked={c.storage[h.id] === v} onChange={() => api.setStorage(h.id, v)} />
                            {v === "just-me" ? "Just me" : "Shared via git"}
                          </label>
                        ))}
                        {c.storage[h.id] === "shared" && <p className="fi-why fi-warn">Teammates get this setting when they pull the project.</p>}
                        {h.id === "codex" && c.storage[h.id] === "just-me" && <p className="fi-why">Saved in your own Codex settings, keyed to this project, so nothing goes into git.</p>}
                      </fieldset>
                    )}
                  </li>
                );
              })}
            </ul>
          </section>

          <section className={`fi-sec fi-turnon ${entry.high ? "is-risky" : ""}`}>
            <div className="fi-turnon-row">
              <div>
                <b>Turn on right after installing</b>
                <p className="fi-why">{entry.high ? "Off because the safety check found high risks. You can turn it on later from its page." : "Turn this off to install it and try it later."}</p>
              </div>
              <Switch on={c.turnOnNow} onChange={api.setTurnOnNow} label="Turn on right after installing" disabled={entry.high && !c.riskAck} />
            </div>
            {entry.high && (
              <label className="fi-ack" htmlFor={ackId}>
                <input id={ackId} type="checkbox" className="check" checked={c.riskAck} onChange={(e) => api.setRiskAck(e.target.checked)} />
                <span>I understand the risk and want the option to turn it on. {highs.map((f) => f.title).join(". ")}.</span>
              </label>
            )}
          </section>

          <section className="fi-sec fi-what" aria-live="polite" aria-labelledby="fi-what-h">
            <h3 id="fi-what-h" className="fi-h">What will happen</h3>
            <ul className="fi-outcome">
              {outcome(entry, c, api.plan.steps).map((t) => (<li key={t}>{t}</li>))}
            </ul>
            <p className="fi-guarantee">{fx.installNote}</p>
            <details className="fi-files">
              <summary>Show steps and files ({fileCount} files). Each one is backed up first, and you can undo.</summary>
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
              {c.turnOnNow ? "Install and turn on" : "Install, keep it off"}
            </button>
          </div>
        </>
      )}
    </Modal>
  );
}
