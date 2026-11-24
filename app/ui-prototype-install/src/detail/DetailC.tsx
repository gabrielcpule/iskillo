// Variant C, plain-language summary first: one sentence per AI tool. "Change" opens a drawer with the controls.
import { useCallback, useEffect, useRef, useState } from 'react';
import { HARNESSES, TOP_PROJECTS, childrenOf, harness, placementText, project, type HarnessId } from '../fixtures';
import { CompatBadge, HarnessName, SharingTag, Switch } from '../ui';
import { pinAvailability, sentence, type ItemApi } from './model';
import { ChangeToast, ManagedBanner, UninstallButton, Uninstalled, UpdateChip } from './parts';

export const name = 'Summary + drawer';

export function DetailC({ api }: { api: ItemApi }) {
  const [drawer, setDrawer] = useState<HarnessId | null>(null);
  const closeDrawer = useCallback(() => setDrawer(null), []);
  if (api.snap.uninstalled) return <Uninstalled api={api} />;
  const it = api.item;
  return (
    <section className="page detail-c" aria-labelledby="dc-title">
      <p className="kind">{it.kind}</p>
      <h2 id="dc-title" className="page-title page-title-xl">
        {it.name}
      </h2>
      <p className="lede">{it.description}</p>
      <ManagedBanner api={api} />

      <h3 className="sec-title">Where it’s on right now</h3>
      <ul className="sentences">
        {HARNESSES.map((h) => {
          const s = api.snap.states[h.id];
          const exc = s ? Object.entries(s.overrides) : [];
          const sharings = Array.from(new Set(exc.map(([, o]) => o.sharing)));
          return (
            <li key={h.id} className="sentence" data-h={h.id}>
              <HarnessName id={h.id} />
              <p className="sentence-text">
                {sentence(api, h.id)}
                {sharings.map((sh) => (
                  <SharingTag key={sh} sharing={sh} />
                ))}
              </p>
              {s && it.togglable && (
                <button className="btn btn-quiet btn-sm" onClick={() => setDrawer(h.id)} aria-haspopup="dialog">
                  Change<span className="sr-only"> {h.name}</span>
                </button>
              )}
            </li>
          );
        })}
      </ul>

      <details className="more">
        <summary>How it’s set up</summary>
        <dl className="facts facts-stack">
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
          {HARNESSES.map((h) => (
            <div key={h.id}>
              <dt>{h.name}</dt>
              <dd>
                {placementText(api.snap.placements[h.id], h)} <CompatBadge compat={it.harnesses[h.id].compat} />
              </dd>
            </div>
          ))}
        </dl>
      </details>
      <div className="danger-zone">
        <UninstallButton api={api} />
      </div>
      {drawer && <Drawer api={api} id={drawer} onClose={closeDrawer} />}
      <ChangeToast api={api} />
    </section>
  );
}

function Drawer({ api, id, onClose }: { api: ItemApi; id: HarnessId; onClose: () => void }) {
  const h = harness(id);
  const ref = useRef<HTMLDivElement>(null);
  const s = api.snap.states[id]!;
  const pl = api.snap.placements[id];
  const pa = pinAvailability(api, id);
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLElement>('button')?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
      if (e.key === 'Tab' && ref.current) {
        const f = Array.from(ref.current.querySelectorAll<HTMLElement>('button:not([disabled]), select, input'));
        const first = f[0];
        const last = f[f.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      prev?.focus();
    };
  }, [onClose]);
  return (
    <div className="drawer-scrim" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="drawer" role="dialog" aria-modal="true" aria-labelledby="drawer-title" ref={ref} data-h={id}>
        <div className="drawer-head">
          <h3 id="drawer-title" className="drawer-title">
            <HarnessName id={id} />
          </h3>
          <button className="btn btn-quiet btn-sm" onClick={onClose}>
            Done
          </button>
        </div>
        <p className="sentence-text">{sentence(api, id)}</p>
        <div className="drawer-row drawer-main">
          <span>
            <strong>Everywhere</strong>
            <span className="hint"> The default for every Project</span>
          </span>
          <Switch checked={s.global} onChange={(v) => api.setOn(id, 'global', v)} harnessId={id} label={`${h.name} everywhere`} />
        </div>
        <h4 className="hcard-sub">Each Project</h4>
        <ul className="drawer-list">
          {TOP_PROJECTS.flatMap((p) => [p, ...childrenOf(p.id)]).map((p) => {
            const o = s.overrides[p.id];
            const on = api.effective(id, p.id)!;
            return (
              <li key={p.id} className={`drawer-row ${p.parent ? 'is-child' : ''}`}>
                <span>
                  <strong>{p.name}</strong>
                  {p.parent && <span className="hint"> worktree</span>}{' '}
                  {o ? <SharingTag sharing={o.sharing} /> : <span className="hint">follows {p.parent ? project(p.parent).name : 'Everywhere'}</span>}
                </span>
                <Switch size="sm" checked={on} onChange={(v) => api.setOn(id, p.id, v)} harnessId={id} label={`${h.name} in ${p.name}`} />
              </li>
            );
          })}
        </ul>
        {!h.justMeFile && <p className="hint warn-text">{h.justMeImpossibleWhy} Project changes here are Shared via git.</p>}
        <h4 className="hcard-sub">Frozen copy</h4>
        {pl.kind === 'pinned' ? (
          <button className="btn btn-quiet btn-sm" onClick={() => api.unpin(id)}>
            Unpin and follow the Library
          </button>
        ) : pa.can ? (
          <>
            <p className="hint">Pin keeps today’s version for {h.name}, so later Library updates don’t reach it.</p>
            <button className="btn btn-quiet btn-sm" onClick={() => api.pin(id)}>
              Pin a copy
            </button>
          </>
        ) : (
          <p className="hint">Not available. {pa.why}</p>
        )}
      </div>
    </div>
  );
}
