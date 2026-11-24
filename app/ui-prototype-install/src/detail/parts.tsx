// PROTOTYPE: pieces reused across Item detail variants (not layout).
import { useCallback, useState } from 'react';
import { harness } from '../fixtures';
import { Dialog, HarnessName } from '../ui';
import { uninstallImpact, type ItemApi } from './model';

export function ManagedBanner({ api }: { api: ItemApi }) {
  if (!api.item.managedBy) return null;
  return (
    <p className="managed-banner">
      <strong>Managed elsewhere.</strong> This comes from {api.item.managedBy}. {api.item.manageWhere}
    </p>
  );
}

export function ChangeToast({ api }: { api: ItemApi }) {
  const c = api.lastChange;
  return (
    <div className="toast-region" aria-live="polite">
      {c && (
        <div className="toast">
          <div>
            <p className="toast-title">{c[0].text}.</p>
            <p className="hint">{harness(c[0].harness).effectNote}</p>
          </div>
          <button className="btn btn-quiet btn-sm" onClick={api.undo}>
            Undo
          </button>
        </div>
      )}
    </div>
  );
}

export function UninstallButton({ api }: { api: ItemApi }) {
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  if (!api.item.uninstallable)
    return (
      <p className="hint uninstall-blocked">
        <span className="btn btn-danger-quiet" aria-disabled="true">
          Uninstall
        </span>{' '}
        {api.item.uninstallBlockedWhy}
      </p>
    );
  const rows = uninstallImpact(api.item, api.snap);
  return (
    <>
      <button className="btn btn-danger-quiet" onClick={() => setOpen(true)}>
        Uninstall…
      </button>
      {open && (
        <Dialog title={`Uninstall ${api.item.name} from everywhere?`} onClose={close}>
          <p>
            This removes it from your Library and from every AI tool and Project that uses it. To stop using it in one place,
            turn it off there instead.
          </p>
          <ul className="impact">
            {rows.map((r, i) => (
              <li key={i}>
                {r.harness ? <HarnessName id={r.harness} /> : <span className="hname">Library</span>}
                <span>{r.text}</span>
                <code>{r.file}</code>
              </li>
            ))}
          </ul>
          <p className="hint">Every file is backed up first, and you can undo from Activity.</p>
          <div className="actions">
            <button className="btn btn-quiet" onClick={() => setOpen(false)}>
              Keep it
            </button>
            <button
              className="btn btn-danger"
              onClick={() => {
                api.uninstall();
                setOpen(false);
              }}
            >
              Uninstall from everywhere
            </button>
          </div>
        </Dialog>
      )}
    </>
  );
}

export function Uninstalled({ api }: { api: ItemApi }) {
  return (
    <section className="page" role="status">
      <h2 className="page-title">{api.item.name} was uninstalled</h2>
      <p>It’s gone from your Library and from every AI tool. A backup of each changed file was kept.</p>
      <button className="btn btn-primary" onClick={api.undo}>
        Undo uninstall
      </button>
    </section>
  );
}

export function UpdateChip({ api }: { api: ItemApi }) {
  if (!api.item.updateAvailable) return null;
  return <span className="chip chip-update">Update available: {api.item.updateAvailable}</span>;
}
