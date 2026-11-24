// PROTOTYPE chrome, not part of the design under review. Hidden in production builds.
import { useEffect } from 'react';
import type { Screen } from './App';

export function PrototypeSwitcher({
  screen,
  variant,
  variants,
  names,
  onVariant,
  onScreen,
  fixture,
  fixtures,
  onFixture,
}: {
  screen: Screen;
  variant: string;
  variants: string[];
  names: Record<string, string>;
  onVariant: (v: string) => void;
  onScreen: (s: Screen) => void;
  fixture: string;
  fixtures: { key: string; label: string }[];
  onFixture: (k: string) => void;
}) {
  const i = variants.indexOf(variant);
  const prev = variants[(i - 1 + variants.length) % variants.length];
  const next = variants[(i + 1) % variants.length];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.altKey || e.metaKey || e.ctrlKey) return;
      const t = e.target as HTMLElement;
      if (t.closest('input, textarea, select, [contenteditable], [data-r], [role="dialog"]')) return;
      if (e.key === 'ArrowLeft') onVariant(prev);
      if (e.key === 'ArrowRight') onVariant(next);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [prev, next, onVariant]);

  if (import.meta.env.PROD) return null;

  return (
    <div className="proto-bar" role="region" aria-label="Prototype variant switcher">
      <div className="proto-seg">
        {(['install', 'detail'] as Screen[]).map((s) => (
          <button key={s} className={screen === s ? 'is-on' : ''} aria-pressed={screen === s} onClick={() => onScreen(s)}>
            {s === 'install' ? 'Install targeting' : 'Item detail'}
          </button>
        ))}
      </div>
      <button className="proto-arrow" onClick={() => onVariant(prev)} aria-label={`Previous variant (${prev})`}>
        ←
      </button>
      <span className="proto-label" aria-live="polite">
        {variant} ({names[variant]})
      </span>
      <button className="proto-arrow" onClick={() => onVariant(next)} aria-label={`Next variant (${next})`}>
        →
      </button>
      <label className="proto-fixture">
        <span className="sr-only">Fixture</span>
        <select value={fixture} onChange={(e) => onFixture(e.target.value)}>
          {fixtures.map((f) => (
            <option key={f.key} value={f.key}>
              {f.label}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}
