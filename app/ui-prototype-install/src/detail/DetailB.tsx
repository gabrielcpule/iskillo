// Variant B, one card per AI tool, like phone app permissions: a main switch, then the Project exceptions.
import { useId, useState } from 'react';
import { HARNESSES, VISIBLE_PROJECTS, harness, placementLabel, placementText, project, type HarnessId } from '../fixtures';
import { CompatBadge, HarnessName, SharingTag, Switch } from '../ui';
import { defaultSharing, pinAvailability, type ItemApi } from './model';
import { ChangeToast, ManagedBanner, UninstallButton, Uninstalled, UpdateChip } from './parts';

export const name = 'Card per AI tool';

export function DetailB({ api }: { api: ItemApi }) {
  if (api.snap.uninstalled) return <Uninstalled api={api} />;
  const it = api.item;
  return (
    <section className="page detail-b" aria-labelledby="db-title">
      <header className="item-head item-head-b">
        <div>
          <h2 id="db-title" className="page-title">
            {it.name}
          </h2>
          <p className="lede">{it.description}</p>
        </div>
        <dl className="facts">
          <div>
            <dt>Type</dt>
            <dd>{it.kind}</dd>
          </div>
          <div>
            <dt>From</dt>
            <dd>{it.source}</dd>
          </div>
          <div>
            <dt>Version</dt>
            <dd>
              {it.version} <UpdateChip api={api} />
            </dd>
          </div>
        </dl>
      </header>
      <ManagedBanner api={api} />
      <div className="hcards">
        {HARNESSES.map((h) => (
          <HarnessCard key={h.id} api={api} id={h.id} />
        ))}
      </div>
      <footer className="danger-zone">
        <UninstallButton api={api} />
      </footer>
      <ChangeToast api={api} />
    </section>
  );
}

function HarnessCard({ api, id }: { api: ItemApi; id: HarnessId }) {
  const h = harness(id);
  const it = api.item;
  const s = api.snap.states[id];
  const pl = api.snap.placements[id];
  const pa = pinAvailability(api, id);
  const compat = it.harnesses[id].compat;
  const addId = useId();
  const [adding, setAdding] = useState('');

  if (!s)
    return (
      <article className="hcard is-na" data-h={id} aria-label={h.name}>
        <h3 className="hcard-title">
          <HarnessName id={id} />
        </h3>
        <p className="hint">{placementText(pl, h)}</p>
      </article>
    );

  const exceptions = Object.entries(s.overrides);
  const available = VISIBLE_PROJECTS.filter((p) => !s.overrides[p.id]);

  return (
    <article className="hcard" data-h={id} aria-labelledby={`hc-${id}`}>
      <div className="hcard-top">
        <h3 className="hcard-title" id={`hc-${id}`}>
          <HarnessName id={id} />
        </h3>
        <Switch checked={s.global} onChange={(v) => api.setOn(id, 'global', v)} harnessId={id} label={`${h.name} everywhere`} disabled={!it.togglable} />
      </div>
      <p className="hcard-state">{s.global ? 'On everywhere' : 'Off everywhere'}{exceptions.length ? ', with exceptions below' : ''}</p>

      <dl className="hcard-facts">
        <div>
          <dt>Works here?</dt>
          <dd>
            <CompatBadge compat={compat} />
          </dd>
        </div>
        <div>
          <dt>How it gets here</dt>
          <dd>
            <span className={`placement pl-${pl.kind}`}>{placementLabel(pl)}</span> {placementText(pl, h)}
          </dd>
        </div>
        <div>
          <dt>Frozen copy</dt>
          <dd>
            {pl.kind === 'pinned' ? (
              <button className="btn btn-quiet btn-sm" onClick={() => api.unpin(id)}>
                Unpin and follow the Library
              </button>
            ) : pa.can ? (
              <button className="btn btn-quiet btn-sm" onClick={() => api.pin(id)}>
                Pin a copy
              </button>
            ) : (
              <span className="hint">Not available. {pa.why}</span>
            )}
          </dd>
        </div>
      </dl>

      <h4 className="hcard-sub">Project exceptions</h4>
      {exceptions.length === 0 && <p className="hint">None. Every Project follows the main switch.</p>}
      <ul className="exceptions">
        {exceptions.map(([pid, o]) => (
          <li key={pid}>
            <span className="exc-name">{project(pid).name}</span>
            <SharingTag sharing={o.sharing} />
            {h.justMeFile && (
              <button
                className="btn btn-link btn-sm"
                onClick={() => api.setSharing(id, pid, o.sharing === 'just-me' ? 'shared' : 'just-me')}
                disabled={!it.togglable}
              >
                {o.sharing === 'just-me' ? 'Share via git' : 'Keep to just me'}
              </button>
            )}
            <Switch size="sm" checked={o.on} onChange={(v) => api.setOn(id, pid, v)} harnessId={id} label={`${h.name} in ${project(pid).name}`} disabled={!it.togglable} />
          </li>
        ))}
      </ul>
      {it.togglable && available.length > 0 && (
        <div className="add-exc">
          <label htmlFor={addId} className="sr-only">
            Add a Project exception for {h.name}
          </label>
          <select id={addId} className="select select-sm" value={adding} onChange={(e) => setAdding(e.target.value)}>
            <option value="">Add an exception for a Project…</option>
            {available.map((p) => (
              <option key={p.id} value={p.id}>
                {p.parent ? `worktree ${p.name}` : p.name}
              </option>
            ))}
          </select>
          <button
            className="btn btn-quiet btn-sm"
            disabled={!adding}
            onClick={() => {
              api.setOn(id, adding, !s.global);
              setAdding('');
            }}
          >
            Turn {s.global ? 'off' : 'on'} there
          </button>
          {defaultSharing(id) === 'shared' && <p className="hint warn-text">{h.justMeImpossibleWhy} New exceptions are Shared via git.</p>}
        </div>
      )}
    </article>
  );
}
