// Shows that Check my setup is working while it runs (#98): how far it has
// got from the core's own count ("Checked 40 of 203"), what it's reading, for
// how long, and that it started again when the setup changed meanwhile.
import { useEffect, useRef, useState } from "react";
import { copy } from "../copy";
import type { CheckState } from "../setupCheck";

/** Seconds since `startedAt`, ticking once a second while it's set. */
function useElapsed(startedAt: number | null): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (startedAt === null) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [startedAt]);
  return startedAt === null ? 0 : Math.max(0, Math.floor((now - startedAt) / 1000));
}

/**
 * The progress of the run under way; nothing shows when no run is. Screen readers
 * hear it politely, a tenth of the way at a time rather than at every step,
 * and when it starts again.
 */
export function CheckProgress({ check, withResult = false }: { check: CheckState; withResult?: boolean }) {
  const p = copy.check.progress;
  const progress = check.progress;
  const seconds = useElapsed(check.running ? check.startedAt : null);
  const counted = progress && progress.total > 0 ? p.counted(progress.checked, progress.total) : p.starting;
  const againText = check.again ? (withResult && check.check ? p.againWithResult : p.again) : null;

  // What's said aloud changes only each tenth of the way (or when it starts again).
  const tenth = progress && progress.total > 0 ? Math.floor((progress.checked * 10) / progress.total) : -1;
  const said = useRef({ key: "", text: "" });
  const key = `${check.startedAt ?? ""}:${tenth}`;
  if (said.current.key !== key) said.current = { key, text: [againText, counted].filter(Boolean).join(" ") };

  return (
    <div className={check.running ? "check-progress" : undefined}>
      {/* Always in place, so what appears in it is announced. */}
      <p className="sr-only" aria-live="polite" aria-atomic="true">
        {check.running ? said.current.text : ""}
      </p>
      {check.running && (
        <>
          {againText && <p className="check-progress-again">{againText}</p>}
          <div className="check-progress-line">
            {progress && progress.total > 0 ? <progress aria-label={p.label} max={progress.total} value={progress.checked} /> : <progress aria-label={p.label} />}
            <span className="check-progress-count">
              {counted} · {p.elapsed(seconds)}
            </span>
          </div>
          {progress?.reading && (
            <p className="check-progress-reading muted">
              {p.reading} <bdi>{progress.reading}</bdi>
            </p>
          )}
        </>
      )}
    </div>
  );
}
