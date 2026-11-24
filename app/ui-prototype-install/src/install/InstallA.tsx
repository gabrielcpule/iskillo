// Variant A, single sheet: every choice on one dialog, with "What will happen" updating live underneath.
import { useId } from 'react';
import { HARNESSES } from '../fixtures';
import { CompatBadge, Dialog, HarnessName, ScopeSelect, TurnOnChoice } from '../ui';
import type { InstallApi } from './model';
import { Blockers, FilesList, PlanSentences, SharingChoice, installLabel } from './parts';
import { Done } from './Done';

export const name = 'Single sheet';

export function InstallA({ api, onClose, onOpenDetail }: { api: InstallApi; onClose: () => void; onOpenDetail: () => void }) {
  const scopeId = useId();
  const isProject = api.choices.scope !== 'global';
  const c = api.choices;
  return (
    <Dialog title={api.done ? 'Installed' : `Install ${api.entry.name}`} onClose={onClose}>
      {api.done ? (
        <Done api={api} onOpenDetail={onOpenDetail} />
      ) : (
        <div className="sheet">
          <section className="sheet-sec">
            <h3 className="sec-title">Which AI tools get it</h3>
            <ul className="target-list">
              {HARNESSES.map((h) => {
                const compat = api.entry.compat[h.id];
                const unsupported = compat.level === 'unsupported';
                const cid = `t-${h.id}`;
                return (
                  <li key={h.id} className={`target ${unsupported ? 'is-unsupported' : ''}`}>
                    <input
                      id={cid}
                      type="checkbox"
                      checked={c.targets[h.id] && !unsupported}
                      disabled={unsupported}
                      onChange={(e) => api.setTarget(h.id, e.target.checked)}
                    />
                    <label htmlFor={cid} className="target-main">
                      <HarnessName id={h.id} />
                      <CompatBadge compat={compat} short />
                    </label>
                    {compat.level !== 'works' && <p className="target-why">{compat.why}</p>}
                    {!unsupported && h.reads === 'native' && !c.targets[h.id] && api.entry.kind === 'Skill' && (
                      <p className="target-why">{h.name} reads your Library, so iskillo will turn it off there for you.</p>
                    )}
                    {isProject && c.targets[h.id] && !unsupported && <SharingChoice api={api} id={h.id} />}
                  </li>
                );
              })}
            </ul>
          </section>

          <section className="sheet-sec">
            <label className="sec-title" htmlFor={scopeId}>
              Where
            </label>
            <ScopeSelect id={scopeId} value={c.scope} onChange={api.setScope} />
          </section>

          <TurnOnChoice
            entry={api.entry}
            high={api.high}
            turnOnNow={c.turnOnNow}
            riskAck={c.riskAck}
            setTurnOnNow={api.setTurnOnNow}
            setRiskAck={api.setRiskAck}
          />

          <section className="sheet-sec what-happens" aria-live="polite">
            <h3 className="sec-title">What will happen</h3>
            <PlanSentences steps={api.plan.steps} />
            <FilesList steps={api.plan.steps} />
          </section>

          <Blockers items={api.plan.blockers} />
          <div className="actions">
            <button className="btn btn-quiet" onClick={onClose}>
              Cancel
            </button>
            <button className="btn btn-primary" disabled={api.plan.blockers.length > 0} onClick={api.install}>
              {installLabel(api)}
            </button>
          </div>
        </div>
      )}
    </Dialog>
  );
}
