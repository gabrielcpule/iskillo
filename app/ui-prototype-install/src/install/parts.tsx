// PROTOTYPE: small pieces reused by the install variants (not layout).
import { useId } from 'react';
import { HARNESSES, harness, type HarnessId, type Sharing } from '../fixtures';
import { HarnessName, SharingTag } from '../ui';
import type { InstallApi, PlanStep } from './model';

export function SharingChoice({ api, id }: { api: InstallApi; id: HarnessId }) {
  const h = harness(id);
  const name = useId();
  const v = api.choices.sharing[id];
  const opts: { value: Sharing; label: string; disabled?: boolean }[] = [
    { value: 'just-me', label: 'Just me', disabled: !h.justMeFile },
    { value: 'shared', label: 'Shared via git' },
  ];
  return (
    <fieldset className="seg-field">
      <legend className="sr-only">Who gets this setting in {h.name}</legend>
      <div className="seg">
        {opts.map((o) => (
          <label key={o.value} className={`seg-opt ${v === o.value ? 'is-on' : ''} ${o.disabled ? 'is-disabled' : ''}`}>
            <input
              type="radio"
              name={name}
              value={o.value}
              checked={v === o.value}
              disabled={o.disabled}
              onChange={() => api.setSharing(id, o.value)}
            />
            {o.label}
          </label>
        ))}
      </div>
      {!h.justMeFile && <p className="hint warn-text">Just me isn’t possible here. {h.justMeImpossibleWhy}</p>}
      {h.justMeFile && v === 'shared' && <p className="hint warn-text">Teammates get this setting when they pull the Project.</p>}
      {h.id !== 'claude' && h.justMeFile && v === 'just-me' && (
        <p className="hint">Saved in your own {h.name} settings, keyed to this Project, so nothing goes into git.</p>
      )}
    </fieldset>
  );
}

export function StepIcon({ tone }: { tone: PlanStep['tone'] }) {
  const map = { add: '+', on: '●', off: '○', note: '–', warn: '!' };
  return (
    <span className={`step-icon tone-${tone}`} aria-hidden="true">
      {map[tone]}
    </span>
  );
}

export function PlanSentences({ steps }: { steps: PlanStep[] }) {
  return (
    <ul className="plan">
      {steps.map((s, i) => (
        <li key={i} className={`plan-step tone-${s.tone}`}>
          <StepIcon tone={s.tone} />
          <span className="plan-text">
            {s.harness && <HarnessName id={s.harness} />} {s.text}
            {s.sharing && <SharingTag sharing={s.sharing} />}
          </span>
        </li>
      ))}
    </ul>
  );
}

export function FilesList({ steps }: { steps: PlanStep[] }) {
  const files = Array.from(new Map(steps.filter((s) => s.file).map((s) => [s.file!, s])).values());
  return (
    <details className="files">
      <summary>
        Files iskillo will change ({files.length}). Each one is backed up first, and you can undo.
      </summary>
      <ul>
        {files.map((s) => (
          <li key={s.file}>
            <code>{s.file}</code>
            {s.sharing && <SharingTag sharing={s.sharing} />}
          </li>
        ))}
      </ul>
    </details>
  );
}

export function Blockers({ items }: { items: string[] }) {
  return (
    <div aria-live="polite" className="blockers">
      {items.map((b) => (
        <p key={b} className="blocker">
          {b}
        </p>
      ))}
    </div>
  );
}

export const installLabel = (api: InstallApi) => (api.choices.turnOnNow ? 'Install and turn on' : 'Install, turned off');

export const harnessesFor = (api: InstallApi) => HARNESSES.filter((h) => api.entry.compat[h.id].level !== 'unsupported');
