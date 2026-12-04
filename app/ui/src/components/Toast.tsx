import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { changeWords, planNoteWords, sharingNotes, useChanges, type ToastMessage } from "../changes";
import { copy } from "../copy";

/** How long a toast stays, unless the pointer or focus is on it. */
const SHOW_FOR_MS = 8000;

/**
 * The short message after each change, at the bottom of the window: what
 * happened, when it takes effect, and Undo. It never takes focus. It stays
 * while hovered or focused, Escape dismisses it, and failures are announced
 * as alerts.
 */
export function Toast() {
  const { toast, dismissToast, undo } = useChanges();
  const [held, setHeld] = useState(false);
  const dock = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!toast || held) return;
    const timer = window.setTimeout(dismissToast, SHOW_FOR_MS);
    return () => window.clearTimeout(timer);
  }, [toast, held, dismissToast]);

  // A new message starts unheld, unless focus is still inside the dock.
  useEffect(() => {
    if (!dock.current?.contains(document.activeElement)) setHeld(false);
  }, [toast]);

  const dismiss = () => {
    const hadFocus = dock.current?.contains(document.activeElement);
    dismissToast();
    setHeld(false);
    if (hadFocus) document.getElementById("main")?.focus();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      dismiss();
    }
  };

  const polite = toast && toast.kind !== "failed" ? toast : null;
  const alarm = toast?.kind === "failed" ? toast : null;
  return (
    <div
      ref={dock}
      className="toast-dock"
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(dock.current?.contains(document.activeElement) ?? false)}
      onFocus={() => setHeld(true)}
      onBlur={(event) => {
        if (!dock.current?.contains(event.relatedTarget as Node | null)) setHeld(false);
      }}
      onKeyDown={onKeyDown}
    >
      {/* A plain polite live region, always present, so what appears in it is announced. */}
      <div aria-live="polite" aria-atomic="true">
        {polite && <Body toast={polite} onUndo={(id) => void undo(id, true).catch(() => undefined)} onDismiss={dismiss} />}
      </div>
      {/* An alert is announced as it appears. */}
      {alarm && (
        <div role="alert" aria-atomic="true">
          <Body toast={alarm} onUndo={() => undefined} onDismiss={dismiss} />
        </div>
      )}
    </div>
  );
}

/** A toast's contents; the walkthrough shows one inside its dialog too. */
export function Body({ toast, onUndo, onDismiss }: { toast: ToastMessage; onUndo: (id: number) => void; onDismiss: () => void }) {
  const notes = toast.kind === "changed" ? [...(toast.notes ?? []), ...sharingNotes(toast.entry.steps), ...(toast.entry.notes ?? []).map(planNoteWords), ...new Set(toast.entry.steps.flatMap((s) => (s.harness ? [(s.kind === "plugin" ? copy.pluginTakesEffect : copy.takesEffect)[s.harness]] : [])))] : [];
  return (
    <div className={`toast toast-${toast.kind}`} key={toast.id}>
      <p className="toast-text">
        {toast.kind === "changed" ? changeWords(toast.entry.steps) : toast.text}
        {notes.map((note) => (
          <span key={note} className="toast-note">
            {" "}
            {note}
          </span>
        ))}
      </p>
      {toast.kind === "changed" && (
        <button type="button" className="toast-undo" onClick={() => onUndo(toast.entry.id)}>
          {copy.toast.undo}
        </button>
      )}
      {toast.kind === "failed" && toast.action && (
        <button type="button" className="toast-undo" onClick={toast.action.run}>
          {toast.action.label}
        </button>
      )}
      <button type="button" className="toast-x" aria-label={copy.toast.dismiss} onClick={onDismiss}>
        <span aria-hidden="true">×</span>
      </button>
    </div>
  );
}
