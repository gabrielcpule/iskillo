// Variant B, stepped page: Where → Which AI tools → Review the plan. Replaces the Safety Check page in place.
import { useEffect, useId, useRef, useState } from 'react';
import { HARNESSES, TOP_PROJECTS, childrenOf, project, HIDDEN_MISSING } from '../fixtures';
import { CompatBadge, HarnessName, SharingTag, TurnOnChoice } from '../ui';
import type { InstallApi } from './model';
import { Blockers, SharingChoice, StepIcon, installLabel } from './parts';
import { Done } from './Done';

export const name = 'Stepped page';

const STEPS = ['Where', 'Which AI tools', 'Review'];

export function InstallB({ api, onClose, onOpenDetail }: { api: InstallApi; onClose: () => void; onOpenDetail: () => void }) {
  const [step, setStep] = useState(0);
  const headRef = useRef<HTMLHeadingElement>(null);
  const radioName = useId();
  const c = api.choices;
  const isProject = c.scope !== 'global';

  useEffect(() => headRef.current?.focus(), [step, api.done]);

  if (api.done)
    return (
      <section className="page wizard">
        <h2 className="page-title" tabIndex={-1} ref={headRef}>
          Installed
        </h2>
        <Done api={api} onOpenDetail={onOpenDetail} />
      </section>
    );

  const steps = api.plan.steps;
  const byHarness = HARNESSES.map((h) => ({ h, rows: steps.filter((s) => s.harness === h.id) }));
  const general = steps.filter((s) => !s.harness);

  return (
    <section className="page wizard" aria-labelledby="wiz-title">
      <button className="link-back" onClick={step === 0 ? onClose : () => setStep(step - 1)}>
        ← {step === 0 ? 'Back to Safety Check' : `Back to ${STEPS[step - 1]}`}
      </button>
      <ol className="stepper" aria-label="Install steps">
        {STEPS.map((s, i) => (
          <li key={s} className={i === step ? 'is-current' : i < step ? 'is-done' : ''} aria-current={i === step ? 'step' : undefined}>
            <span className="stepper-n">{i + 1}</span> {s}
          </li>
        ))}
      </ol>
      <h2 id="wiz-title" className="page-title" tabIndex={-1} ref={headRef}>
        {step === 0 && `Where should ${api.entry.name} apply?`}
        {step === 1 && 'Which AI tools get it?'}
        {step === 2 && 'Here’s what iskillo will do'}
      </h2>

      {step === 0 && (
        <fieldset className="scope-cards">
          <legend className="sr-only">Scope</legend>
          <label className={`scope-card ${c.scope === 'global' ? 'is-on' : ''}`}>
            <input type="radio" name={radioName} checked={c.scope === 'global'} onChange={() => api.setScope('global')} />
            <span>
              <strong>Everywhere</strong>
              <span className="hint">Every Project you open with these AI tools.</span>
            </span>
          </label>
          <p className="scope-or">Or just one Project, most recent first</p>
          {TOP_PROJECTS.map((p) => (
            <div key={p.id} className="scope-group">
              <label className={`scope-card ${c.scope === p.id ? 'is-on' : ''}`}>
                <input type="radio" name={radioName} checked={c.scope === p.id} onChange={() => api.setScope(p.id)} />
                <span>
                  <strong>{p.name}</strong>
                  <code className="path">{p.path}</code>
                </span>
                <span className="when">{p.lastUsed}</span>
              </label>
              {childrenOf(p.id).map((w) => (
                <label key={w.id} className={`scope-card scope-child ${c.scope === w.id ? 'is-on' : ''}`}>
                  <input type="radio" name={radioName} checked={c.scope === w.id} onChange={() => api.setScope(w.id)} />
                  <span>
                    <strong>{w.name}</strong> <span className="hint">worktree</span>
                  </span>
                  <span className="when">{w.lastUsed}</span>
                </label>
              ))}
            </div>
          ))}
          {HIDDEN_MISSING > 0 && <p className="hint">{HIDDEN_MISSING} Project folder no longer exists, so it’s hidden.</p>}
        </fieldset>
      )}

      {step === 1 && (
        <ul className="wiz-targets">
          {HARNESSES.map((h) => {
            const compat = api.entry.compat[h.id];
            const unsupported = compat.level === 'unsupported';
            const cid = `wb-${h.id}`;
            return (
              <li key={h.id} className={`wiz-target ${unsupported ? 'is-unsupported' : ''}`} data-h={h.id}>
                <div className="wiz-target-head">
                  <input
                    id={cid}
                    type="checkbox"
                    checked={c.targets[h.id] && !unsupported}
                    disabled={unsupported}
                    onChange={(e) => api.setTarget(h.id, e.target.checked)}
                  />
                  <label htmlFor={cid}>
                    <HarnessName id={h.id} />
                  </label>
                  <CompatBadge compat={compat} short />
                </div>
                {compat.level !== 'works' && <p className="target-why">{compat.why}</p>}
                {isProject && c.targets[h.id] && !unsupported && (
                  <div className="wiz-sharing">
                    <p className="hint">Who gets this setting for {project(c.scope).name}?</p>
                    <SharingChoice api={api} id={h.id} />
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {step === 2 && (
        <div className="review">
          <p className="lede">
            {api.entry.kind} from <code className="path">{api.entry.source}</code>, {isProject ? `for ${project(c.scope).name}` : 'everywhere'}.
          </p>
          <table className="review-table">
            <caption className="sr-only">Planned changes per AI tool</caption>
            <thead>
              <tr>
                <th scope="col">AI tool</th>
                <th scope="col">What changes</th>
                <th scope="col">File</th>
              </tr>
            </thead>
            <tbody>
              {general.map((s, i) => (
                <tr key={`g${i}`}>
                  <th scope="row">Library</th>
                  <td>
                    <StepIcon tone={s.tone} /> {s.text}
                  </td>
                  <td>{s.file && <code>{s.file}</code>}</td>
                </tr>
              ))}
              {byHarness.map(({ h, rows }) =>
                rows.map((s, i) => (
                  <tr key={h.id + i} className={i === 0 ? 'row-first' : ''}>
                    {i === 0 && (
                      <th scope="rowgroup" rowSpan={rows.length}>
                        <HarnessName id={h.id} />
                      </th>
                    )}
                    <td>
                      <StepIcon tone={s.tone} /> {s.text}
                    </td>
                    <td>
                      {s.file && <code>{s.file}</code>} {s.sharing && <SharingTag sharing={s.sharing} />}
                    </td>
                  </tr>
                )),
              )}
            </tbody>
          </table>
          <p className="hint">Every file is backed up before it changes, and you can undo from Activity.</p>
          <TurnOnChoice
            entry={api.entry}
            high={api.high}
            turnOnNow={c.turnOnNow}
            riskAck={c.riskAck}
            setTurnOnNow={api.setTurnOnNow}
            setRiskAck={api.setRiskAck}
          />
        </div>
      )}

      {step > 0 && <Blockers items={api.plan.blockers} />}
      <div className="actions actions-page">
        {step < 2 ? (
          <button className="btn btn-primary" onClick={() => setStep(step + 1)} disabled={step === 1 && api.plan.blockers.length > 0}>
            Next: {STEPS[step + 1]}
          </button>
        ) : (
          <button className="btn btn-primary" disabled={api.plan.blockers.length > 0} onClick={api.install}>
            {installLabel(api)}
          </button>
        )}
      </div>
    </section>
  );
}
