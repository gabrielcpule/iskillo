// PROTOTYPE switcher bar. Not part of the design being judged. Hidden in production builds.
import { useEffect } from "react";

export type VariantDef = { key: string; name: string };

export function PrototypeSwitcher({
  screens,
  screen,
  variants,
  variant,
  extra,
  onChange,
  onFinal,
}: {
  screens: { key: string; name: string }[];
  screen: string;
  variants: VariantDef[];
  variant: string;
  extra?: { label: string; param: string; options: { key: string; name: string }[]; value: string };
  onChange: (params: Record<string, string>) => void;
  onFinal?: () => void;
}) {
  const idx = Math.max(0, variants.findIndex((v) => v.key === variant));
  const go = (d: number) => onChange({ variant: variants[(idx + d + variants.length) % variants.length].key });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select, [contenteditable=true]")) return;
      if (e.altKey || e.metaKey || e.ctrlKey) return;
      if (e.key === "ArrowLeft") go(-1);
      if (e.key === "ArrowRight") go(1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (import.meta.env.PROD) return null;
  const cur = variants[idx];
  return (
    <div className="proto-bar" role="toolbar" aria-label="Prototype switcher">
      <span className="proto-tag">Variants</span>
      {onFinal && <button type="button" className="proto-link" onClick={onFinal}>Back to Final</button>}
      <label className="proto-field">
        <span className="sr-only">Screen</span>
        <select value={screen} onChange={(e) => onChange({ screen: e.target.value, variant: "A" })}>
          {screens.map((s) => (
            <option key={s.key} value={s.key}>{s.name}</option>
          ))}
        </select>
      </label>
      <button type="button" className="proto-arrow" onClick={() => go(-1)} aria-label="Previous variant">‹</button>
      <span className="proto-label" aria-live="polite">
        <b>{cur.key}</b> {cur.name}
      </span>
      <button type="button" className="proto-arrow" onClick={() => go(1)} aria-label="Next variant">›</button>
      {extra && (
        <label className="proto-field">
          <span className="proto-extra-label">{extra.label}</span>
          <select value={extra.value} onChange={(e) => onChange({ [extra.param]: e.target.value })}>
            {extra.options.map((o) => (
              <option key={o.key} value={o.key}>{o.name}</option>
            ))}
          </select>
        </label>
      )}
    </div>
  );
}

// Final mode: the chosen variants as one flow. Arrows step through the flow's pages.
export function FinalBar({
  pages,
  current,
  onPage,
  repo,
  onRepo,
  onReplay,
  variantsScreen,
  onVariants,
}: {
  pages: { key: string; name: string }[];
  current: string;
  onPage: (key: string) => void;
  repo?: "risky" | "clean";
  onRepo: (r: "risky" | "clean") => void;
  onReplay?: () => void;
  variantsScreen?: string;
  onVariants: (screen: string) => void;
}) {
  const idx = Math.max(0, pages.findIndex((p) => p.key === current));
  const go = (d: number) => onPage(pages[(idx + d + pages.length) % pages.length].key);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest("input, textarea, select, [contenteditable=true], [role=dialog], table, [data-r]")) return;
      if (e.altKey || e.metaKey || e.ctrlKey) return;
      if (e.key === "ArrowLeft") go(-1);
      if (e.key === "ArrowRight") go(1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  if (import.meta.env.PROD) return null;
  return (
    <div className="proto-bar" role="toolbar" aria-label="Prototype switcher">
      <span className="proto-tag is-final">Final</span>
      <button type="button" className="proto-arrow" onClick={() => go(-1)} aria-label="Previous screen">‹</button>
      <label className="proto-field">
        <span className="sr-only">Screen</span>
        <select value={current} onChange={(e) => onPage(e.target.value)}>
          {pages.map((p) => (<option key={p.key} value={p.key}>{p.name}</option>))}
        </select>
      </label>
      <button type="button" className="proto-arrow" onClick={() => go(1)} aria-label="Next screen">›</button>
      {repo && (
        <label className="proto-field">
          <span className="proto-extra-label">Example</span>
          <select value={repo} onChange={(e) => onRepo(e.target.value as "risky" | "clean")}>
            <option value="risky">Risky plugin</option>
            <option value="clean">Clean skill</option>
          </select>
        </label>
      )}
      {onReplay && <button type="button" className="proto-link" onClick={onReplay}>Show first launch again</button>}
      {variantsScreen && <button type="button" className="proto-link" onClick={() => onVariants(variantsScreen)}>Compare variants</button>}
    </div>
  );
}
