// Variant A, matrix first: the AI tool × Scope grid is the hero; Placement and Compatibility annotate the columns.
import { Fragment } from 'react';
import { HARNESSES, TOP_PROJECTS, childrenOf, placementLabel, placementText, project, type HarnessId } from '../fixtures';
import { CompatBadge, HarnessName, SharingTag } from '../ui';
import { useRovingGrid } from '../grid';
import { pinAvailability, type ItemApi } from './model';
import { ChangeToast, ManagedBanner, UninstallButton, Uninstalled, UpdateChip } from './parts';

export const name = 'Matrix first';

const ROWS = ['global', ...TOP_PROJECTS.flatMap((p) => [p.id, ...childrenOf(p.id).map((c) => c.id)])];

export function DetailA({ api }: { api: ItemApi }) {
  const grid = useRovingGrid(ROWS.length, HARNESSES.length);
  if (api.snap.uninstalled) return <Uninstalled api={api} />;
  const it = api.item;

  const cell = (id: HarnessId, scope: string, r: number, c: number) => {
    const on = api.effective(id, scope);
    const h = HARNESSES[c];
    if (on === null)
      return (
        <td className="mcell mcell-na">
          <span {...grid.cellProps(r, c)} className="na-text">
            Not available
          </span>
        </td>
      );
    const o = scope === 'global' ? undefined : api.override(id, scope);
    const label = `${h.name}, ${scope === 'global' ? 'everywhere' : project(scope).name}`;
    return (
      <td className={`mcell ${o ? 'has-override' : ''} ${scope !== 'global' && !o ? 'follows' : ''}`}>
        <span className="mcell-inner">
          <SwitchCell
            checked={on}
            disabled={!it.togglable}
            label={label}
            id={id}
            onChange={(v) => api.setOn(id, scope, v)}
            gridProps={grid.cellProps(r, c)}
          />
          {scope !== 'global' && (o ? <SharingTag sharing={o.sharing} /> : <span className="follows-text">Follows {project(scope).parent ? project(project(scope).parent!).name : 'Everywhere'}</span>)}
        </span>
      </td>
    );
  };

  return (
    <section className="page detail-a" aria-labelledby="da-title">
      <header className="item-head">
        <div>
          <p className="kind">{it.kind}</p>
          <h2 id="da-title" className="page-title">
            {it.name}
          </h2>
          <p className="lede">{it.description}</p>
          <p className="meta-line">
            From <span>{it.source}</span>.{!it.managedBy && <> Version <span>{it.version}</span>.</>} <UpdateChip api={api} />
          </p>
        </div>
        <UninstallButton api={api} />
      </header>
      <ManagedBanner api={api} />

      <div className="matrix-wrap">
        <table className="matrix" onKeyDown={grid.onKeyDown}>
          <caption className="sr-only">Where {it.name} is on, by AI tool and Scope</caption>
          <thead>
            <tr>
              <th scope="col" className="matrix-corner">
                Where
              </th>
              {HARNESSES.map((h) => {
                const pl = api.snap.placements[h.id];
                const pa = pinAvailability(api, h.id);
                return (
                  <th key={h.id} scope="col" className="mcol" data-h={h.id}>
                    <HarnessName id={h.id} />
                    <CompatBadge compat={it.harnesses[h.id].compat} short />
                    <span className={`placement pl-${pl.kind}`} title={placementText(pl, h)}>
                      {placementLabel(pl)}
                    </span>
                    {pl.kind === 'pinned' ? (
                      <button className="btn btn-link btn-sm" onClick={() => api.unpin(h.id)}>
                        Unpin
                      </button>
                    ) : pa.can ? (
                      <button className="btn btn-link btn-sm" onClick={() => api.pin(h.id)}>
                        Pin a copy
                      </button>
                    ) : null}
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {ROWS.map((scope, r) => {
              const top = TOP_PROJECTS.find((p) => p.id === scope);
              const child = !top && scope !== 'global';
              const label = scope === 'global' ? 'Everywhere' : project(scope).name;
              return (
                <Fragment key={scope}>
                  {r === 1 && (
                    <tr className="matrix-divider">
                      <th colSpan={4} scope="colgroup">
                        Projects: an exception here overrides Everywhere
                      </th>
                    </tr>
                  )}
                  <tr className={`${scope === 'global' ? 'is-global' : ''} ${child ? 'is-child' : ''}`}>
                    <th scope="row">
                      <span className="row-label">{label}</span>
                      {child && <span className="row-sub">worktree</span>}
                    </th>
                    {HARNESSES.map((h, c) => (
                      <Fragment key={h.id}>{cell(h.id, scope, r, c)}</Fragment>
                    ))}
                  </tr>
                </Fragment>
              );
            })}
          </tbody>
        </table>
      </div>

      <section className="notes-grid">
        {HARNESSES.map((h) => {
          const pa = pinAvailability(api, h.id);
          const compat = it.harnesses[h.id].compat;
          return (
            <div key={h.id} className="note">
              <HarnessName id={h.id} />
              <p>{placementText(api.snap.placements[h.id], h)}</p>
              {compat.level !== 'works' && <p className="hint">{compat.why}</p>}
              {!pa.can && api.snap.placements[h.id].kind !== 'none' && <p className="hint">Pin isn’t available here. {pa.why}</p>}
            </div>
          );
        })}
      </section>
      <ChangeToast api={api} />
    </section>
  );
}

function SwitchCell({
  checked,
  disabled,
  label,
  id,
  onChange,
  gridProps,
}: {
  checked: boolean;
  disabled: boolean;
  label: string;
  id: HarnessId;
  onChange: (v: boolean) => void;
  gridProps: Record<string, unknown>;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      aria-disabled={disabled || undefined}
      className="switch switch-sm"
      data-h={id}
      onClick={() => !disabled && onChange(!checked)}
      {...gridProps}
    >
      <span className="switch-track" aria-hidden="true">
        <span className="switch-word">{checked ? 'On' : 'Off'}</span>
        <span className="switch-knob" />
      </span>
    </button>
  );
}

