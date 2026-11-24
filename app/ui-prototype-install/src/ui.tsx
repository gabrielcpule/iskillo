// PROTOTYPE shared atoms. Layout is NOT shared: each variant owns its own composition.
import { useEffect, useId, useRef, type ReactNode } from 'react';
import {
  HIDDEN_MISSING,
  TOP_PROJECTS,
  childrenOf,
  harness,
  type Compat,
  type HarnessId,
  type InstallEntry,
  type Sharing,
} from './fixtures';

export function Switch({
  checked,
  onChange,
  harnessId,
  label,
  disabled,
  size = 'md',
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  harnessId?: HarnessId;
  label: string;
  disabled?: boolean;
  size?: 'sm' | 'md';
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`switch switch-${size}`}
      data-h={harnessId}
      onClick={() => onChange(!checked)}
    >
      <span className="switch-track" aria-hidden="true">
        <span className="switch-word">{checked ? 'On' : 'Off'}</span>
        <span className="switch-knob" />
      </span>
    </button>
  );
}

export function HarnessName({ id, children }: { id: HarnessId; children?: ReactNode }) {
  return (
    <span className="hname" data-h={id}>
      <span className="hmark" aria-hidden="true" />
      {children ?? harness(id).name}
    </span>
  );
}

export function CompatBadge({ compat, short }: { compat: Compat; short?: boolean }) {
  const text = { works: 'Works', partial: 'Partly works', unsupported: 'Doesn’t work here' }[compat.level];
  return (
    <span className={`compat compat-${compat.level}`}>
      <span aria-hidden="true">{{ works: '✓', partial: '◐', unsupported: '✕' }[compat.level]}</span> {text}
      {!short && compat.level !== 'works' && <span className="compat-why">{compat.why}</span>}
    </span>
  );
}

export function SharingTag({ sharing }: { sharing: Sharing }) {
  return sharing === 'just-me' ? (
    <span className="tag tag-justme" title="Stored only for you, never shared with teammates">
      Just me
    </span>
  ) : (
    <span className="tag tag-shared" title="Stored in the Project’s files, so teammates get it through git">
      Shared via git
    </span>
  );
}

export function ScopeSelect({ value, onChange, id }: { value: string; onChange: (v: string) => void; id?: string }) {
  return (
    <>
      <select id={id} className="select" value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="global">Everywhere (Global)</option>
        <optgroup label="One Project, recent first">
          {TOP_PROJECTS.flatMap((p) => [
            <option key={p.id} value={p.id}>
              {p.name}: {p.path}
            </option>,
            ...childrenOf(p.id).map((c) => (
              <option key={c.id} value={c.id}>
                {'   '}worktree of {p.name}: {c.name}
              </option>
            )),
          ])}
        </optgroup>
      </select>
      {HIDDEN_MISSING > 0 && (
        <p className="hint">
          {HIDDEN_MISSING} Project folder no longer exists, so it’s hidden.
        </p>
      )}
    </>
  );
}

export function FindingsSummary({ entry }: { entry: InstallEntry }) {
  if (!entry.findings.length) return <p className="ok-line">The Safety Check found nothing to worry about.</p>;
  return (
    <ul className="findings">
      {entry.findings.map((f) => (
        <li key={f.text} className={`finding sev-${f.severity}`}>
          <span className="sev">{{ high: 'High risk', medium: 'Worth a look', low: 'Good to know' }[f.severity]}</span>
          <span>
            {f.text}
            {f.where && <span className="where"> ({f.where})</span>}
          </span>
        </li>
      ))}
    </ul>
  );
}

/** Q13: never hard-block; high risk forces "Install, turned off" until the user accepts the risk. */
export function TurnOnChoice({
  high,
  turnOnNow,
  riskAck,
  setTurnOnNow,
  setRiskAck,
  entry,
}: {
  high: boolean;
  turnOnNow: boolean;
  riskAck: boolean;
  setTurnOnNow: (v: boolean) => void;
  setRiskAck: (v: boolean) => void;
  entry: InstallEntry;
}) {
  const ackId = useId();
  const highs = entry.findings.filter((f) => f.severity === 'high');
  return (
    <div className={`turnon ${high ? 'turnon-risky' : ''}`}>
      <div className="turnon-row">
        <div>
          <strong>Turn on right after installing</strong>
          <p className="hint">
            {high
              ? 'Off by default because the Safety Check found high risks. You can turn it on later from its page.'
              : 'Turn this off to install it and try it later.'}
          </p>
        </div>
        <Switch checked={turnOnNow} onChange={setTurnOnNow} label="Turn on right after installing" disabled={high && !riskAck} />
      </div>
      {high && (
        <label className="ack" htmlFor={ackId}>
          <input id={ackId} type="checkbox" checked={riskAck} onChange={(e) => setRiskAck(e.target.checked)} />
          <span>
            I understand the risk. This Plugin {highs.map((f) => f.text.charAt(0).toLowerCase() + f.text.slice(1)).join(', and ')}.
          </span>
        </label>
      )}
    </div>
  );
}

export function EffectNotes({ ids }: { ids: HarnessId[] }) {
  return (
    <ul className="effects">
      {ids.map((id) => (
        <li key={id}>
          <HarnessName id={id} />
          <span>{harness(id).effectNote}</span>
        </li>
      ))}
    </ul>
  );
}

/** Modal dialog with focus trap + Esc. */
export function Dialog({
  title,
  onClose,
  children,
  wide,
  describedBy,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  wide?: boolean;
  describedBy?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const titleId = useId();
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const el = ref.current!;
    const focusables = () =>
      Array.from(el.querySelectorAll<HTMLElement>('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')).filter(
        (n) => !n.hasAttribute('disabled'),
      );
    focusables()[0]?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      }
      if (e.key === 'Tab') {
        const f = focusables();
        if (!f.length) return;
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
    el.addEventListener('keydown', onKey);
    return () => {
      el.removeEventListener('keydown', onKey);
      prev?.focus?.();
    };
  }, [onClose]);
  return (
    <div className="scrim">
      <div
        ref={ref}
        className={`dialog ${wide ? 'dialog-wide' : ''}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={describedBy}
      >
        <h2 id={titleId} className="dialog-title">
          {title}
        </h2>
        {children}
      </div>
    </div>
  );
}
