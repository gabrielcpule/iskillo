// Variant C, target grid: click where it goes on an AI tool × Scope grid. It uses the same grid as Item detail,
// so Install previews the place you'll manage it from later.
import { HARNESSES, VISIBLE_PROJECTS, project, HIDDEN_MISSING, type HarnessId } from '../fixtures';
import { CompatBadge, Dialog, HarnessName, TurnOnChoice } from '../ui';
import { useRovingGrid } from '../grid';
import type { InstallApi } from './model';
import { Blockers, FilesList, SharingChoice, installLabel } from './parts';
import { Done } from './Done';

export const name = 'Target grid';

type Row = { id: string; label: string; sub?: string; child?: boolean };
const ROWS: Row[] = [
  { id: 'global', label: 'Everywhere', sub: 'Global' },
  ...VISIBLE_PROJECTS.map((p) => ({ id: p.id, label: p.name, sub: p.parent ? 'worktree' : p.lastUsed, child: !!p.parent })),
];

export function InstallC({ api, onClose, onOpenDetail }: { api: InstallApi; onClose: () => void; onOpenDetail: () => void }) {
  const c = api.choices;
  const isProject = c.scope !== 'global';
  const grid = useRovingGrid(ROWS.length, HARNESSES.length);
  const isSkill = api.entry.kind === 'Skill';

  const cell = (row: Row, id: HarnessId) => {
    const h = HARNESSES.find((x) => x.id === id)!;
    const unsupported = api.entry.compat[id].level === 'unsupported';
    const selectedRow = c.scope === row.id;
    const ticked = c.targets[id] && !unsupported;
    if (unsupported) return { state: 'na', text: 'Doesn’t work', pressed: false };
    if (selectedRow) {
      if (ticked) return { state: c.turnOnNow ? 'on' : 'installed-off', text: c.turnOnNow ? 'Gets it' : 'Gets it, off', pressed: true };
      if (isSkill && h.reads === 'native') return { state: 'auto-off', text: 'Turned off for you', pressed: false };
      return { state: 'empty', text: 'Not added', pressed: false };
    }
    if (row.id === 'global' && isProject && isSkill && (ticked || h.reads === 'native'))
      return { state: 'auto-off', text: 'Off elsewhere', pressed: false };
    return { state: 'idle', text: '', pressed: false };
  };

  const click = (row: Row, id: HarnessId) => {
    if (c.scope !== row.id) {
      api.setScope(row.id);
      api.setTarget(id, true);
    } else api.setTarget(id, !c.targets[id]);
  };

  return (
    <Dialog title={api.done ? 'Installed' : `Where should ${api.entry.name} go?`} onClose={onClose} wide>
      {api.done ? (
        <Done api={api} onOpenDetail={onOpenDetail} />
      ) : (
        <div className="gridsheet">
          <p className="hint">
            Pick a row for where it applies, then the AI tools that get it. Arrow keys move around and Space picks a square.
            {HIDDEN_MISSING > 0 && ` ${HIDDEN_MISSING} missing Project folder is hidden.`}
          </p>
          <div className="tgrid-wrap">
            <table className="tgrid" onKeyDown={grid.onKeyDown}>
              <caption className="sr-only">Where to install, by AI tool and Scope</caption>
              <thead>
                <tr>
                  <th scope="col" className="tgrid-corner">
                    Where
                  </th>
                  {HARNESSES.map((h) => (
                    <th key={h.id} scope="col" data-h={h.id}>
                      <HarnessName id={h.id} />
                      <CompatBadge compat={api.entry.compat[h.id]} short />
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {ROWS.map((row, r) => (
                  <tr key={row.id} className={`${c.scope === row.id ? 'is-selected' : ''} ${row.child ? 'is-child' : ''} ${r === 0 ? 'is-global' : ''}`}>
                    <th scope="row">
                      <span className="row-label">{row.label}</span>
                      {row.sub && <span className="row-sub">{row.sub}</span>}
                    </th>
                    {HARNESSES.map((h, ci) => {
                      const s = cell(row, h.id);
                      return (
                        <td key={h.id}>
                          <button
                            type="button"
                            className={`tcell st-${s.state}`}
                            data-h={h.id}
                            aria-pressed={s.pressed}
                            aria-disabled={s.state === 'na'}
                            aria-label={`${h.name}, ${row.label}: ${s.text || 'not here'}`}
                            onClick={() => s.state !== 'na' && click(row, h.id)}
                            {...grid.cellProps(r, ci)}
                          >
                            {s.text}
                          </button>
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          {HARNESSES.filter((h) => api.entry.compat[h.id].level !== 'works').map((h) => (
            <p key={h.id} className="target-why">
              <HarnessName id={h.id} />: {(api.entry.compat[h.id] as { why: string }).why}
            </p>
          ))}

          {isProject && (
            <section className="sheet-sec">
              <h3 className="sec-title">Who gets these settings for {project(c.scope).name}</h3>
              <div className="sharing-row">
                {HARNESSES.filter((h) => c.targets[h.id] && api.entry.compat[h.id].level !== 'unsupported').map((h) => (
                  <div key={h.id} className="sharing-cell">
                    <HarnessName id={h.id} />
                    <SharingChoice api={api} id={h.id} />
                  </div>
                ))}
              </div>
            </section>
          )}

          <TurnOnChoice
            entry={api.entry}
            high={api.high}
            turnOnNow={c.turnOnNow}
            riskAck={c.riskAck}
            setTurnOnNow={api.setTurnOnNow}
            setRiskAck={api.setRiskAck}
          />
          <FilesList steps={api.plan.steps} />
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
